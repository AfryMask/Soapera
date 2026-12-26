#!/bin/bash
# 编译，包成双击就能开的 草台班子.app（苹果电脑）。包好的放在项目文件夹里。
set -euo pipefail
cd "$(dirname "$0")/.."
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

cargo build --bin soapera
meta=$(cargo metadata --no-deps --format-version 1)
target=$(plutil -extract target_directory raw -o - - <<<"$meta")
version=$(plutil -extract packages.0.version raw -o - - <<<"$meta")

app="草台班子.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/assets"
cp "$target/debug/soapera" "$app/Contents/MacOS/soapera"
cp assets/* "$app/Contents/Resources/assets/"
# 图标：各种大小都从 assets/icon.png 缩出来
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
mkdir "$tmp/icon.iconset"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$tmp/icon.iconset/icon_${s}x$s.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) assets/icon.png --out "$tmp/icon.iconset/icon_${s}x$s@2x.png" >/dev/null
done
iconutil -c icns "$tmp/icon.iconset" -o "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>草台班子</string>
<key>CFBundleExecutable</key><string>soapera</string>
<key>CFBundleIdentifier</key><string>local.soapera</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
touch "$app" # 让访达认出新图标
codesign --force --deep -s - "$app"
echo "包好了：$PWD/$app"
