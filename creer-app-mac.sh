#!/bin/sh
# Compile SKEMZ en mode optimisé et crée SKEMZ.app dans ce dossier.
# Usage : ./creer-app-mac.sh   puis glisser SKEMZ.app dans /Applications.
set -eu
cd "$(dirname "$0")"

cargo build --release

APP="SKEMZ.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/skemz "$APP/Contents/MacOS/skemz"
cp assets/icon/SKEMZ.icns "$APP/Contents/Resources/SKEMZ.icns"

cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>SKEMZ</string>
  <key>CFBundleDisplayName</key><string>SKEMZ</string>
  <key>CFBundleExecutable</key><string>skemz</string>
  <key>CFBundleIdentifier</key><string>local.skemz</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>SKEMZ</string>
  <key>CFBundleShortVersionString</key><string>0.10.0</string>
  <key>CFBundleVersion</key><string>12</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Le Finder garde les icônes en cache : on le prévient que l'app a changé.
touch "$APP"

echo "OK : $(pwd)/$APP"
if [ -d "/Applications/Tableau.app" ]; then
  echo "Note : l'ancienne app /Applications/Tableau.app peut être supprimée."
fi
