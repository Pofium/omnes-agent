#!/usr/bin/env bash
# ==============================================================================
# OmnesAgent — Zero-Downtime Atomic Update Script (GitHub Releases + Source fallback)
# Usage:
#   sudo ./omnesagent-update.sh [--from-release] [--version latest|vX.Y.Z] [--repo Pofium/omnes-agent]
#   sudo ./omnesagent-update.sh --from-source [--branch main]
# ==============================================================================
set -euo pipefail

APP_DIR="/opt/omnesagent"
SOURCE_DIR="$APP_DIR/source"
MODE="release"
VERSION="latest"
REPO="${OMNES_UPDATE_REPO:-Pofium/omnes-agent}"
BRANCH="main"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --from-release)
            MODE="release"
            shift
            ;;
        --from-source)
            MODE="source"
            shift
            ;;
        --version)
            VERSION="$2"
            shift 2
            ;;
        --repo)
            REPO="$2"
            shift 2
            ;;
        --branch)
            BRANCH="$2"
            shift 2
            ;;
        *)
            shift
            ;;
    esac
done

if [[ $EUID -ne 0 ]]; then
    echo "ERROR: This script must be run as root (use sudo)." >&2
    exit 1
fi

PREV_TARGET=""
if [[ -L "$APP_DIR/current" ]]; then
    PREV_TARGET="$(readlink -f "$APP_DIR/current")"
fi

rollback_if_needed() {
    if [[ -n "$PREV_TARGET" && -d "$PREV_TARGET" ]]; then
        echo "WARNING: Health check failed! Rolling back to $PREV_TARGET..." >&2
        ln -sfn "$PREV_TARGET" "$APP_DIR/current"
        systemctl restart omnesagent || true
    fi
}

verify_health() {
    for _ in $(seq 1 15); do
        if curl -fsS http://127.0.0.1:42617/health >/dev/null 2>&1 || curl -fsS http://127.0.0.1:42617/api/health >/dev/null 2>&1; then
            return 0
        fi
        sleep 1
    done
    return 1
}

if [[ "$MODE" == "release" ]]; then
    RAW_ARCH="$(uname -m)"
    case "$RAW_ARCH" in
        x86_64|amd64) ARCH="amd64" ;;
        aarch64|arm64) ARCH="arm64" ;;
        *) echo "ERROR: Unsupported architecture: $RAW_ARCH" >&2; exit 1 ;;
    esac

    TMP_DIR="$(mktemp -d)"
    trap 'rm -rf "$TMP_DIR"' EXIT

    if [[ "$VERSION" == "latest" ]]; then
        MANIFEST_URL="https://github.com/${REPO}/releases/latest/download/latest.json"
    else
        TAG="v${VERSION#v}"
        MANIFEST_URL="https://github.com/${REPO}/releases/download/${TAG}/latest.json"
    fi

    echo "=== OmnesAgent Update: Fetching manifest from $MANIFEST_URL ==="
    curl -fsSL "$MANIFEST_URL" -o "$TMP_DIR/latest.json"

    ASSET_KEY="server-linux-${ARCH}"
    read -r TARGET_VER ASSET_NAME ASSET_URL ASSET_SHA < <(
        python3 - "$TMP_DIR/latest.json" "$ASSET_KEY" <<'PY'
import json, sys
data = json.load(open(sys.argv[1], encoding="utf-8"))
asset = data["assets"][sys.argv[2]]
print(data["version"], asset["name"], asset["url"], asset["sha256"])
PY
    )

    echo "Target version: v${TARGET_VER} ($ASSET_NAME)"
    curl -fsSL "$ASSET_URL" -o "$TMP_DIR/$ASSET_NAME"
    echo "${ASSET_SHA}  $TMP_DIR/$ASSET_NAME" | sha256sum -c -

    RELEASE_DIR="$APP_DIR/releases/v${TARGET_VER}"
    rm -rf "$RELEASE_DIR"
    mkdir -p "$RELEASE_DIR"
    tar -xzf "$TMP_DIR/$ASSET_NAME" -C "$RELEASE_DIR"
    chmod 755 "$RELEASE_DIR/bin/omnesagent"
else
    echo "=== OmnesAgent Update: Pulling latest source ($BRANCH) ==="
    cd "$SOURCE_DIR"
    git fetch --all
    git checkout "$BRANCH"
    git pull origin "$BRANCH"

    GIT_SHA="$(git rev-parse --short HEAD)"
    RELEASE_DIR="$APP_DIR/releases/$GIT_SHA"
    mkdir -p "$RELEASE_DIR"/{bin,web_dist}
    (cd "$SOURCE_DIR/backend" && cargo build --release -p omnesagent)
    cp "$SOURCE_DIR/backend/target/release/omnesagent" "$RELEASE_DIR/bin/omnesagent"
    (cd "$SOURCE_DIR/frontend/web" && flutter build web --release)
    cp -R "$SOURCE_DIR/frontend/web/build/web/"* "$RELEASE_DIR/web_dist/"
fi

ln -sfn "$RELEASE_DIR" "$APP_DIR/current"
systemctl restart omnesagent

if ! verify_health; then
    rollback_if_needed
    echo "ERROR: Updated OmnesAgent failed health check and was rolled back." >&2
    exit 1
fi

echo "=== OmnesAgent successfully updated to $RELEASE_DIR ==="
