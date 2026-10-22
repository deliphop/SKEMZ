#!/bin/sh
# Installe SKEMZ pour l'utilisateur courant (pas besoin d'être administrateur).
# Il apparaît ensuite dans le menu des applications.
set -eu
cd "$(dirname "$0")"

BIN="$HOME/.local/bin"
APPS="$HOME/.local/share/applications"
ICONS="$HOME/.local/share/icons/hicolor/256x256/apps"
mkdir -p "$BIN" "$APPS" "$ICONS"

cp skemz "$BIN/skemz"
chmod +x "$BIN/skemz"
cp skemz.png "$ICONS/skemz.png"

cat > "$APPS/skemz.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=SKEMZ
Comment=Schémas techniques, tableau blanc local
Exec="$BIN/skemz" %f
Icon=skemz
Terminal=false
Categories=Graphics;Office;
DESKTOP

# Rafraîchit le menu si l'outil est présent (sinon, au prochain redémarrage de session).
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

echo "SKEMZ est installé. Lancez-le depuis le menu des applications,"
echo "ou dans un terminal avec : $BIN/skemz"

# Les boîtes de dialogue Ouvrir / Enregistrer passent par le bureau.
if ! command -v zenity >/dev/null 2>&1 && [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
  echo "Attention : ni portail de bureau ni « zenity » détecté."
  echo "Si Ouvrir / Enregistrer ne réagit pas, installer zenity (ex. : sudo apt install zenity)."
fi
