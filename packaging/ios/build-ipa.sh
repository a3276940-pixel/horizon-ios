#!/usr/bin/env bash
# Builds an unsigned Horizon.ipa on macOS: horizon-client for aarch64-apple-ios inside the
# Amethyst app (crates/amethyst-shell), which is its launcher and touch controls. SideStore
# (or AltStore) re-signs it on install. Run from the repository root. The game's resources
# (made by horizon-prepare on a computer) go in the app's Documents/resources folder, or in a
# game folder's resources (Files > On My iPad > Horizon).
set -euo pipefail

TARGET=aarch64-apple-ios
export IPHONEOS_DEPLOYMENT_TARGET=15.0
OUT=build/ios

cargo build --release --locked -p horizon-client --bin horizon-client --target "$TARGET"
# The same bundle id as earlier builds, so an update keeps Documents.
crates/amethyst-shell/package-ipa.sh \
    --binary "${CARGO_TARGET_DIR:-target}/$TARGET/release/horizon-client" \
    --name Horizon --bundle-id dev.horizon.ios --version 0.1.0 \
    --build "${GITHUB_RUN_NUMBER:-1}" --out "$OUT"
