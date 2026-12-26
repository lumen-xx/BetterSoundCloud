#!/bin/sh
# Wraps a release binary in BetterSoundCloud.app and zips it.
# Usage: scripts/bundle-macos.sh <binary> <output.zip>
set -eu
binary=$1
output=$2
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/BetterSoundCloud.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp assets/icon.icns "$app/Contents/Resources/icon.icns"
cp "$binary" "$app/Contents/MacOS/BetterSoundCloud"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>BetterSoundCloud</string>
  <key>CFBundleDisplayName</key><string>BetterSoundCloud</string>
  <key>CFBundleIdentifier</key><string>io.github.lumen-xx.BetterSoundCloud</string>
  <key>CFBundleExecutable</key><string>BetterSoundCloud</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
rm -f "$output"
ditto -c -k --keepParent "$app" "$output"
