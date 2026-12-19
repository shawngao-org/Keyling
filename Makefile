APP_NAME := Keyling
VERSION ?= $(shell /usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" macos/Resources/Info.plist 2>/dev/null || echo 0.1.0)
BUNDLE_DIR := build/$(APP_NAME).app
DIST_DIR := dist
PKG_PATH := $(DIST_DIR)/$(APP_NAME)-$(VERSION).pkg
DMG_PATH := $(DIST_DIR)/$(APP_NAME)-$(VERSION).dmg
INSTALL_DIR := $(HOME)/Library/Input Methods/$(APP_NAME).app

# Optional signing identities for release distribution:
#   make dist SIGN_IDENTITY="Developer ID Application: ..." INSTALLER_IDENTITY="Developer ID Installer: ..."
SIGN_IDENTITY ?= -
INSTALLER_IDENTITY ?=

.PHONY: all rust-test rust-release swift-build icons bundle pkg dmg dist install uninstall clean

all: bundle

rust-test:
	cargo test --workspace

rust-release:
	MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --release -p llime-ffi

swift-build: rust-release
	@# Always force SwiftPM to relink against updated Rust staticlib libllime_ffi.a!
	rm -f macos/.build/release/$(APP_NAME) macos/.build/arm64-apple-macosx/release/$(APP_NAME)
	cd macos && swift build -c release

icons:
	swift scripts/generate_icons.swift

bundle: swift-build icons
	rm -rf "$(BUNDLE_DIR)"
	mkdir -p "$(BUNDLE_DIR)/Contents/MacOS"
	mkdir -p "$(BUNDLE_DIR)/Contents/Resources"
	cp macos/.build/release/$(APP_NAME) "$(BUNDLE_DIR)/Contents/MacOS/$(APP_NAME)"
	cp macos/Resources/Info.plist "$(BUNDLE_DIR)/Contents/Info.plist"
	cp macos/Resources/MenuIcon.pdf "$(BUNDLE_DIR)/Contents/Resources/MenuIcon.pdf"
	@if [ -f macos/Resources/AppIcon.icns ]; then cp macos/Resources/AppIcon.icns "$(BUNDLE_DIR)/Contents/Resources/AppIcon.icns"; fi
	cp -R macos/Resources/en.lproj "$(BUNDLE_DIR)/Contents/Resources/en.lproj"
	cp -R macos/Resources/zh-Hans.lproj "$(BUNDLE_DIR)/Contents/Resources/zh-Hans.lproj"
	cp -R themes "$(BUNDLE_DIR)/Contents/Resources/themes"
	cp -R plugins "$(BUNDLE_DIR)/Contents/Resources/plugins"
	mkdir -p "$(BUNDLE_DIR)/Contents/Resources/data/synced"
	cp data/mock_lexicon.tsv data/mock_bigrams.tsv data/base_chars.tsv "$(BUNDLE_DIR)/Contents/Resources/data/"
	@if [ -f data/synced/google_pinyin_65k.txt.gz ]; then cp data/synced/google_pinyin_65k.txt.gz "$(BUNDLE_DIR)/Contents/Resources/data/synced/"; fi
	@if [ -f data/synced/cedict_ts.u8.gz ]; then cp data/synced/cedict_ts.u8.gz "$(BUNDLE_DIR)/Contents/Resources/data/synced/"; fi
	mkdir -p "$(BUNDLE_DIR)/Contents/Helpers/$(APP_NAME)Preferences.app/Contents/MacOS"
	mkdir -p "$(BUNDLE_DIR)/Contents/Helpers/$(APP_NAME)Preferences.app/Contents/Resources"
	cp macos/.build/release/$(APP_NAME) "$(BUNDLE_DIR)/Contents/Helpers/$(APP_NAME)Preferences.app/Contents/MacOS/$(APP_NAME)Preferences"
	cp macos/Resources/PreferencesInfo.plist "$(BUNDLE_DIR)/Contents/Helpers/$(APP_NAME)Preferences.app/Contents/Info.plist"
	@if [ -f macos/Resources/AppIcon.icns ]; then cp macos/Resources/AppIcon.icns "$(BUNDLE_DIR)/Contents/Helpers/$(APP_NAME)Preferences.app/Contents/Resources/AppIcon.icns"; fi
	codesign --force --deep --sign "$(SIGN_IDENTITY)" "$(BUNDLE_DIR)"
	codesign --verify --deep --strict "$(BUNDLE_DIR)"
	@echo "✅ Built and signed $(BUNDLE_DIR)"

pkg: bundle
	chmod +x scripts/packaging/build_pkg.sh
	INSTALLER_IDENTITY="$(INSTALLER_IDENTITY)" scripts/packaging/build_pkg.sh "$(APP_NAME)" "$(VERSION)" "$(BUNDLE_DIR)" "$(DIST_DIR)"

dmg: pkg
	chmod +x scripts/packaging/build_dmg.sh
	SIGN_IDENTITY="$(SIGN_IDENTITY)" scripts/packaging/build_dmg.sh "$(APP_NAME)" "$(VERSION)" "$(BUNDLE_DIR)" "$(PKG_PATH)" "$(DIST_DIR)"

dist: pkg dmg
	cd "$(DIST_DIR)" && shasum -a 256 "$(APP_NAME)-$(VERSION).pkg" "$(APP_NAME)-$(VERSION).dmg" > SHA256SUMS.txt
	@echo "📦 Release artifacts ready in $(DIST_DIR)/:"
	@ls -lh "$(DIST_DIR)"

install: bundle
	-killall $(APP_NAME)Preferences LearnLanguageIMEPreferences 2>/dev/null || true
	-killall $(APP_NAME) LearnLanguageIME 2>/dev/null || true
	mkdir -p "$(HOME)/Library/Input Methods"
	rm -rf "$(HOME)/Library/Input Methods/LearnLanguageIME.app"
	rm -rf "$(INSTALL_DIR)"
	cp -R "$(BUNDLE_DIR)" "$(INSTALL_DIR)"
	/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -u "$(HOME)/Library/Input Methods/LearnLanguageIME.app" 2>/dev/null || true
	/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$(INSTALL_DIR)" || true
	@# Clear stale per-extension KeyboardSettings IntlDataCache so System Settings immediately sees updated name/icon/languages without logout
	rm -f "$$(getconf DARWIN_USER_CACHE_DIR)/com.apple.Keyboard-Settings.extension/com.apple.IntlDataCache"* "$$(getconf DARWIN_USER_CACHE_DIR)/com.apple.Keyboard-Settings.extension/com.apple.scriptmanager2.le.cache" 2>/dev/null || true
	rm -f "$$(getconf DARWIN_USER_CACHE_DIR)/com.apple.IntlDataCache"* 2>/dev/null || true
	swift -e 'import Carbon; import Foundation; let url = URL(fileURLWithPath: NSString(string: "~/Library/Input Methods/$(APP_NAME).app").expandingTildeInPath) as CFURL; print("TISRegisterInputSource:", TISRegisterInputSource(url)); for sid in ["com.keyling.inputmethod.Keyling", "com.keyling.inputmethod.Keyling.zh", "com.keyling.inputmethod.Keyling.en"] { let f = [kTISPropertyInputSourceID as String: sid] as CFDictionary; if let list = TISCreateInputSourceList(f, true)?.takeRetainedValue() as? [TISInputSource], let src = list.first { print("TISEnableInputSource(\(sid)):", TISEnableInputSource(src)) } }'
	-killall KeyboardSettings TextInputMenuAgent TextInputSwitcher CursorUIViewService 2>/dev/null || true
	@echo "✅ Installed and hot-registered $(INSTALL_DIR) (no logout required!)"

uninstall:
	-killall $(APP_NAME)Preferences LearnLanguageIMEPreferences 2>/dev/null || true
	-killall $(APP_NAME) LearnLanguageIME 2>/dev/null || true
	rm -rf "$(INSTALL_DIR)"
	@if [ -d "/Library/Input Methods/$(APP_NAME).app" ]; then echo "⚠️  System-wide install detected at /Library/Input Methods/$(APP_NAME).app — run: sudo rm -rf \"/Library/Input Methods/$(APP_NAME).app\""; fi
	@echo "🗑️ Uninstalled $(INSTALL_DIR)"

clean:
	cargo clean
	rm -rf macos/.build build "$(DIST_DIR)"
