#!/usr/bin/env bash
# Extension Claude Desktop (.mcpb) : installe le serveur MCP de SKEMZ en un
# double-clic, avec un interrupteur et un choix de dossiers dans Claude.
# Usage : construire-mcpb.sh SKEMZ-x.y.z-Mac.zip skemz.exe x.y.z sortie.mcpb
# Outils : mcpb (npm install -g @anthropic-ai/mcpb), rcodesign, rsvg-convert.
set -euo pipefail
MACZIP=$(realpath "$1"); EXE=$(realpath "$2"); VERSION=$3; OUT=$(realpath -m "$4")
ICI=$(cd "$(dirname "$0")" && pwd); RACINE=$(cd "$ICI/../.." && pwd)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
mkdir -p "$T/app" "$T/ext/server"
unzip -q "$MACZIP" -d "$T/app"
BIN=$(find "$T/app" -path '*SKEMZ.app/Contents/MacOS/skemz' -type f | head -1)
[ -n "$BIN" ] || { echo "Binaire Mac introuvable dans $MACZIP"; exit 1; }
cp "$BIN" "$T/ext/server/skemz"
# Signature ad hoc propre au binaire seul (hors de son paquet .app).
rcodesign sign --binary-identifier local.skemz.mcp "$T/ext/server/skemz" >/dev/null
chmod 755 "$T/ext/server/skemz"
cp "$EXE" "$T/ext/server/skemz.exe"
rsvg-convert -w 512 -h 512 "$RACINE/assets/icon/icon.svg" -o "$T/ext/icon.png"
sed "s/@VERSION@/$VERSION/" "$ICI/manifest.json" > "$T/ext/manifest.json"
mcpb validate "$T/ext/manifest.json"
mcpb pack "$T/ext" "$OUT" >/dev/null
echo "Extension : $OUT ($(du -h "$OUT" | cut -f1))"
