#!/usr/bin/env bash
set -euo pipefail

# Nakroth IDE — macOS 2-Format Release Packager (.dmg + .pkg)
# Produces:
#   1. dist/Nakroth-<version>-<arch>.dmg   (Drag Nakroth.app to /Applications)
#   2. dist/Nakroth-<version>-<arch>.pkg   (Installer wizard + CLI symlinks /usr/local/bin/{nakroth,nk})
#   3. dist/SHA256SUMS-macos.txt

VERSION="${NAKROTH_VERSION:-1.1.16}"
ARCH_LABEL="${NAKROTH_MAC_ARCH:-arm64}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
DIST_ROOT="${ROOT}/dist"
APP_BUNDLE="${DIST_ROOT}/Nakroth.app"

mkdir -p "${DIST_ROOT}"

if [[ "${NAKROTH_SKIP_BUILD:-0}" != "1" ]]; then
  echo "[Nakroth] Building macOS release binaries (v${VERSION}, ${ARCH_LABEL})..."
  (
    cd "${ROOT}"
    cargo build --release -p nakroth -p cli_shim -p host
  )
fi

rm -rf "${APP_BUNDLE}"
mkdir -p "${APP_BUNDLE}/Contents/MacOS" "${APP_BUNDLE}/Contents/Resources"

install -m 755 "${ROOT}/target/release/nakroth" "${APP_BUNDLE}/Contents/MacOS/nakroth"
if [ -d "${ROOT}/third-party" ]; then
  cp -R "${ROOT}/third-party" "${APP_BUNDLE}/Contents/Resources/third-party"
  # v1.1.16 Lite: no bundled extension host; never ship the RSCode tree.
  rm -rf "${APP_BUNDLE}/Contents/Resources/third-party/rscode"
fi
install -m 755 "${ROOT}/target/release/nakroth-cli" "${APP_BUNDLE}/Contents/MacOS/nakroth-cli"
install -m 755 "${ROOT}/target/release/nakroth-remote-server" "${APP_BUNDLE}/Contents/MacOS/nakroth-remote-server"

sed "s/__VERSION__/${VERSION}/g" "${SCRIPT_DIR}/Info.plist" > "${APP_BUNDLE}/Contents/Info.plist"

# Convert assets/icon/nakroth.png into native macOS Nakroth.icns
ICONSET="${DIST_ROOT}/Nakroth.iconset"
rm -rf "${ICONSET}"
mkdir -p "${ICONSET}"
SRC_PNG="${ROOT}/assets/icon/nakroth.png"
if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1 && [[ -f "${SRC_PNG}" ]]; then
  for sz in 16 32 128 256 512; do
    sips -z "${sz}" "${sz}" "${SRC_PNG}" --out "${ICONSET}/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "${sz2}" "${sz2}" "${SRC_PNG}" --out "${ICONSET}/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "${ICONSET}" -o "${APP_BUNDLE}/Contents/Resources/Nakroth.icns"
  rm -rf "${ICONSET}"
fi

# Ad-hoc sign so Apple Silicon accepts local execution cleanly
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "${APP_BUNDLE}" || true
fi

# ============================================================================
# 1. macOS .dmg (Drag-to-Applications Disk Image)
# ============================================================================
# The hosted runner fills up with build intermediates; hdiutil needs free space for the image.
# The app bundle already holds the binaries, so the whole cargo target dir can go.
rm -rf "${ROOT}/target" 2>/dev/null || true
rm -rf "${HOME}/.cargo/registry" "${HOME}/.cargo/git" 2>/dev/null || true
df -h / || true
DMG_STAGE="${DIST_ROOT}/dmg-stage"
DMG_PATH="${DIST_ROOT}/Nakroth-${VERSION}-${ARCH_LABEL}.dmg"
rm -rf "${DMG_STAGE}" "${DMG_PATH}"
mkdir -p "${DMG_STAGE}"
cp -R "${APP_BUNDLE}" "${DMG_STAGE}/Nakroth.app"
ln -s /Applications "${DMG_STAGE}/Applications"

DMG_TMP="${DIST_ROOT}/nakroth-rw.dmg"
DMG_PATH="${DIST_ROOT}/Nakroth-${VERSION}-${ARCH_LABEL}.dmg"
rm -rf "${DMG_STAGE}" "${DMG_PATH}" "${DMG_TMP}"
mkdir -p "${DMG_STAGE}"
ln -s /Applications "${DMG_STAGE}/Applications"

