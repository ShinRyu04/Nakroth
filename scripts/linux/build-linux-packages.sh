#!/usr/bin/env bash
set -euo pipefail

# Nakroth IDE — Linux x86_64 3-Format Release Packager
# Produces:
#   1. dist/nakroth_<version>_amd64.deb         (Debian / Ubuntu / Mint / Pop!_OS)
#   2. dist/nakroth-<version>-1.x86_64.rpm      (Fedora / openSUSE / RHEL / Rocky)
#   3. dist/Nakroth-<version>-x86_64.AppImage   (Universal Linux)
#   4. dist/SHA256SUMS-linux.txt
#
# Ubuntu/Debian build prerequisites:
#   sudo apt-get update && sudo apt-get install -y \
#     build-essential pkg-config clang cmake libssl-dev rpm file \
#     libvulkan-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
#     libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
#     libfontconfig1-dev libfreetype6-dev libasound2-dev

VERSION="${NAKROTH_VERSION:-1.1.17}"
ARCH_DEB="amd64"
ARCH_RPM="x86_64"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
DIST_ROOT="${ROOT}/dist"

mkdir -p "${DIST_ROOT}"

if [[ "${NAKROTH_SKIP_BUILD:-0}" != "1" ]]; then
  echo "[Nakroth] Building Linux release binaries (v${VERSION})..."
  (
    cd "${ROOT}"
    cargo build --release -p nakroth -p cli_shim -p host
  )
fi

BIN_APP="${ROOT}/target/release/nakroth"
BIN_CLI="${ROOT}/target/release/nakroth-cli"
BIN_SRV="${ROOT}/target/release/nakroth-remote-server"
ICON_PNG="${ROOT}/assets/icon/nakroth.png"
DESKTOP_FILE="${SCRIPT_DIR}/nakroth.desktop"

# ============================================================================
# 1. Debian / Ubuntu .deb
# ============================================================================
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_STAGE="${DIST_ROOT}/deb-stage"
  rm -rf "${DEB_STAGE}"
  mkdir -p \
    "${DEB_STAGE}/DEBIAN" \
    "${DEB_STAGE}/opt/nakroth/bin" \
    "${DEB_STAGE}/usr/bin" \
    "${DEB_STAGE}/usr/share/applications" \
    "${DEB_STAGE}/usr/share/icons/hicolor/256x256/apps"

  install -m 755 "${BIN_APP}" "${DEB_STAGE}/opt/nakroth/nakroth"
  if [[ -d "${ROOT}/third-party" ]]; then
    cp -R "${ROOT}/third-party" "${DEB_STAGE}/opt/nakroth/third-party"
    rm -rf "${DEB_STAGE}/opt/nakroth/third-party/rscode"
  else
    mkdir -p "${DEB_STAGE}/opt/nakroth/third-party"
  fi
  install -m 755 "${BIN_CLI}" "${DEB_STAGE}/opt/nakroth/bin/nakroth-cli"
  install -m 755 "${BIN_SRV}" "${DEB_STAGE}/opt/nakroth/bin/nakroth-remote-server"
  ln -s /opt/nakroth/nakroth "${DEB_STAGE}/usr/bin/nakroth"
  ln -s /opt/nakroth/bin/nakroth-cli "${DEB_STAGE}/usr/bin/nakroth-cli"
  ln -s /opt/nakroth/bin/nakroth-cli "${DEB_STAGE}/usr/bin/nk"
  ln -s /opt/nakroth/bin/nakroth-remote-server "${DEB_STAGE}/usr/bin/nakroth-remote-server"

  install -m 644 "${DESKTOP_FILE}" "${DEB_STAGE}/usr/share/applications/nakroth.desktop"
  install -m 644 "${ICON_PNG}" "${DEB_STAGE}/usr/share/icons/hicolor/256x256/apps/nakroth.png"

  INSTALLED_KB="$(du -sk "${DEB_STAGE}" | awk '{print $1}')"
  cat > "${DEB_STAGE}/DEBIAN/control" <<EOF
