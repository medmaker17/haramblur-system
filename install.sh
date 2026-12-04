#!/usr/bin/env bash
set -euo pipefail

REPO="medmaker17/haramblur-system"
INSTALL_DIR="${HOME}/.local/share/haramblur-system"
BIN_DIR="${HOME}/.local/bin"
DESKTOP_DIR="${HOME}/.local/share/applications"

echo "Installing HaramBlur System into ${INSTALL_DIR}..."
mkdir -p "${INSTALL_DIR}" "${BIN_DIR}" "${DESKTOP_DIR}"

LATEST_URL=$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
  | grep -oE 'https://[^"]+haramblur-system-[^"]+linux-x86_64\.tar\.gz' \
  | head -n 1 || true)

if [[ -z "${LATEST_URL}" ]]; then
  echo "Prebuilt release archive not found; building from source..."
  TMP_DIR="$(mktemp -d)"
  trap 'rm -rf "${TMP_DIR}"' EXIT
  git clone --depth 1 "https://github.com/${REPO}.git" "${TMP_DIR}/src"
  cd "${TMP_DIR}/src"
  cargo build --release -p native-service
  npm install
  npm --workspace=desktop-ui run build
  rm -rf "${INSTALL_DIR:?}"/*
  cp -r target/release/haramblur-daemon bin desktop-ui detection model-manager package.json "${INSTALL_DIR}/"
  mkdir -p "${INSTALL_DIR}/target/release"
  mv "${INSTALL_DIR}/haramblur-daemon" "${INSTALL_DIR}/target/release/haramblur-daemon"
else
  TMP_TGZ="$(mktemp --suffix=.tar.gz)"
  trap 'rm -f "${TMP_TGZ}"' EXIT
  echo "Downloading ${LATEST_URL}..."
  curl -fL "${LATEST_URL}" -o "${TMP_TGZ}"
  rm -rf "${INSTALL_DIR:?}"/*
  tar -xzf "${TMP_TGZ}" -C "${INSTALL_DIR}"
fi

ln -sf "${INSTALL_DIR}/bin/haramblur-system" "${BIN_DIR}/haramblur-system"
cp "${INSTALL_DIR}/packaging/haramblur-system.desktop" "${DESKTOP_DIR}/haramblur-system.desktop" 2>/dev/null || true

echo ""
echo "Installation complete!"
echo "Run: ${BIN_DIR}/haramblur-system"
