#!/usr/bin/env bash
# ==============================================================================
# Build OmnesAgent macOS .app bundle (with embedded Rust gateway), .dmg, and
# ditto --norsrc --noextattr .zip (SPEC-packaging-and-updates-v1 Module 2).
# ==============================================================================
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="$(grep -E '^version\s*=' "$REPO_ROOT/backend/Cargo.toml" | head -n1 | sed -E 's/.*"([^"]+)".*/\1/')"
ARCH="${OMNES_MACOS_ARCH:-$(uname -m)}"
if [[ "$ARCH" == "x86_64" ]]; then ARCH="x64"; fi
OUT_DIR="${OMNES_OUT_DIR:-$REPO_ROOT/dist}"
mkdir -p "$OUT_DIR"

echo "[macos] Building OmnesAgent v${VERSION} (${ARCH})..."
(cd "$REPO_ROOT/backend" && cargo build --release -p omnesagent)
(cd "$REPO_ROOT/frontend/desktop" && flutter build macos --release)

APP_BUNDLE="$(find "$REPO_ROOT/frontend/desktop/build/macos/Build/Products/Release" -maxdepth 1 -name '*.app' | head -n1)"
if [[ -z "$APP_BUNDLE" ]]; then
    echo "ERROR: Flutter macOS .app bundle not found" >&2
    exit 1
fi

STAGE_DIR="$OUT_DIR/macos-staging-${ARCH}"
rm -rf "$STAGE_DIR"
mkdir -p "$STAGE_DIR"
cp -R "$APP_BUNDLE" "$STAGE_DIR/OmnesAgent.app"
mkdir -p "$STAGE_DIR/OmnesAgent.app/Contents/MacOS/bin"
cp "$REPO_ROOT/backend/target/release/omnesagent" "$STAGE_DIR/OmnesAgent.app/Contents/MacOS/bin/omnesagent"
chmod +x "$STAGE_DIR/OmnesAgent.app/Contents/MacOS/bin/omnesagent"

if [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
    echo "[macos] Signing OmnesAgent.app with identity: $MACOS_SIGN_IDENTITY"
    codesign --force --deep --options runtime --timestamp --sign "$MACOS_SIGN_IDENTITY" "$STAGE_DIR/OmnesAgent.app"
fi

# Create clean ZIP without AppleDouble ._ resource forks (rscode packaging best practice)
ZIP_PATH="$OUT_DIR/OmnesAgent-v${VERSION}-macos-${ARCH}.zip"
rm -f "$ZIP_PATH"
ditto -c -k --sequesterRsrc --norsrc --noextattr --keepParent "$STAGE_DIR/OmnesAgent.app" "$ZIP_PATH"

# Create DMG with Applications symlink
DMG_ROOT="$STAGE_DIR/dmg"
mkdir -p "$DMG_ROOT"
cp -R "$STAGE_DIR/OmnesAgent.app" "$DMG_ROOT/OmnesAgent.app"
ln -s /Applications "$DMG_ROOT/Applications"

DMG_PATH="$OUT_DIR/OmnesAgent-v${VERSION}-macos-${ARCH}.dmg"
rm -f "$DMG_PATH"
hdiutil create -volname "OmnesAgent v${VERSION}" -srcfolder "$DMG_ROOT" -ov -format UDZO "$DMG_PATH"

if [[ -n "${MACOS_NOTARY_PROFILE:-}" ]]; then
    echo "[macos] Submitting DMG for notarization via profile: $MACOS_NOTARY_PROFILE"
    xcrun notarytool submit "$DMG_PATH" --keychain-profile "$MACOS_NOTARY_PROFILE" --wait
    xcrun stapler staple "$DMG_PATH"
fi

echo "[macos] Done: $DMG_PATH and $ZIP_PATH"
