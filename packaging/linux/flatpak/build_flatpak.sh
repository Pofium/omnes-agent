#!/usr/bin/env bash
# ==============================================================================
# Build single-file Flatpak bundle for OmnesAgent Desktop ADE + Rust Gateway
# Output: dist/OmnesAgent-v<ver>-x86_64.flatpak
# ==============================================================================
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
FLATPAK_DIR="$REPO_ROOT/packaging/linux/flatpak"
VERSION="$(grep -E '^version\s*=' "$REPO_ROOT/backend/Cargo.toml" | head -n1 | sed -E 's/.*"([^"]+)".*/\1/')"
OUT_DIR="${OMNES_OUT_DIR:-$REPO_ROOT/dist}"
mkdir -p "$OUT_DIR"

BUNDLE_DIR="$REPO_ROOT/frontend/desktop/build/linux/x64/release/bundle"
GATEWAY_BIN="$REPO_ROOT/backend/target/release/omnesagent"

if [[ ! -f "$GATEWAY_BIN" ]]; then
    (cd "$REPO_ROOT/backend" && cargo build --release -p omnesagent)
fi
if [[ ! -d "$BUNDLE_DIR" ]]; then
    (cd "$REPO_ROOT/frontend/desktop" && flutter build linux --release)
fi

STAGING="$FLATPAK_DIR/staging"
rm -rf "$STAGING"
mkdir -p "$STAGING/bundle/bin"
cp -R "$BUNDLE_DIR/"* "$STAGING/bundle/"
cp "$GATEWAY_BIN" "$STAGING/bundle/bin/omnesagent"
chmod 755 "$STAGING/bundle/bin/omnesagent"

BIN_NAME="$(find "$STAGING/bundle" -maxdepth 1 -type f -executable | head -n1 | xargs -r basename)"
cat > "$STAGING/omnesagent-wrapper.sh" <<EOF
#!/usr/bin/env bash
exec /app/opt/omnesagent/${BIN_NAME:-omnes_desktop} "\$@"
EOF
chmod 755 "$STAGING/omnesagent-wrapper.sh"

sed 's/^Icon=.*/Icon=org.omnesproducts.OmnesAgent/' "$REPO_ROOT/packaging/linux/deb/omnesagent.desktop" \
    > "$STAGING/org.omnesproducts.OmnesAgent.desktop"
cp "$FLATPAK_DIR/org.omnesproducts.OmnesAgent.metainfo.xml" "$STAGING/org.omnesproducts.OmnesAgent.metainfo.xml"
cp "$REPO_ROOT/frontend/desktop/assets/Logo/OA_icon.svg" "$STAGING/org.omnesproducts.OmnesAgent.svg"

flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo || true
flatpak-builder --user --force-clean --install-deps-from=flathub \
    --repo="$OUT_DIR/flatpak-repo" \
    "$OUT_DIR/flatpak-build" \
    "$FLATPAK_DIR/org.omnesproducts.OmnesAgent.yml"

BUNDLE_OUT="$OUT_DIR/OmnesAgent-v${VERSION}-x86_64.flatpak"
flatpak build-bundle "$OUT_DIR/flatpak-repo" "$BUNDLE_OUT" org.omnesproducts.OmnesAgent
rm -rf "$STAGING"
echo "[flatpak] Done: $BUNDLE_OUT"
