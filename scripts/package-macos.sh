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

STAGE="dist/macos-stage"
APP="${STAGE}/Resume Tailor.app"

rm -rf "${STAGE}"
mkdir -p "${APP}/Contents/MacOS" "${APP}/Contents/Resources" dist

cp "${BIN}" "${APP}/Contents/MacOS/resume-tailor"
chmod +x "${APP}/Contents/MacOS/resume-tailor"
cp public/icons/icon.icns "${APP}/Contents/Resources/icon.icns"
cp LICENSE "${APP}/Contents/Resources/LICENSE"

cat > "${APP}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Resume Tailor</string>
  <key>CFBundleDisplayName</key>
  <string>Resume Tailor</string>
  <key>CFBundleIdentifier</key>
  <string>dev.resumetailor.app</string>
  <key>CFBundleExecutable</key>
  <string>resume-tailor</string>
  <key>CFBundleIconFile</key>
  <string>icon.icns</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleVersion</key>
  <string>${VER}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VER}</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

codesign --force --deep --sign - "${APP}"
cp LICENSE "${STAGE}/LICENSE"
ln -s /Applications "${STAGE}/Applications"

DMG="dist/resume-tailor-${VER}-macos-${ARCH}.dmg"
hdiutil create -volname "Resume Tailor" -srcfolder "${STAGE}" -ov -format ULFO "${DMG}"
rm -rf "${STAGE}"
