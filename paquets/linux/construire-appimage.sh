#!/bin/sh
# Emballe le binaire Linux de SKEMZ en AppImage (un seul fichier à lancer).
#
# Usage : construire-appimage.sh BINAIRE VERSION SORTIE.AppImage
# Il faut appimagetool et le « runtime » type 2, tous deux publiés par le
# projet AppImage : https://github.com/AppImage/appimagetool/releases
# et https://github.com/AppImage/type2-runtime/releases
# (variables APPIMAGETOOL et APPIMAGE_RUNTIME, sinon cherchés dans le PATH
# et à côté de ce script).
set -eu
BIN=$1; VERSION=$2; OUT=$3
ICI=$(cd "$(dirname "$0")" && pwd)
RACINE=$(cd "$ICI/../.." && pwd)
OUTIL=${APPIMAGETOOL:-$(command -v appimagetool || echo "$ICI/appimagetool")}
RUNTIME=${APPIMAGE_RUNTIME:-$ICI/runtime-x86_64}

D=$(mktemp -d)/SKEMZ.AppDir
mkdir -p "$D/usr/bin" "$D/usr/share/icons/hicolor/256x256/apps" "$D/usr/share/applications"
cp "$BIN" "$D/usr/bin/skemz"
chmod 755 "$D/usr/bin/skemz"
cp "$RACINE/assets/icon/icon-256.png" "$D/skemz.png"
cp "$RACINE/assets/icon/icon-256.png" "$D/usr/share/icons/hicolor/256x256/apps/skemz.png"
cat > "$D/skemz.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=SKEMZ
Comment=Schémas techniques sur un tableau blanc, sans réseau
Exec=skemz %f
Icon=skemz
Categories=Graphics;Office;
Terminal=false
X-AppImage-Version=$VERSION
DESK
cp "$D/skemz.desktop" "$D/usr/share/applications/skemz.desktop"
cat > "$D/AppRun" <<'RUN'
#!/bin/sh
ICI=$(dirname "$(readlink -f "$0")")
exec "$ICI/usr/bin/skemz" "$@"
RUN
chmod 755 "$D/AppRun"

# --appimage-extract-and-run : appimagetool lui-même sans FUSE.
ARCH=x86_64 "$OUTIL" --appimage-extract-and-run --no-appstream --runtime-file "$RUNTIME" "$D" "$OUT"
rm -rf "$(dirname "$D")"
