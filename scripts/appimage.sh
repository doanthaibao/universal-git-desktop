#!/usr/bin/env bash
# Builds Universal-Git-Desktop-<version>-<arch>.AppImage in target/bundle/.
#
# The AppImage is what Linux users download, and the file the app's update
# check looks for among a release's assets (mergeline-forge's updates.rs).
# linuxdeploy packs the program with the libraries it links against; its GTK
# plugin adds the GTK stack (schemas, loaders, theme). Two more steps make
# the webview portable, and both are this script's own:
#
#   - WebKitGTK's helper programs (WebKitWebProcess and friends) are not a
#     linked dependency — the webview spawns them at runtime, so they are
#     copied into the AppDir by hand.
#   - Release builds of WebKitGTK look for the helpers at the path baked in
#     at compile time and answer no environment variable. The path in the
#     bundled library is rewritten to /tmp/mergeline-webkit-4.1, and an
#     apprun hook symlinks that name at the AppDir's copy.
#
# Needs the same -dev packages ci.yml's linux job installs, plus
# build-essential, pkg-config, libssl-dev and python3-pil, and wget for the
# tools, which are fetched into target/bundle/tools/ on first use.
#
#   scripts/appimage.sh
set -euo pipefail

cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
out="target/bundle"
tools="$out/tools"
appdir="$out/Universal Git Desktop.AppDir"
arch="$(uname -m)"

cargo build --release -p mergeline-app

mkdir -p "$tools"
fetch() {
  # The tools are AppImages themselves; APPIMAGE_EXTRACT_AND_RUN runs them
  # without FUSE, which CI runners do not have.
  if [[ ! -x "$tools/$1" ]]; then
    wget -qO "$tools/$1" "$2"
    chmod +x "$tools/$1"
  fi
}
fetch "linuxdeploy" \
  "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-$arch.AppImage"
# The GTK plugin is a script linuxdeploy finds on the PATH as
# linuxdeploy-plugin-gtk.
fetch "linuxdeploy-plugin-gtk" \
  "https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gtk/master/linuxdeploy-plugin-gtk.sh"

# linuxdeploy accepts only the icon sizes hicolor names: the committed
# icon is 1024, so a 512 copy is made for it.
python3 - <<PY
from PIL import Image
Image.open("crates/mergeline-app/assets/icon.png").resize(
    (512, 512), Image.LANCZOS
).save("$out/universal-git-desktop.png")
PY

cat > "$out/universal-git-desktop.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Universal Git Desktop
Comment=Local Git and pull request review in one window
Exec=mergeline
Icon=universal-git-desktop
Categories=Development;
Terminal=false
DESKTOP

rm -rf "$appdir"

# The webview's helpers live beside the WebKitGTK libraries on the build
# machine; find the system's copy.
webkit_libexec=""
libdir="$(pkg-config --variable=libdir webkit2gtk-4.1 2>/dev/null || true)"
for dir in "${libdir:+$libdir/webkit2gtk-4.1}" /usr/libexec/webkit2gtk-4.1; do
  if [[ -n "$dir" && -x "$dir/WebKitWebProcess" ]]; then
    webkit_libexec="$dir"
    break
  fi
done
[[ -n "$webkit_libexec" ]] || {
  echo "WebKitGTK's helper programs were not found" >&2
  exit 1
}
mkdir -p "$appdir/usr/libexec/webkit2gtk-4.1" "$appdir/apprun-hooks"
cp -a "$webkit_libexec/." "$appdir/usr/libexec/webkit2gtk-4.1/"
cat > "$appdir/apprun-hooks/webkit.sh" <<'HOOK'
# The helpers WebKitGTK spawns carry no rpath, so usr/lib is put on
# LD_LIBRARY_PATH for them (the program itself finds its libs through
# its own $ORIGIN/../lib).
export LD_LIBRARY_PATH="$APPDIR/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
# The bundled libwebkit2gtk was rewritten to look for its helpers at
# /tmp/mergeline-webkit-4.1; point that name at the AppDir's copy. A real
# directory there, if one somehow exists, is left alone.
link="/tmp/mergeline-webkit-4.1"
if [ -L "$link" ]; then
  ln -sfn "$APPDIR/usr/libexec/webkit2gtk-4.1" "$link"
elif [ ! -e "$link" ]; then
  ln -s "$APPDIR/usr/libexec/webkit2gtk-4.1" "$link"
fi
HOOK

export APPIMAGE_EXTRACT_AND_RUN=1
export ARCH="$arch"
export PATH="$tools:$PATH"

"$tools/linuxdeploy" \
  --appdir "$appdir" \
  --executable target/release/mergeline \
  --desktop-file "$out/universal-git-desktop.desktop" \
  --icon-file "$out/universal-git-desktop.png" \
  --plugin gtk

# The bundled library's baked-in helper directory is replaced by a shorter
# path written over it and padded with NULs — shorter is required, since a
# byte patch may not move a single offset. The injected-bundle path shares
# the same prefix, so it is patched first, while it is still whole.
python3 - <<PY
import re
import sys
from pathlib import Path

lib = next(Path("$appdir/usr/lib").glob("libwebkit2gtk-4.1.so*"))
blob = lib.read_bytes()
bases = set(re.findall(rb"/usr/(?:lib|libexec)[^\x00]*?webkit2gtk-4\.1", blob))
if not bases:
    sys.exit(f"no WebKitGTK helper path was found inside {lib}")
for old in sorted(bases, key=len, reverse=True):
    new = b"/tmp/mergeline-webkit-4.1"
    if len(new) > len(old):
        sys.exit(f"the helper path {old!r} is too short to rewrite")
    for suffix in (b"/injected-bundle/", b""):
        cur, new_cur = old + suffix, new + suffix
        if len(new_cur) > len(cur):
            sys.exit(f"the helper path {cur!r} is too short to rewrite")
        hits = blob.count(cur)
        blob = blob.replace(cur, new_cur.ljust(len(cur), b"\x00"))
        if hits:
            print(f"patched {cur.decode()} -> {new_cur.decode()} ({hits})")
lib.write_bytes(blob)
PY

export OUTPUT="$out/Universal-Git-Desktop-$version-$arch.AppImage"
"$tools/linuxdeploy" --appdir "$appdir" --output appimage

echo "appimage: $OUTPUT"
