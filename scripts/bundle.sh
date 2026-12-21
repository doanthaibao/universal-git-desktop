#!/usr/bin/env bash
# Builds "Universal Git Desktop.app" and a .dmg holding it, in target/bundle/.
#
# Signing: releases are signed with the project's self-signed certificate,
# named by MERGELINE_SIGN_IDENTITY (its SHA-1) and found in
# MERGELINE_SIGN_KEYCHAIN. A fixed certificate keeps the app's identity the
# same from one version to the next, so the keychain keeps trusting it after
# an update. Without those, the app is ad-hoc signed, for local builds.
# Either way it is not notarised: macOS asks the user to allow it once.
#
#   scripts/bundle.sh              build for this Mac's processor
#   scripts/bundle.sh --universal  build for Apple silicon and Intel
set -euo pipefail

cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
out="target/bundle"
name="Universal Git Desktop"
app="$out/$name.app"

if [[ "${1:-}" == "--universal" ]]; then
  for target in aarch64-apple-darwin x86_64-apple-darwin; do
    rustup target add "$target" > /dev/null
    cargo build --release -p mergeline-app --target "$target"
  done
  binary="target/universal-mergeline"
  lipo -create -output "$binary" \
    target/aarch64-apple-darwin/release/mergeline target/x86_64-apple-darwin/release/mergeline
  suffix="universal"
else
  cargo build --release -p mergeline-app
  binary="target/release/mergeline"
  suffix="$(uname -m)"
fi

rm -rf "$out"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/mergeline"

# The icon in every size macOS asks for.
iconset="$out/Desktop.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" crates/mergeline-app/assets/icon.png \
    --out "$iconset/icon_${size}x${size}.png" > /dev/null
  sips -z "$((size * 2))" "$((size * 2))" crates/mergeline-app/assets/icon.png \
    --out "$iconset/icon_${size}x${size}@2x.png" > /dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Desktop.icns"
rm -rf "$iconset"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleDisplayName</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>com.doanthaibao.universal-git-desktop</string>
  <key>CFBundleExecutable</key><string>mergeline</string>
  <key>CFBundleIconFile</key><string>Desktop</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# The helper that posts the app's notifications: macOS shows a notification
# under the name of the app that posts it and tells that app of a click, so
# this small app inside the bundle carries the same name and icon. See
# crates/mergeline-app/macos/notifier.swift.
helper="$app/Contents/Helpers/$name Notifications.app"
mkdir -p "$helper/Contents/MacOS" "$helper/Contents/Resources"
notifier=crates/mergeline-app/macos/notifier.swift
if [[ "${1:-}" == "--universal" ]]; then
  for arch in arm64 x86_64; do
    swiftc -O -swift-version 5 -target "$arch-apple-macos11.0" "$notifier" -o "$out/notifier-$arch"
  done
  lipo -create -output "$helper/Contents/MacOS/notifier" "$out/notifier-arm64" "$out/notifier-x86_64"
  rm "$out/notifier-arm64" "$out/notifier-x86_64"
else
  swiftc -O -swift-version 5 -target "$(uname -m)-apple-macos11.0" "$notifier" \
    -o "$helper/Contents/MacOS/notifier"
fi
cp "$app/Contents/Resources/Desktop.icns" "$helper/Contents/Resources/Desktop.icns"
cat > "$helper/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleDisplayName</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>com.doanthaibao.universal-git-desktop.notifications</string>
  <key>CFBundleExecutable</key><string>notifier</string>
  <key>CFBundleIconFile</key><string>Desktop</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
PLIST

identity="${MERGELINE_SIGN_IDENTITY:--}"
sign=(codesign --force --deep --sign "$identity")
if [[ -n "${MERGELINE_SIGN_KEYCHAIN:-}" ]]; then
  sign+=(--keychain "$MERGELINE_SIGN_KEYCHAIN")
fi
"${sign[@]}" "$app"
codesign --verify --deep --strict "$app"
codesign --display --requirements - "$app" 2>&1 | grep designated

dmg="$out/Universal-Git-Desktop-$version-$suffix.dmg"
staging="$out/dmg"
mkdir -p "$staging"
cp -R "$app" "$staging/"
ln -s /Applications "$staging/Applications"
# hdiutil now and then fails with "Resource busy" right after the copy.
for attempt in 1 2 3; do
  hdiutil create -quiet -volname "$name $version" -srcfolder "$staging" -ov -format UDZO "$dmg" && break
  [[ "$attempt" == 3 ]] && { echo "hdiutil could not create the disk image" >&2; exit 1; }
  sleep 2
done
rm -rf "$staging"

echo "app: $app"
echo "dmg: $dmg"
