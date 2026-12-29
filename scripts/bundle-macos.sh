#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

cargo build --release --locked
app=target/release/Dusk.app
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp target/release/dusk "$contents/MacOS/dusk"
cp assets/Dusk.icns "$contents/Resources/Dusk.icns"
cat > "$contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>app.dusk.notes</string>
    <key>CFBundleName</key>
    <string>Dusk</string>
    <key>CFBundleExecutable</key>
    <string>dusk</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleIconFile</key>
    <string>Dusk.icns</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app"
