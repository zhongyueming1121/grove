#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
test "$(uname -s)" = Darwin
case "${1:-$(uname -m)}" in
  arm64) arch=arm64; triple=aarch64-apple-darwin; label=arm64 ;;
  x64|x86_64) arch=x86_64; triple=x86_64-apple-darwin; label=x64 ;;
  *) echo "Usage: $0 [arm64|x64]" >&2; exit 2 ;;
esac
cargo build --release --locked --bin grove --target "$triple"
target="${CARGO_TARGET_DIR:-target}/$triple"
image="Grove-mac-$label.dmg"
dist="${GROVE_DIST:-dist}"
mkdir -p "$dist"
stage=$(mktemp -d "${TMPDIR:-/tmp}/GroveStage.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/Grove.app"
mkdir -p "$app/Contents/"{MacOS,Resources}
install -m755 "$target/release/grove" "$app/Contents/MacOS/Grove"
install -m644 assets/Grove.icns "$app/Contents/Resources/Grove.icns"
version=$(awk -F'"' '/^version =/{print $2;exit}' Cargo.toml)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Grove</string>
<key>CFBundleIdentifier</key><string>app.grove.worktrees</string>
<key>CFBundleIconFile</key><string>Grove.icns</string>
<key>CFBundleName</key><string>Grove</string>
<key>NSAppleEventsUsageDescription</key><string>在所选工作树打开终端或返回已关联的 Ghostty 标签页。</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSPrincipalClass</key><string>NSApplication</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
lipo "$app/Contents/MacOS/Grove" -verify_arch "$arch"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict --verbose=2 "$app"
swift tests/mac-icon.swift "$app"
ditto "$app" "$dist/Grove.app"
ln -s /Applications "$stage/Applications"
hdiutil create -ov -volname "Grove" -format UDZO -srcfolder "$stage" "$dist/$image"
hdiutil verify "$dist/$image"
(cd "$dist" && shasum -a 256 "$image" | tee "$image.sha256")
