#!/usr/bin/env bash
# Packs a game binary built with amethyst-shell into an unsigned .ipa (SideStore or AltStore
# re-sign it on install), with Amethyst's resources: icons, Assets.car, translations, the
# launch screen and the GLFW key names the control editor shows. macOS only.
#
#   package-ipa.sh --binary target/aarch64-apple-ios/release/game --name Game \
#       --bundle-id dev.example.game --version 1.0 --out build/ios [--build 1] \
#       [--extra DIR]   # copied into the app as well
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
BUILD=1
EXTRA=""
while [ $# -gt 0 ]; do
    case "$1" in
        --binary) BINARY="$2"; shift 2 ;;
        --name) NAME="$2"; shift 2 ;;
        --bundle-id) BUNDLE_ID="$2"; shift 2 ;;
        --version) VERSION="$2"; shift 2 ;;
        --build) BUILD="$2"; shift 2 ;;
        --out) OUT="$2"; shift 2 ;;
        --extra) EXTRA="$2"; shift 2 ;;
        *) echo "unknown argument $1" >&2; exit 2 ;;
    esac
done
: "${BINARY:?--binary}" "${NAME:?--name}" "${BUNDLE_ID:?--bundle-id}" "${VERSION:?--version}" "${OUT:?--out}"

EXECUTABLE="$(basename "$BINARY")"
APP="$OUT/Payload/$NAME.app"
rm -rf "$OUT/Payload" "$OUT/$NAME.ipa"
mkdir -p "$APP/Base.lproj"

cp "$BINARY" "$APP/$EXECUTABLE"
cp -R "$HERE/native/resources/"* "$APP/"
cp -R "$HERE/native/resources/en.lproj/LaunchScreen.storyboardc" "$APP/Base.lproj/"
if [ -n "$EXTRA" ]; then
    cp -R "$EXTRA/"* "$APP/"
fi
sed -e "s|@NAME@|$NAME|g" -e "s|@EXECUTABLE@|$EXECUTABLE|g" -e "s|@BUNDLE_ID@|$BUNDLE_ID|g" \
    -e "s|@VERSION@|$VERSION|g" -e "s|@BUILD@|$BUILD|g" "$HERE/Info.plist.in" > "$APP/Info.plist"
plutil -lint "$APP/Info.plist"

# Ad-hoc signature only; SideStore re-signs with the user's certificate.
codesign --force --sign - --timestamp=none "$APP"
(cd "$OUT" && zip -qry "$NAME.ipa" Payload)
ls -l "$OUT/$NAME.ipa"