# `hdiutil create -srcfolder` sizes the staging image from the source and can fail with
# "No space left on device" on hosted runners. Build an explicitly sized read/write image,
# populate it, then compress it.
hdiutil create -size 4g -fs HFS+ -volname "Nakroth ${VERSION}" -ov "${DMG_TMP}"
MOUNT_POINT="${DIST_ROOT}/dmg-mount"
rm -rf "${MOUNT_POINT}"
mkdir -p "${MOUNT_POINT}"
hdiutil attach "${DMG_TMP}" -nobrowse -readwrite -mountpoint "${MOUNT_POINT}"
cp -R "${APP_BUNDLE}" "${MOUNT_POINT}/Nakroth.app"
ln -s /Applications "${MOUNT_POINT}/Applications"
sync
for attempt in 1 2 3 4 5; do
  if hdiutil detach "${MOUNT_POINT}" 2>/dev/null; then break; fi
  sleep 2
  if [[ "${attempt}" == "5" ]]; then hdiutil detach "${MOUNT_POINT}" -force; fi
done
hdiutil convert "${DMG_TMP}" -format UDZO -o "${DIST_ROOT}/Nakroth-${VERSION}-${ARCH_LABEL}" -ov
rm -f "${DMG_TMP}"
rm -rf "${DMG_STAGE}"
echo "[Nakroth] .dmg created: ${DMG_PATH}"

# ============================================================================
# 2. macOS .pkg (Installer Wizard + CLI symlinks)
# ============================================================================
PKG_ROOT="${DIST_ROOT}/pkg-root"
PKG_SCRIPTS="${DIST_ROOT}/pkg-scripts"
PKG_COMP="${DIST_ROOT}/Nakroth-component.pkg"
PKG_PATH="${DIST_ROOT}/Nakroth-${VERSION}-${ARCH_LABEL}.pkg"
rm -rf "${PKG_ROOT}" "${PKG_SCRIPTS}" "${PKG_COMP}" "${PKG_PATH}"
mkdir -p "${PKG_ROOT}/Applications" "${PKG_SCRIPTS}"
cp -R "${APP_BUNDLE}" "${PKG_ROOT}/Applications/Nakroth.app"

cat > "${PKG_SCRIPTS}/postinstall" <<'EOF'
#!/usr/bin/env sh
set -eu
mkdir -p /usr/local/bin
ln -sf /Applications/Nakroth.app/Contents/MacOS/nakroth /usr/local/bin/nakroth
ln -sf /Applications/Nakroth.app/Contents/MacOS/nakroth-cli /usr/local/bin/nakroth-cli
ln -sf /Applications/Nakroth.app/Contents/MacOS/nakroth-cli /usr/local/bin/nk
ln -sf /Applications/Nakroth.app/Contents/MacOS/nakroth-remote-server /usr/local/bin/nakroth-remote-server
exit 0
EOF
chmod 755 "${PKG_SCRIPTS}/postinstall"

pkgbuild \
  --root "${PKG_ROOT}" \
  --scripts "${PKG_SCRIPTS}" \
  --identifier "dev.nakroth.ide" \
  --version "${VERSION}" \
  --install-location "/" \
  "${PKG_COMP}"

productbuild \
  --package "${PKG_COMP}" \
  "${PKG_PATH}"

rm -rf "${PKG_ROOT}" "${PKG_SCRIPTS}" "${PKG_COMP}" "${APP_BUNDLE}"
echo "[Nakroth] .pkg created: ${PKG_PATH}"

# Optional Apple Developer Code Signing & Notarization when secrets are configured
if [ -n "${APPLE_SIGN_IDENTITY:-}" ]; then
  echo "[Nakroth] Signing macOS artifacts with identity ${APPLE_SIGN_IDENTITY}..."
  codesign --force --options runtime --timestamp --sign "${APPLE_SIGN_IDENTITY}" "${DMG_PATH}" || true
  if [ -n "${APPLE_NOTARY_APPLE_ID:-}" ] && [ -n "${APPLE_NOTARY_PASSWORD:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ]; then
    xcrun notarytool submit "${DMG_PATH}" --apple-id "${APPLE_NOTARY_APPLE_ID}" --password "${APPLE_NOTARY_PASSWORD}" --team-id "${APPLE_TEAM_ID}" --wait
    xcrun stapler staple "${DMG_PATH}" || true
  fi
fi

# ============================================================================
# 3. SHA-256 Checksums
# ============================================================================
(
  cd "${DIST_ROOT}"
  shasum -a 256 "Nakroth-${VERSION}-${ARCH_LABEL}.dmg" "Nakroth-${VERSION}-${ARCH_LABEL}.pkg" > SHA256SUMS-macos.txt
)
echo "[Nakroth] macOS 2-format packaging complete."
