#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="${ROOT_DIR}/dist"
RAW_BUILD_VERSION="${EVO_ONE_BUILD_VERSION:-$(git -C "${ROOT_DIR}" rev-parse --short HEAD 2>/dev/null || date +%s)}"
BUILD_VERSION="$(printf '%s' "${RAW_BUILD_VERSION}" | tr -c 'A-Za-z0-9._-' '-')"

"${ROOT_DIR}/scripts/build-wasm.sh"

rm -rf "${DIST_DIR}"
mkdir -p "${DIST_DIR}/pkg" "${DIST_DIR}/styles" "${DIST_DIR}/js"

sed \
  -e "s#styles/app\.css?v=dev#styles/app.css?v=${BUILD_VERSION}#g" \
  -e "s#js/app\.js?v=dev#js/app.js?v=${BUILD_VERSION}#g" \
  "${ROOT_DIR}/index.html" > "${DIST_DIR}/index.html"

sed \
  -e "s#\.\./pkg/evo_1\.js#../pkg/evo_1.js?v=${BUILD_VERSION}#g" \
  -e "s#\./audio\.js#./audio.js?v=${BUILD_VERSION}#g" \
  "${ROOT_DIR}/js/app.js" > "${DIST_DIR}/js/app.js"
cp "${ROOT_DIR}/js/audio.js" "${DIST_DIR}/js/audio.js"

cp "${ROOT_DIR}/styles/app.css" "${DIST_DIR}/styles/app.css"
node "${ROOT_DIR}/scripts/write-sentry-config.mjs" evo-1 "${DIST_DIR}/sentry-config.js" "${BUILD_VERSION}"
cp "${ROOT_DIR}/LICENSE" "${DIST_DIR}/LICENSE"
cp "${ROOT_DIR}/sentry.js" "${DIST_DIR}/sentry.js"
cp -R "${ROOT_DIR}/pkg/." "${DIST_DIR}/pkg/"
cp "${ROOT_DIR}/public/404.html" "${DIST_DIR}/404.html"
cp "${ROOT_DIR}/public/_headers" "${DIST_DIR}/_headers"
cp "${ROOT_DIR}/public/favicon.svg" "${DIST_DIR}/favicon.svg"
if [ -f "${ROOT_DIR}/public/og-preview.png" ]; then
  cp "${ROOT_DIR}/public/og-preview.png" "${DIST_DIR}/og-preview.png"
fi
cp "${ROOT_DIR}/public/robots.txt" "${DIST_DIR}/robots.txt"
cp "${ROOT_DIR}/public/sitemap.xml" "${DIST_DIR}/sitemap.xml"

echo "Built Cloudflare Pages bundle in ${DIST_DIR} with asset version ${BUILD_VERSION}"
