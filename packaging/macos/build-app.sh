#!/bin/bash
# Build a Finder-launchable Rustman for the current Mac.
set -euo pipefail

cd "$(dirname "$0")/../.."
cargo build --locked --release --bin rustman --target-dir target "$@"

release_dir="$PWD/target/release"
app="$release_dir/Rustman.app"
contents="$app/Contents"
resources="$contents/Resources"
version=$(awk -F '"' '/^version = "/ { print $2; exit }' Cargo.toml)
min_os=$(xcrun vtool -show-build "$release_dir/rustman" | awk '/minos/ { print $2; exit }')
: "${version:?Missing package version}" "${min_os:?Missing Mach-O deployment target}"

mkdir -p "$contents/MacOS" "$resources"
install -m 755 "$release_dir/rustman" "$contents/MacOS/rustman"
cp LICENSE "$resources/LICENSE"
cp assets/fonts/LICENSE "$resources/Font-Licenses.txt"
cp assets/fonts/PlusJakartaSans-OFL.txt "$resources/PlusJakartaSans-OFL.txt"

icon_tmp=$(mktemp -d)
trap 'rm -rf "$icon_tmp"' EXIT
iconset="$icon_tmp/AppIcon.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" public/icon.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    retina=$((size * 2))
    sips -z "$retina" "$retina" public/icon.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$resources/AppIcon.icns"

cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>rustman</string>
    <key>CFBundleIdentifier</key><string>io.github.wahyusiddarta.rustman</string>
    <key>CFBundleName</key><string>Rustman</string>
    <key>CFBundleDisplayName</key><string>Rustman</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleIconFile</key><string>AppIcon.icns</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>LSMinimumSystemVersion</key><string>$min_os</string>
</dict>
</plist>
PLIST

plutil -lint "$contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --verbose=2 "$app"
printf '%s\n' "$app"
