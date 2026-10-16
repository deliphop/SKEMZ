#!/bin/sh
# Compile Tableau en mode optimisé et crée Tableau.app dans ce dossier.
# Usage : ./creer-app-mac.sh   puis glisser Tableau.app dans /Applications.
set -eu
cd "$(dirname "$0")"

cargo build --release

APP="Tableau.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS"
cp target/release/tableau "$APP/Contents/MacOS/tableau"

cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Tableau</string>
  <key>CFBundleDisplayName</key><string>Tableau</string>
  <key>CFBundleExecutable</key><string>tableau</string>
  <key>CFBundleIdentifier</key><string>local.tableau</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.2.0</string>
  <key>CFBundleVersion</key><string>2</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

echo "OK : $(pwd)/$APP"
