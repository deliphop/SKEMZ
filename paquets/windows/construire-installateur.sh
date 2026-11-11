#!/bin/sh
# Construit l'installateur Windows à partir de SKEMZ.exe (makensis, paquet nsis).
# Usage : construire-installateur.sh SKEMZ.exe VERSION SORTIE.exe
set -eu
EXE=$1; VERSION=$2; OUT=$3
ICI=$(cd "$(dirname "$0")" && pwd)
# makensis (Linux) plante sur certains chemins absolus longs : on travaille
# avec des chemins relatifs dans un dossier d'étape.
rm -rf "$ICI/etape"; mkdir -p "$ICI/etape"
cp "$EXE" "$ICI/etape/SKEMZ.exe"
(cd "$ICI" && makensis -V2 -DVERSION="$VERSION" -DEXE=etape/SKEMZ.exe -DOUT=etape/paquet.exe installateur.nsi)
mv "$ICI/etape/paquet.exe" "$OUT"
rm -rf "$ICI/etape"
echo "OK : $OUT"
