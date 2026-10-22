#!/bin/sh
# Compile Tableau en mode optimisé et crée Tableau.app dans ce dossier.
# Usage : ./creer-app-mac.sh   puis glisser Tableau.app dans /Applications.
set -eu
cd "$(dirname "$0")"

cargo build --release

APP="Tableau.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/tableau "$APP/Contents/MacOS/tableau"
cp assets/icon/Tableau.icns "$APP/Contents/Resources/Tableau.icns"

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
  <key>CFBundleIconFile</key><string>Tableau</string>
  <key>CFBundleShortVersionString</key><string>0.5.2</string>
  <key>CFBundleVersion</key><string>7</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Le Finder garde les icônes en cache : on le prévient que l'app a changé.
touch "$APP"

echo "OK : $(pwd)/$APP"