Package: nakroth
Version: ${VERSION}
Section: devel
Priority: optional
Architecture: ${ARCH_DEB}
Installed-Size: ${INSTALLED_KB}
Maintainer: Nakroth Engineering <support@nakroth.dev>
Depends: libc6, libgcc-s1, libstdc++6, libxkbcommon0, libvulkan1, libfontconfig1
Recommends: zenity | kdialog, git, openssh-client
Description: Nakroth — Abyssal AI Command IDE & Multi-Agent Cockpit
 Native Rust GPUI AI-first code editor, multi-agent cockpit (Claude Code,
 Google Antigravity, Codex, OpenCode), Fleet mode, Studio mode, and native
 viewers with zero Electron/Chromium bloat.
EOF

  DEB_PATH="${DIST_ROOT}/nakroth_${VERSION}_${ARCH_DEB}.deb"
  rm -f "${DEB_PATH}"
  dpkg-deb --root-owner-group --build "${DEB_STAGE}" "${DEB_PATH}"
  rm -rf "${DEB_STAGE}"
  echo "[Nakroth] .deb created: ${DEB_PATH}"
else
  echo "[Nakroth] Warning: dpkg-deb not found; skipping .deb" >&2
fi

# ============================================================================
# 2. Fedora / openSUSE / RHEL .rpm
# ============================================================================
if command -v rpmbuild >/dev/null 2>&1; then
  RPM_TOP="${DIST_ROOT}/rpmbuild"
  rm -rf "${RPM_TOP}"
  mkdir -p "${RPM_TOP}"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}

  cat > "${RPM_TOP}/SPECS/nakroth.spec" <<EOF
%global debug_package %{nil}
%define _build_id_links none

Name:           nakroth
Version:        ${VERSION}
Release:        1
Summary:        Nakroth — Abyssal AI Command IDE & Multi-Agent Cockpit
License:        AGPL-3.0-only
URL:            https://github.com/ShinRyu04/Nakroth
AutoReqProv:    no
Requires:       libxkbcommon, vulkan-loader, fontconfig

%description
Native Rust GPUI AI-first code editor, multi-agent cockpit (Claude Code,
Google Antigravity, Codex, OpenCode), Fleet mode, Studio mode, and native
viewers with zero Electron/Chromium bloat.

%install
mkdir -p %{buildroot}/opt/nakroth/bin
mkdir -p %{buildroot}/usr/bin
mkdir -p %{buildroot}/usr/share/applications
mkdir -p %{buildroot}/usr/share/icons/hicolor/256x256/apps
install -m 755 "${BIN_APP}" %{buildroot}/opt/nakroth/nakroth
if [[ -d "${ROOT}/third-party" ]]; then
  cp -R "${ROOT}/third-party" %{buildroot}/opt/nakroth/third-party
  rm -rf %{buildroot}/opt/nakroth/third-party/rscode
else
  mkdir -p %{buildroot}/opt/nakroth/third-party
fi
install -m 755 "${BIN_CLI}" %{buildroot}/opt/nakroth/bin/nakroth-cli
install -m 755 "${BIN_SRV}" %{buildroot}/opt/nakroth/bin/nakroth-remote-server
ln -s /opt/nakroth/nakroth %{buildroot}/usr/bin/nakroth
ln -s /opt/nakroth/bin/nakroth-cli %{buildroot}/usr/bin/nakroth-cli
ln -s /opt/nakroth/bin/nakroth-cli %{buildroot}/usr/bin/nk
ln -s /opt/nakroth/bin/nakroth-remote-server %{buildroot}/usr/bin/nakroth-remote-server
install -m 644 "${DESKTOP_FILE}" %{buildroot}/usr/share/applications/nakroth.desktop
install -m 644 "${ICON_PNG}" %{buildroot}/usr/share/icons/hicolor/256x256/apps/nakroth.png

