#!/bin/sh
# Construit depuis Linux les versions prêtes à distribuer :
#   Windows : SKEMZ-x.y.z-pour-Windows.exe (installateur) + version portable .zip
#   Linux   : SKEMZ-x.y.z-x86_64.AppImage
#   macOS   : SKEMZ-x.y.z-Mac.zip (SKEMZ.app universelle, signée ad hoc)
#
# Prérequis : Rust, zig + cargo-zigbuild, nsis, binutils-mingw-w64 (windres),
# llvm (llvm-lipo), rcodesign, appimagetool + runtime (voir paquets/linux).
# Pour Windows et macOS, les bibliothèques standard de Rust sont recompilées
# (-Z build-std) : il faut le composant rust-src.
# macOS : variable SDKROOT vers un kit MacOSX*.sdk. Ce kit vient de Xcode,
# dont la licence en réserve l'usage aux Mac : à vous de voir. Depuis un Mac,
# préférer construire-tout.sh.
#
# Usage : ./construire-paquets.sh [windows] [linux] [mac]
set -eu
cd "$(dirname "$0")"
RACINE=$(pwd)
CIBLES="${*:-windows linux mac}"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
DIST="$RACINE/distribution"
mkdir -p "$DIST"
veut() { case " $CIBLES " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }
std() { RUSTC_BOOTSTRAP=1 cargo zigbuild --release --target "$1" -Z build-std=std,panic_abort; }

if veut windows; then
  std x86_64-pc-windows-gnu
  EXE=target/x86_64-pc-windows-gnu/release/skemz.exe
  paquets/windows/construire-installateur.sh "$EXE" "$VERSION" "$DIST/SKEMZ-$VERSION-pour-Windows.exe"
  T=$(mktemp -d); mkdir "$T/SKEMZ"
  cp "$EXE" "$T/SKEMZ/SKEMZ.exe"; cp distribution-guides/LISEZ-MOI-windows.txt "$T/SKEMZ/LISEZ-MOI.txt"
  rm -f "$DIST/SKEMZ-$VERSION-Windows-portable.zip"
  (cd "$T" && zip -qr "$DIST/SKEMZ-$VERSION-Windows-portable.zip" SKEMZ); rm -rf "$T"
fi

if veut linux; then
  cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.28
  paquets/linux/construire-appimage.sh target/x86_64-unknown-linux-gnu/release/skemz "$VERSION" "$DIST/SKEMZ-$VERSION-x86_64.AppImage"
fi

if veut mac; then
  : "${SDKROOT:?Indiquer SDKROOT=/chemin/MacOSX.sdk}"
  export MACOSX_DEPLOYMENT_TARGET=11.0
  std aarch64-apple-darwin
  std x86_64-apple-darwin
  T=$(mktemp -d)
  paquets/mac/construire-app.sh target/aarch64-apple-darwin/release/skemz target/x86_64-apple-darwin/release/skemz "$VERSION" "$T"
  cp distribution-guides/LISEZ-MOI-mac.txt "$T/LISEZ-MOI.txt"
  rm -f "$DIST/SKEMZ-$VERSION-Mac.zip"
  (cd "$T" && zip -qry "$DIST/SKEMZ-$VERSION-Mac.zip" SKEMZ.app LISEZ-MOI.txt); rm -rf "$T"
fi
# Extension Claude Desktop (Mac + Windows dans un seul fichier).
if [ -f "$DIST/SKEMZ-$VERSION-Mac.zip" ] && [ -f target/x86_64-pc-windows-gnu/release/skemz.exe ] && command -v mcpb >/dev/null; then
  paquets/mcpb/construire-mcpb.sh "$DIST/SKEMZ-$VERSION-Mac.zip" target/x86_64-pc-windows-gnu/release/skemz.exe "$VERSION" "$DIST/SKEMZ-$VERSION.mcpb"
fi
ls -l "$DIST"
