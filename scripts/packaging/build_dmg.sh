#!/bin/bash
set -euo pipefail

APP_NAME="${1:?missing APP_NAME}"
VERSION="${2:?missing VERSION}"
BUNDLE_DIR="${3:?missing BUNDLE_DIR}"
PKG_PATH="${4:?missing PKG_PATH}"
DIST_DIR="${5:?missing DIST_DIR}"
ARTIFACT_SUFFIX="${6:-}"
SIGN_IDENTITY="${SIGN_IDENTITY:-}"

STAGING_DIR="build/dmg_staging"
OUT_DMG="$DIST_DIR/${APP_NAME}-${VERSION}${ARTIFACT_SUFFIX}.dmg"

if [ ! -d "$BUNDLE_DIR" ]; then
    echo "❌ App bundle not found at $BUNDLE_DIR (run 'make bundle' first)" >&2
    exit 1
fi

rm -rf "$STAGING_DIR" "$OUT_DMG"
mkdir -p "$STAGING_DIR" "$DIST_DIR"

# Copy app bundle and 1-click .pkg installer
cp -R "$BUNDLE_DIR" "$STAGING_DIR/${APP_NAME}.app"
if [ -f "$PKG_PATH" ]; then
    cp "$PKG_PATH" "$STAGING_DIR/Install ${APP_NAME}.pkg"
fi
ln -s "/Library/Input Methods" "$STAGING_DIR/Input Methods"

cat > "$STAGING_DIR/README.txt" <<EOF
${APP_NAME} ${VERSION} for macOS (macOS 13.0+)
===================================================

安装方式 / Installation:

1. 推荐（一键安装）：
   双击「Install ${APP_NAME}.pkg」按引导完成安装并自动注册输入法。
   Recommended: Double-click "Install ${APP_NAME}.pkg" to install and register automatically.

2. 手动安装：
   将「${APP_NAME}.app」拖入「Input Methods」快捷方式文件夹（/Library/Input Methods），
   然后在「系统设置 → 键盘 → 输入法」中添加 ${APP_NAME}。
   Manual: Drag "${APP_NAME}.app" into "Input Methods" (/Library/Input Methods),
   then add ${APP_NAME} in System Settings → Keyboard → Input Sources.

卸载方式 / Uninstall:
   sudo rm -rf "/Library/Input Methods/${APP_NAME}.app"
   (或用户目录安装: rm -rf "~/Library/Input Methods/${APP_NAME}.app")
EOF

hdiutil create \
    -volname "${APP_NAME} ${VERSION}" \
    -srcfolder "$STAGING_DIR" \
    -ov \
    -format UDZO \
    -imagekey zlib-level=9 \
    "$OUT_DMG"

# Optionally sign the DMG when a real Developer ID Application identity is provided
if [ -n "$SIGN_IDENTITY" ] && [ "$SIGN_IDENTITY" != "-" ]; then
    codesign --force --sign "$SIGN_IDENTITY" "$OUT_DMG"
fi

hdiutil verify "$OUT_DMG" >/dev/null
rm -rf "$STAGING_DIR"

echo "✅ Built and verified disk image: $OUT_DMG ($(du -h "$OUT_DMG" | awk '{print $1}'))"