%files
/opt/nakroth/third-party
/opt/nakroth/nakroth
/opt/nakroth/bin/nakroth-cli
/opt/nakroth/bin/nakroth-remote-server
/usr/bin/nakroth
/usr/bin/nakroth-cli
/usr/bin/nk
/usr/bin/nakroth-remote-server
/usr/share/applications/nakroth.desktop
/usr/share/icons/hicolor/256x256/apps/nakroth.png
EOF

  rpmbuild --define "_topdir ${RPM_TOP}" --target "${ARCH_RPM}" -bb "${RPM_TOP}/SPECS/nakroth.spec"
  RPM_OUT="$(find "${RPM_TOP}/RPMS" -name '*.rpm' | head -n 1)"
  if [[ -n "${RPM_OUT}" && -f "${RPM_OUT}" ]]; then
    RPM_DEST="${DIST_ROOT}/nakroth-${VERSION}-1.${ARCH_RPM}.rpm"
    cp -f "${RPM_OUT}" "${RPM_DEST}"
    echo "[Nakroth] .rpm created: ${RPM_DEST}"
  fi
  rm -rf "${RPM_TOP}"
else
  echo "[Nakroth] Warning: rpmbuild not found (install package 'rpm'); skipping .rpm" >&2
fi

# ============================================================================
# 3. Universal Linux .AppImage
# ============================================================================
APPIMAGETOOL_BIN="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
if [[ -n "${APPIMAGETOOL_BIN}" ]]; then
  APPDIR="${DIST_ROOT}/Nakroth.AppDir"
  rm -rf "${APPDIR}"
  mkdir -p "${APPDIR}/usr/bin" "${APPDIR}/usr/share/icons/hicolor/256x256/apps"
  install -m 755 "${BIN_APP}" "${APPDIR}/usr/bin/nakroth"
  if [[ -d "${ROOT}/third-party" ]]; then
    cp -R "${ROOT}/third-party" "${APPDIR}/usr/bin/third-party"
    rm -rf "${APPDIR}/usr/bin/third-party/rscode"
  fi
  install -m 755 "${BIN_CLI}" "${APPDIR}/usr/bin/nakroth-cli"
  install -m 755 "${BIN_SRV}" "${APPDIR}/usr/bin/nakroth-remote-server"
  ln -s nakroth-cli "${APPDIR}/usr/bin/nk"
  install -m 644 "${DESKTOP_FILE}" "${APPDIR}/nakroth.desktop"
  install -m 644 "${ICON_PNG}" "${APPDIR}/nakroth.png"
  install -m 644 "${ICON_PNG}" "${APPDIR}/usr/share/icons/hicolor/256x256/apps/nakroth.png"

  cat > "${APPDIR}/AppRun" <<'EOF'
#!/usr/bin/env sh
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="${HERE}/usr/bin:${PATH}"
exec "${HERE}/usr/bin/nakroth" "$@"
EOF
  chmod 755 "${APPDIR}/AppRun"

  APPIMAGE_PATH="${DIST_ROOT}/Nakroth-${VERSION}-x86_64.AppImage"
  rm -f "${APPIMAGE_PATH}"
  APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "${APPIMAGETOOL_BIN}" "${APPDIR}" "${APPIMAGE_PATH}"
  chmod 755 "${APPIMAGE_PATH}"
  rm -rf "${APPDIR}"
  echo "[Nakroth] .AppImage created: ${APPIMAGE_PATH}"
else
  echo "[Nakroth] Warning: appimagetool not found; skipping .AppImage" >&2
fi

# ============================================================================
# 4. SHA-256 Checksums
# ============================================================================
(
  cd "${DIST_ROOT}"
  sha256sum nakroth_*.deb nakroth-*.rpm Nakroth-*.AppImage 2>/dev/null > SHA256SUMS-linux.txt || true
)
echo "[Nakroth] Linux 3-format packaging complete."
