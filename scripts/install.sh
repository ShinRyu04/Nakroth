#!/usr/bin/env sh
set -eu

MANIFEST_URL="https://github.com/ShinRyu04/Nakroth/releases/latest/download/latest.json"
TRUSTED_PREFIX="https://github.com/ShinRyu04/Nakroth/releases/download/"
OS="$(uname -s)"
ARCH="$(uname -m)"

echo "[Nakroth] Detecting platform (${OS} / ${ARCH})..."
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

MANIFEST="${TMP_DIR}/latest.json"
curl -fsSL -H "User-Agent: Nakroth-Installer" "$MANIFEST_URL" -o "$MANIFEST"

get_field() {
  key="$1"
  field="$2"
  grep -A6 "\"${key}\"" "$MANIFEST" | grep "\"${field}\"" | head -n 1 | sed "s/.*\"${field}\"[[:space:]]*:[[:space:]]*\"\([^\"]*\)\".*/\1/"
}

verify_and_download() {
  key="$1"
  out="$2"
  url="$(get_field "$key" "url")"
  expected_sha="$(get_field "$key" "sha256" | tr '[:upper:]' '[:lower:]')"
  if [ -z "$url" ] || [ -z "$expected_sha" ]; then
    echo "[Nakroth] Error: release manifest missing url or sha256 for ${key}." >&2
    exit 1
  fi
  case "$url" in
    "${TRUSTED_PREFIX}"*) ;;
    *)
      echo "[Nakroth] Error: refusing untrusted download URL: ${url}" >&2
      exit 1
      ;;
  esac
  case "$expected_sha" in
    *[!0-9a-f]*)
      echo "[Nakroth] Error: invalid SHA-256 format for ${key}." >&2
      exit 1
      ;;
  esac
  if [ "${#expected_sha}" -ne 64 ]; then
    echo "[Nakroth] Error: invalid SHA-256 length for ${key}." >&2
    exit 1
  fi

  curl -fsSL "$url" -o "$out"

  if command -v sha256sum >/dev/null 2>&1; then
    actual_sha="$(sha256sum "$out" | awk '{print tolower($1)}')"
  elif command -v shasum >/dev/null 2>&1; then
    actual_sha="$(shasum -a 256 "$out" | awk '{print tolower($1)}')"
  else
    echo "[Nakroth] Error: neither sha256sum nor shasum is installed to verify package integrity." >&2
    exit 1
  fi

  if [ "$actual_sha" != "$expected_sha" ]; then
    rm -f "$out"
    echo "[Nakroth] Error: SHA-256 mismatch for ${key} (expected ${expected_sha}, got ${actual_sha})." >&2
    exit 1
  fi
  echo "[Nakroth] SHA-256 verified (${key})."
}

if [ "$OS" = "Darwin" ]; then
  OUT="${TMP_DIR}/Nakroth.pkg"
  echo "[Nakroth] Downloading macOS installer (.pkg)..."
  verify_and_download macos_pkg "$OUT"
  echo "[Nakroth] Installing to /Applications (sudo required)..."
  sudo installer -pkg "$OUT" -target /
  sudo xattr -cr /Applications/Nakroth.app 2>/dev/null || true
  echo "[Nakroth] Installed! Run 'nakroth' or open Nakroth.app."
elif [ "$OS" = "Linux" ]; then
  if command -v apt-get >/dev/null 2>&1; then
    OUT="${TMP_DIR}/nakroth.deb"
    echo "[Nakroth] Downloading Debian/Ubuntu package (.deb)..."
    verify_and_download linux_deb "$OUT"
    sudo apt-get install -y "$OUT"
  elif command -v dnf >/dev/null 2>&1; then
    OUT="${TMP_DIR}/nakroth.rpm"
    echo "[Nakroth] Downloading Fedora/RHEL package (.rpm)..."
    verify_and_download linux_rpm "$OUT"
    sudo dnf install -y "$OUT"
  else
    DEST="${HOME}/.local/bin/nakroth"
    TMP_APP="${TMP_DIR}/Nakroth.AppImage"
    mkdir -p "${HOME}/.local/bin"
    echo "[Nakroth] Downloading Universal AppImage to ${DEST}..."
    verify_and_download linux_appimage "$TMP_APP"
    mv "$TMP_APP" "$DEST"
    chmod +x "$DEST"
    echo "[Nakroth] Installed AppImage at ${DEST}. Ensure ~/.local/bin is in your PATH."
  fi
  echo "[Nakroth] Installation complete. Launch with: nakroth"
else
  echo "[Nakroth] Unsupported OS: ${OS}. Download manually from https://github.com/ShinRyu04/Nakroth/releases/latest" >&2
  exit 1
fi
