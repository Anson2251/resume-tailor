#!/usr/bin/env bash
set -euo pipefail

RAW_VER="${1:-$(grep -m1 '^version = ' Cargo.toml | sed -E 's/version = "(.*)"/\1/')}"
VER="${RAW_VER#v}"
TARGET="${2:-}"

if [ -n "${TARGET}" ]; then
  BIN="target/${TARGET}/release/resume-tailor"
  case "${TARGET}" in
    aarch64-*|arm64-*) ARCH="arm64" ;;
    x86_64-*|amd64-*) ARCH="amd64" ;;
    *) ARCH="$(uname -m)" ;;
  esac
else
  BIN="target/release/resume-tailor"
  case "$(uname -m)" in
    arm64|aarch64) ARCH="arm64" ;;
    x86_64|amd64) ARCH="amd64" ;;
    *) ARCH="$(uname -m)" ;;
  esac
fi

PKG_NAME="resume-tailor-${VER}-linux-${ARCH}"
STAGE="dist/${PKG_NAME}"

rm -rf "${STAGE}"
mkdir -p \
  "${STAGE}/icons/hicolor/16x16/apps" \
  "${STAGE}/icons/hicolor/32x32/apps" \
  "${STAGE}/icons/hicolor/192x192/apps" \
  "${STAGE}/icons/hicolor/512x512/apps" \
  "${STAGE}/icons/hicolor/scalable/apps"

cp "${BIN}" "${STAGE}/resume-tailor"
chmod +x "${STAGE}/resume-tailor"
cp LICENSE "${STAGE}/LICENSE"
cp public/icons/favicon-16x16.png "${STAGE}/icons/hicolor/16x16/apps/resume-tailor.png"
cp public/icons/favicon-32x32.png "${STAGE}/icons/hicolor/32x32/apps/resume-tailor.png"
cp public/icons/icon-192.png "${STAGE}/icons/hicolor/192x192/apps/resume-tailor.png"
cp public/icons/icon-512.png "${STAGE}/icons/hicolor/512x512/apps/resume-tailor.png"
cp public/icons/favicon.svg "${STAGE}/icons/hicolor/scalable/apps/resume-tailor.svg"

cat > "${STAGE}/resume-tailor.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Resume Tailor
Comment=Local-first resume and cover letter tailoring workbench
Exec=resume-tailor
Icon=resume-tailor
Terminal=false
Categories=Office;Utility;
EOF

cat > "${STAGE}/install.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
DIR="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor" "$HOME/.local/share/licenses/resume-tailor"
install -m 755 "$DIR/resume-tailor" "$HOME/.local/bin/resume-tailor"
install -m 644 "$DIR/resume-tailor.desktop" "$HOME/.local/share/applications/resume-tailor.desktop"
install -m 644 "$DIR/LICENSE" "$HOME/.local/share/licenses/resume-tailor/LICENSE"
cp -r "$DIR/icons/hicolor/"* "$HOME/.local/share/icons/hicolor/"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$HOME/.local/share/applications" || true
echo "Installed resume-tailor to $HOME/.local/bin/resume-tailor"
EOF
chmod +x "${STAGE}/install.sh"

tar -C dist -czf "dist/${PKG_NAME}.tar.gz" "${PKG_NAME}"
rm -rf "${STAGE}"
