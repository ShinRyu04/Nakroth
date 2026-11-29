#!/usr/bin/env sh
set -eu

MANIFEST_URL="https://github.com/ShinRyu04/Nakroth/releases/latest/download/latest.json"
OS="$(uname -s)"
ARCH="$(uname -m)"

echo "[Nakroth] Detecting platform (${OS} / ${ARCH})..."
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

MANIFEST="${TMP_DIR}/latest.json"
curl -fsSL "$MANIFEST_URL" -o "$MANIFEST"

get_field() {
  key="$1"
  grep -A4 "\"${key}\"" "$MANIFEST" | grep '"url"' | head -n 1 | sed 's/.*"url"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/'
}

if [ "$OS" = "Darwin" ]; then
  URL="$(get_field macos_pkg)"
  OUT="${TMP_DIR}/Nakroth.pkg"
  echo "[Nakroth] Downloading macOS installer (.pkg)..."
  curl -fsSL "$URL" -o "$OUT"
  echo "[Nakroth] Installing to /Applications (sudo required)..."
  sudo installer -pkg "$OUT" -target /
  sudo xattr -cr /Applications/Nakroth.app 2>/dev/null || true
  echo "[Nakroth] Installed! Run 'nakroth' or open Nakroth.app."
elif [ "$OS" = "Linux" ]; then
  if command -v apt-get >/dev/null 2>&1; then
    URL="$(get_field linux_deb)"
    OUT="${TMP_DIR}/nakroth.deb"
    echo "[Nakroth] Downloading Debian/Ubuntu package (.deb)..."
    curl -fsSL "$URL" -o "$OUT"
    sudo apt-get install -y "$OUT"
  elif command -v dnf >/dev/null 2>&1; then
    URL="$(get_field linux_rpm)"
    OUT="${TMP_DIR}/nakroth.rpm"
    echo "[Nakroth] Downloading Fedora/RHEL package (.rpm)..."
    curl -fsSL "$URL" -o "$OUT"
    sudo dnf install -y "$OUT"
  else
    URL="$(get_field linux_appimage)"
    DEST="${HOME}/.local/bin/nakroth"
    mkdir -p "${HOME}/.local/bin"
    echo "[Nakroth] Downloading Universal AppImage to ${DEST}..."
    curl -fsSL "$URL" -o "$DEST"
    chmod +x "$DEST"
    echo "[Nakroth] Installed AppImage at ${DEST}. Ensure ~/.local/bin is in your PATH."
  fi
  echo "[Nakroth] Installation complete. Launch with: nakroth"
else
  echo "[Nakroth] Unsupported OS: ${OS}. Download manually from https://github.com/ShinRyu04/Nakroth/releases/latest" >&2
  exit 1
fi
