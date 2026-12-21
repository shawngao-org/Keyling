#!/bin/bash
set -euo pipefail

APP_NAME="${1:?missing APP_NAME}"
VERSION="${2:?missing VERSION}"
BUNDLE_DIR="${3:?missing BUNDLE_DIR}"
DIST_DIR="${4:?missing DIST_DIR}"
ARTIFACT_SUFFIX="${5:-}"
INSTALLER_IDENTITY="${INSTALLER_IDENTITY:-}"

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
WORK_DIR="build/pkg_work"
PAYLOAD_ROOT="$WORK_DIR/root"
COMP_PLIST="$WORK_DIR/component.plist"
COMP_PKG="$WORK_DIR/${APP_NAME}-component.pkg"
DIST_XML="$WORK_DIR/distribution.xml"
OUT_PKG="$DIST_DIR/${APP_NAME}-${VERSION}${ARTIFACT_SUFFIX}.pkg"

if [ ! -d "$BUNDLE_DIR" ]; then
    echo "❌ App bundle not found at $BUNDLE_DIR (run 'make bundle' first)" >&2
    exit 1
fi

rm -rf "$WORK_DIR"
mkdir -p "$PAYLOAD_ROOT" "$DIST_DIR"
cp -R "$BUNDLE_DIR" "$PAYLOAD_ROOT/${APP_NAME}.app"

chmod +x "$SCRIPT_DIR/pkg_scripts/preinstall" "$SCRIPT_DIR/pkg_scripts/postinstall"

# Analyze payload root and disable bundle relocation for every bundle (outer IME + nested Preferences helper)
# so macOS Installer ALWAYS installs cleanly to /Library/Input Methods/Keyling.app
pkgbuild --analyze --root "$PAYLOAD_ROOT" "$COMP_PLIST" >/dev/null
idx=0
while /usr/libexec/PlistBuddy -c "Print :${idx}" "$COMP_PLIST" >/dev/null 2>&1; do
    /usr/libexec/PlistBuddy -c "Set :${idx}:BundleIsRelocatable false" "$COMP_PLIST" 2>/dev/null || \
        /usr/libexec/PlistBuddy -c "Add :${idx}:BundleIsRelocatable bool false" "$COMP_PLIST"
    /usr/libexec/PlistBuddy -c "Set :${idx}:BundleIsVersionChecked false" "$COMP_PLIST" 2>/dev/null || true
    /usr/libexec/PlistBuddy -c "Set :${idx}:BundleHasStrictIdentifier false" "$COMP_PLIST" 2>/dev/null || true
    idx=$((idx + 1))
done

# Build component package
pkgbuild \
    --root "$PAYLOAD_ROOT" \
    --component-plist "$COMP_PLIST" \
    --identifier "com.keyling.inputmethod.Keyling.pkg" \
    --version "$VERSION" \
    --install-location "/Library/Input Methods" \
    --scripts "$SCRIPT_DIR/pkg_scripts" \
    "$COMP_PKG"

# Build product distribution XML
cat > "$DIST_XML" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
    <title>${APP_NAME} ${VERSION}</title>
    <organization>com.keyling</organization>
    <domains enable_localSystem="true" enable_currentUserHome="false" enable_anywhere="false"/>
    <options customize="never" require-scripts="true" rootVolumeOnly="true"/>
    <os-version min="13.0"/>
    <choices-outline>
        <line choice="default">
            <line choice="com.keyling.inputmethod.Keyling"/>
        </line>
    </choices-outline>
    <choice id="default"/>
    <choice id="com.keyling.inputmethod.Keyling" visible="false">
        <pkg-ref id="com.keyling.inputmethod.Keyling.pkg"/>
    </choice>
    <pkg-ref id="com.keyling.inputmethod.Keyling.pkg" version="${VERSION}" onConclusion="none">${APP_NAME}-component.pkg</pkg-ref>
</installer-gui-script>
EOF

PRODUCTBUILD_ARGS=(
    --distribution "$DIST_XML"
    --package-path "$WORK_DIR"
)

if [ -n "$INSTALLER_IDENTITY" ]; then
    PRODUCTBUILD_ARGS+=(--sign "$INSTALLER_IDENTITY")
fi

productbuild "${PRODUCTBUILD_ARGS[@]}" "$OUT_PKG"

echo "✅ Built installer package: $OUT_PKG ($(du -h "$OUT_PKG" | awk '{print $1}'))"
