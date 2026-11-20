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

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
BUILD=$(echo "$VERSION" | tr -d '.')
sed -e "s/@VERSION@/$VERSION/" -e "s/@BUILD@/$BUILD/" paquets/mac/Info.plist > "$APP/Contents/Info.plist"
codesign --force --sign - "$APP"

# Le Finder garde les icônes en cache : on le prévient que l'app a changé.
touch "$APP"

echo "OK : $(pwd)/$APP"
if [ -d "/Applications/Tableau.app" ]; then
  echo "Note : l'ancienne app /Applications/Tableau.app peut être supprimée."
fi
