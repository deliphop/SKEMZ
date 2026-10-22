#!/bin/sh
# Construit SKEMZ pour les collègues, depuis un Mac :
#   - macOS : SKEMZ.app universelle (Mac Intel et Apple Silicon)
#   - Windows : SKEMZ.exe (64 bits)
#   - Linux : binaire compatible Ubuntu 20.04+, Debian 10+, Fedora 29+…
#
# Usage : ./construire-tout.sh            (les trois)
#         ./construire-tout.sh mac        (ou windows, ou linux, ou plusieurs)
#
# Résultat : dossier distribution/ avec un .zip (ou .tar.gz) par système,
# à transmettre tel quel (mail, disque partagé, clé USB). Rien n'est mis en ligne.
set -eu
cd "$(dirname "$0")"
RACINE=$(pwd)

CIBLES="${*:-mac windows linux}"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
DIST="distribution"
mkdir -p "$DIST"

veut() { case " $CIBLES " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }

etape() { printf '\n=== %s\n' "$1"; }

# ------------------------------------------------------------ Outils
etape "Outils de compilation"
if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust n'est pas installé. Lancer une fois :"
  echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
  echo "puis fermer et rouvrir le Terminal."
  exit 1
fi

# zig sert de compilateur croisé pour Windows et Linux.
if veut windows || veut linux; then
  if ! command -v zig >/dev/null 2>&1 && ! python3 -m ziglang version >/dev/null 2>&1; then
    if command -v brew >/dev/null 2>&1; then
      brew install zig
    else
      python3 -m pip install --user ziglang
    fi
  fi
  command -v cargo-zigbuild >/dev/null 2>&1 || cargo install --locked cargo-zigbuild
fi

# ------------------------------------------------------------ macOS
if veut mac; then
  etape "macOS (Intel + Apple Silicon)"
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  cargo build --release --target aarch64-apple-darwin
  cargo build --release --target x86_64-apple-darwin

  APP="$DIST/SKEMZ.app"
  rm -rf "$APP"
  mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
  lipo -create -output "$APP/Contents/MacOS/skemz" \
    target/aarch64-apple-darwin/release/skemz target/x86_64-apple-darwin/release/skemz
  cp assets/icon/SKEMZ.icns "$APP/Contents/Resources/SKEMZ.icns"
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
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
  # Signature « ad hoc » : obligatoire pour qu'un Mac Apple Silicon lance l'app.
  # Elle ne remplace pas une signature Apple payante (voir le guide).
  codesign --force --deep --sign - "$APP"

  ZIP="$DIST/SKEMZ-$VERSION-mac.zip"
  rm -f "$ZIP"
  TMP=$(mktemp -d)
  cp -R "$APP" "$TMP/"
  cp distribution-guides/LISEZ-MOI-mac.txt "$TMP/LISEZ-MOI.txt"
  (cd "$TMP" && ditto -c -k --sequesterRsrc . "$RACINE/$ZIP")
  rm -rf "$TMP" "$APP"
  echo "OK : $ZIP"
fi

# ------------------------------------------------------------ Windows
if veut windows; then
  etape "Windows (64 bits)"
  rustup target add x86_64-pc-windows-gnu
  cargo zigbuild --release --target x86_64-pc-windows-gnu
  TMP=$(mktemp -d)
  mkdir "$TMP/SKEMZ"
  cp target/x86_64-pc-windows-gnu/release/skemz.exe "$TMP/SKEMZ/SKEMZ.exe"
  cp distribution-guides/LISEZ-MOI-windows.txt "$TMP/SKEMZ/LISEZ-MOI.txt"
  ZIP="$DIST/SKEMZ-$VERSION-windows.zip"
  rm -f "$ZIP"
  (cd "$TMP" && zip -qr "$RACINE/$ZIP" SKEMZ)
  rm -rf "$TMP"
  echo "OK : $ZIP"
fi

# ------------------------------------------------------------ Linux
if veut linux; then
  etape "Linux (x86_64, glibc 2.28 et plus)"
  rustup target add x86_64-unknown-linux-gnu
  cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.28
  TMP=$(mktemp -d)
  D="$TMP/SKEMZ-$VERSION-linux"
  mkdir -p "$D"
  cp target/x86_64-unknown-linux-gnu/release/skemz "$D/skemz"
  cp assets/icon/icon-256.png "$D/skemz.png"
  cp distribution-guides/installer-linux.sh "$D/installer.sh"
  cp distribution-guides/LISEZ-MOI-linux.txt "$D/LISEZ-MOI.txt"
  chmod +x "$D/skemz" "$D/installer.sh"
  TGZ="$DIST/SKEMZ-$VERSION-linux.tar.gz"
  rm -f "$TGZ"
  tar -C "$TMP" -czf "$TGZ" "SKEMZ-$VERSION-linux"
  rm -rf "$TMP"
  echo "OK : $TGZ"
fi

etape "Terminé"
ls -l "$DIST"
