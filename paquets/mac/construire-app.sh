#!/bin/sh
# Assemble SKEMZ.app (universelle : Apple Silicon + Intel) depuis Linux,
# à partir de deux binaires compilés en croisé, puis la signe « ad hoc ».
#
# Usage : construire-app.sh BIN_ARM64 BIN_X86_64 VERSION DOSSIER_SORTIE
# Outils : llvm-lipo (paquet llvm), rcodesign (cargo install apple-codesign),
#          python3.
set -eu
ARM=$1; X86=$2; VERSION=$3; OUT=$4
ICI=$(cd "$(dirname "$0")" && pwd)
RACINE=$(cd "$ICI/../.." && pwd)
LIPO=${LIPO:-$(command -v llvm-lipo || command -v llvm-lipo-18 || command -v lipo)}
TMP=$(mktemp -d)

# L'éditeur de liens de zig répète certaines bibliothèques système : on
# nettoie chaque architecture avant de les réunir.
cp "$ARM" "$TMP/arm64"; cp "$X86" "$TMP/x86_64"
python3 "$ICI/dedoublonner_dylibs.py" "$TMP/arm64"
python3 "$ICI/dedoublonner_dylibs.py" "$TMP/x86_64"

APP="$OUT/SKEMZ.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
"$LIPO" -create -output "$APP/Contents/MacOS/skemz" "$TMP/arm64" "$TMP/x86_64"
chmod 755 "$APP/Contents/MacOS/skemz"
cp "$RACINE/assets/icon/SKEMZ.icns" "$APP/Contents/Resources/SKEMZ.icns"
BUILD=$(echo "$VERSION" | tr -d '.')
cat > "$APP/Contents/Info.plist" <<PLIST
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
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$BUILD</string>
  <key>CFBundleDevelopmentRegion</key><string>fr</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.graphics-design</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
printf 'APPL????' > "$APP/Contents/PkgInfo"

# Signature ad hoc : indispensable pour qu'un Mac Apple Silicon lance l'app.
rcodesign sign "$APP" >/dev/null
# (« rcodesign verify » se trompe sur les signatures ad hoc : on lit la signature.)
rcodesign print-signature-info "$APP/Contents/MacOS/skemz" | grep -q "ADHOC" && echo "Signature ad hoc : OK"
rm -rf "$TMP"
echo "OK : $APP"
