#!/usr/bin/env bash
# ==============================================================================
# Build Debian/Ubuntu .deb package for OmnesAgent Desktop ADE + Rust Gateway
# Output: dist/omnesagent-desktop_<ver>_amd64.deb
# ==============================================================================
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
VERSION="$(grep -E '^version\s*=' "$REPO_ROOT/backend/Cargo.toml" | head -n1 | sed -E 's/.*"([^"]+)".*/\1/')"
ARCH="${OMNES_DEB_ARCH:-amd64}"
OUT_DIR="${OMNES_OUT_DIR:-$REPO_ROOT/dist}"
mkdir -p "$OUT_DIR"

echo "[deb] Building OmnesAgent Desktop v${VERSION} (${ARCH})..."
(cd "$REPO_ROOT/backend" && cargo build --release -p omnesagent)
(cd "$REPO_ROOT/frontend/desktop" && flutter build linux --release)

BUNDLE_DIR="$REPO_ROOT/frontend/desktop/build/linux/x64/release/bundle"
if [[ ! -d "$BUNDLE_DIR" ]]; then
    echo "ERROR: Flutter Linux bundle not found at $BUNDLE_DIR" >&2
    exit 1
fi

PKG_ROOT="$OUT_DIR/deb-staging-${VERSION}"
rm -rf "$PKG_ROOT"
mkdir -p "$PKG_ROOT/DEBIAN"
mkdir -p "$PKG_ROOT/opt/omnesagent/bin"
mkdir -p "$PKG_ROOT/usr/bin"
mkdir -p "$PKG_ROOT/usr/share/applications"
mkdir -p "$PKG_ROOT/usr/share/icons/hicolor/scalable/apps"

cp -R "$BUNDLE_DIR/"* "$PKG_ROOT/opt/omnesagent/"
cp "$REPO_ROOT/backend/target/release/omnesagent" "$PKG_ROOT/opt/omnesagent/bin/omnesagent"
chmod 755 "$PKG_ROOT/opt/omnesagent/bin/omnesagent"

BIN_NAME="$(find "$PKG_ROOT/opt/omnesagent" -maxdepth 1 -type f -executable | head -n1 | xargs -r basename)"
cat > "$PKG_ROOT/usr/bin/omnesagent-desktop" <<EOF
#!/usr/bin/env bash
exec /opt/omnesagent/${BIN_NAME:-omnes_desktop} "\$@"
EOF
chmod 755 "$PKG_ROOT/usr/bin/omnesagent-desktop"

cp "$REPO_ROOT/packaging/linux/deb/omnesagent.desktop" "$PKG_ROOT/usr/share/applications/omnesagent.desktop"
if [[ -f "$REPO_ROOT/frontend/desktop/assets/Logo/OA_icon.svg" ]]; then
    cp "$REPO_ROOT/frontend/desktop/assets/Logo/OA_icon.svg" "$PKG_ROOT/usr/share/icons/hicolor/scalable/apps/omnesagent.svg"
fi

cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: omnesagent-desktop
Version: ${VERSION}
Section: devel
Priority: optional
Architecture: ${ARCH}
Maintainer: OmnesProducts <maintainers@omnesproducts.org>
Depends: libgtk-3-0, liblzma5, libstdc++6, ca-certificates
Description: OmnesAgent Desktop ADE and local Rust AI Gateway
 Personal single-operator AI workstation combining a native Flutter desktop
 client with a high-performance Rust gateway daemon.
EOF

cat > "$PKG_ROOT/DEBIAN/postinst" <<'EOF'
#!/usr/bin/env bash
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q /usr/share/icons/hicolor || true
EOF
chmod 755 "$PKG_ROOT/DEBIAN/postinst"

DEB_PATH="$OUT_DIR/omnesagent-desktop_${VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "$PKG_ROOT" "$DEB_PATH"
echo "[deb] Done: $DEB_PATH"
