#!/usr/bin/env bash
# ==============================================================================
# Build OmnesAgent Server / Web release bundle (Linux amd64 / arm64)
# Output: dist/omnesagent-server-v<ver>-linux-<arch>.tar.gz
# ==============================================================================
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="$(grep -E '^version\s*=' "$REPO_ROOT/backend/Cargo.toml" | head -n1 | sed -E 's/.*"([^"]+)".*/\1/')"
RAW_ARCH="${OMNES_SERVER_ARCH:-$(uname -m)}"
case "$RAW_ARCH" in
    x86_64|amd64) ARCH="amd64" ;;
    aarch64|arm64) ARCH="arm64" ;;
    *) ARCH="$RAW_ARCH" ;;
esac
OUT_DIR="${OMNES_OUT_DIR:-$REPO_ROOT/dist}"
mkdir -p "$OUT_DIR"

echo "[server] Building OmnesAgent Server/Web v${VERSION} (linux-${ARCH})..."
(cd "$REPO_ROOT/backend" && cargo build --release -p omnesagent)
(cd "$REPO_ROOT/frontend/web" && flutter build web --release)

STAGE_DIR="$OUT_DIR/server-staging-v${VERSION}-${ARCH}"
rm -rf "$STAGE_DIR"
mkdir -p "$STAGE_DIR/bin" "$STAGE_DIR/web_dist" "$STAGE_DIR/scripts"

cp "$REPO_ROOT/backend/target/release/omnesagent" "$STAGE_DIR/bin/omnesagent"
chmod 755 "$STAGE_DIR/bin/omnesagent"
cp -R "$REPO_ROOT/frontend/web/build/web/"* "$STAGE_DIR/web_dist/"
cp "$REPO_ROOT/scripts/vps_install.sh" "$STAGE_DIR/scripts/vps_install.sh"
cp "$REPO_ROOT/scripts/omnesagent-update.sh" "$STAGE_DIR/scripts/omnesagent-update.sh"
printf '%s\n' "$VERSION" > "$STAGE_DIR/version.txt"

TAR_PATH="$OUT_DIR/omnesagent-server-v${VERSION}-linux-${ARCH}.tar.gz"
tar -C "$STAGE_DIR" -czf "$TAR_PATH" .
rm -rf "$STAGE_DIR"
echo "[server] Done: $TAR_PATH"
