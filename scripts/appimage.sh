#!/usr/bin/env bash
# Builds Universal-Git-Desktop-<version>-<arch>.AppImage in target/bundle/.
#
# The AppImage is what Linux users download, and the file the app's update
# check looks for among a release's assets (mergeline-forge's updates.rs).
# linuxdeploy packs the program with the libraries it links against; its GTK
# plugin adds the GTK stack (schemas, loaders, theme). What neither does —
# so this script does by hand — is WebKitGTK's helper programs, which the
# webview spawns by path: they go into the AppDir and an AppRun hook points
# WEBKIT_EXEC_PATH at them. The file then runs on a desktop that has none
# of this installed.
#
# Needs the same -dev packages ci.yml's linux job installs, and wget for the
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
# icon is 1024, so a 512 copy is made for it. Needs python3-pil.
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

# The webview's helpers (WebKitWebProcess and friends) live beside the
# WebKitGTK libraries; find the system's copy.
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
export WEBKIT_EXEC_PATH="$APPDIR/usr/libexec/webkit2gtk-4.1"
# Bubblewrap is not usable from inside an AppImage, so the webview's helper
# processes cannot be sandboxed. Everything the webview draws comes from the
# app's own rendering; pages from the network open in the real browser.
export WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
HOOK

export APPIMAGE_EXTRACT_AND_RUN=1
export ARCH="$arch"
export PATH="$tools:$PATH"
export OUTPUT="$out/Universal-Git-Desktop-$version-$arch.AppImage"
"$tools/linuxdeploy" \
  --appdir "$appdir" \
  --executable target/release/mergeline \
  --desktop-file "$out/universal-git-desktop.desktop" \
  --icon-file "$out/universal-git-desktop.png" \
  --plugin gtk \
  --output appimage

echo "appimage: $OUTPUT"
