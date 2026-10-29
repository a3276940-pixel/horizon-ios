#!/usr/bin/env bash
# Builds an unsigned Horizon.ipa on macOS: horizon-client for aarch64-apple-ios in a
# Payload/Horizon.app bundle. SideStore (or AltStore) re-signs it on install. Run from the
# repository root. The game's files go in the app's Documents folder (Files > On My iPad >
# Horizon): copy the resources horizon-prepare made on a computer to Documents/resources.
set -euo pipefail

TARGET=aarch64-apple-ios
export IPHONEOS_DEPLOYMENT_TARGET=15.0
OUT=build/ios
APP="$OUT/Payload/Horizon.app"

cargo build --release --locked -p horizon-client --bin horizon-client --target "$TARGET"
BIN="${CARGO_TARGET_DIR:-target}/$TARGET/release/horizon-client"

rm -rf "$OUT"
mkdir -p "$APP"
cp "$BIN" "$APP/horizon-client"
cp packaging/ios/Info.plist "$APP/Info.plist"
plutil -lint "$APP/Info.plist"
# Ad-hoc signature only; SideStore re-signs with the user's certificate.
codesign --force --sign - --timestamp=none "$APP"
(cd "$OUT" && zip -qry Horizon.ipa Payload)
ls -l "$OUT/Horizon.ipa"
