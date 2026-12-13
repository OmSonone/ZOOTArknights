#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DESKTOP_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
REPO_ROOT="$(cd "${DESKTOP_DIR}/../.." && pwd)"
MANIFEST="${DESKTOP_DIR}/Cargo.toml"

if [[ -z "${VERSION}" ]]; then
  VERSION="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "${MANIFEST}" | head -n 1)"
  VERSION="${VERSION:-0.1.4}"
fi
VERSION="${VERSION#v}"

echo "Building ZOOT v${VERSION} for macOS..."

TARGETS=()
if rustup target list --installed | grep -q "^aarch64-apple-darwin$"; then
  TARGETS+=("aarch64-apple-darwin")
fi
if rustup target list --installed | grep -q "^x86_64-apple-darwin$"; then
  TARGETS+=("x86_64-apple-darwin")
fi

if [[ "${#TARGETS[@]}" -eq 0 ]]; then
  HOST_TARGET="$(rustc -vV | sed -n 's/^host: //p')"
  TARGETS=("${HOST_TARGET}")
fi

BIN_PATHS=()
for tgt in "${TARGETS[@]}"; do
  echo "  -> compiling ${tgt}"
  cargo build --manifest-path "${MANIFEST}" --release --target "${tgt}" -p zoot-gui
  BIN_PATHS+=("${DESKTOP_DIR}/target/${tgt}/release/zoot-gui")
done

STAGE_DIR="${DESKTOP_DIR}/target/macos-stage"
OUT_DIR="${REPO_ROOT}/dist-release"
APP_DIR="${STAGE_DIR}/ZOOT.app"
rm -rf "${STAGE_DIR}"
mkdir -p "${APP_DIR}/Contents/MacOS" "${APP_DIR}/Contents/Resources/data" "${OUT_DIR}"

if [[ "${#BIN_PATHS[@]}" -gt 1 ]]; then
  lipo -create "${BIN_PATHS[@]}" -output "${APP_DIR}/Contents/MacOS/ZOOT"
  ARCH_LABEL="universal"
else
  cp "${BIN_PATHS[0]}" "${APP_DIR}/Contents/MacOS/ZOOT"
  ARCH_LABEL="${TARGETS[0]%%-*}"
fi
chmod +x "${APP_DIR}/Contents/MacOS/ZOOT"

# Copy shared data and license notice
cp "${REPO_ROOT}/data/"*.json "${APP_DIR}/Contents/Resources/data/"
cp "${REPO_ROOT}/NOTICE.md" "${APP_DIR}/Contents/Resources/NOTICE.md"

# Render .icns bundle icon from PNG via sips + iconutil
ICON_PNG="${DESKTOP_DIR}/crates/zoot-gui/assets/icon.png"
ICONSET="${STAGE_DIR}/zoot.iconset"
mkdir -p "${ICONSET}"
for size in 16 32 128 256 512; do
  sips -z "${size}" "${size}" "${ICON_PNG}" --out "${ICONSET}/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  if [[ "${double}" -le 1024 ]]; then
    sips -z "${double}" "${double}" "${ICON_PNG}" --out "${ICONSET}/icon_${size}x${size}@2x.png" >/dev/null
  fi
done
iconutil -c icns "${ICONSET}" -o "${APP_DIR}/Contents/Resources/zoot.icns"

sed "s/@VERSION@/${VERSION}/g" "${DESKTOP_DIR}/packaging/macos/Info.plist" > "${APP_DIR}/Contents/Info.plist"

# Ad-hoc codesign so Apple Silicon runs cleanly without a Developer ID cert
codesign --force --deep --sign - "${APP_DIR}"

TAR_PATH="${OUT_DIR}/ZOOT-${VERSION}-macOS-${ARCH_LABEL}.tar.gz"
tar -C "${STAGE_DIR}" -czf "${TAR_PATH}" "ZOOT.app"

DMG_ROOT="${STAGE_DIR}/dmg-root"
mkdir -p "${DMG_ROOT}"
cp -R "${APP_DIR}" "${DMG_ROOT}/ZOOT.app"
ln -s /Applications "${DMG_ROOT}/Applications"

DMG_PATH="${OUT_DIR}/ZOOT-${VERSION}-macOS-${ARCH_LABEL}.dmg"
rm -f "${DMG_PATH}"
hdiutil create -volname "ZOOT" -srcfolder "${DMG_ROOT}" -ov -format UDZO "${DMG_PATH}"

echo "macOS release artifacts created:"
ls -lh "${TAR_PATH}" "${DMG_PATH}"
