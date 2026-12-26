APP_NAME := Keyling
VERSION ?= $(shell /usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" macos/Resources/Info.plist 2>/dev/null || echo 0.1.0)
ARCH ?= $(shell uname -m)
ifeq ($(ARCH),x86_64)
RUST_TARGET := x86_64-apple-darwin
SWIFT_ARCH := x86_64
else
RUST_TARGET := aarch64-apple-darwin
SWIFT_ARCH := arm64
endif
ARTIFACT_SUFFIX ?=
BUNDLE_DIR := build/$(APP_NAME).app
DIST_DIR := dist
PKG_PATH := $(DIST_DIR)/$(APP_NAME)-$(VERSION)$(ARTIFACT_SUFFIX).pkg
INSTALL_DIR := $(HOME)/Library/Input Methods/$(APP_NAME).app
LAUNCH_AGENT_LABEL := com.keyling.inputmethod.agent
LAUNCH_AGENT_PLIST := $(HOME)/Library/LaunchAgents/$(LAUNCH_AGENT_LABEL).plist

# Optional signing identities for release distribution:
#   make dist SIGN_IDENTITY="Developer ID Application: ..." INSTALLER_IDENTITY="Developer ID Installer: ..."
SIGN_IDENTITY ?= -
INSTALLER_IDENTITY ?=

.PHONY: all rust-test rust-release swift-build icons bundle pkg dist install uninstall clean

all: bundle

rust-test:
	cargo test --workspace

rust-release:
	MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --release --target $(RUST_TARGET) -p llime-ffi
	mkdir -p target/release
	cp "target/$(RUST_TARGET)/release/libllime_ffi.a" "target/release/libllime_ffi.a"

swift-build: rust-release
	@# Always force SwiftPM to relink against updated Rust staticlib libllime_ffi.a!
	rm -f macos/.build/release/$(APP_NAME) macos/.build/$(SWIFT_ARCH)-apple-macosx/release/$(APP_NAME)
	cd macos && swift build -c release --arch $(SWIFT_ARCH)

icons:
	swift scripts/generate_icons.swift

bundle: swift-build icons
	@SWIFT_BIN="$$(cd macos && swift build -c release --arch $(SWIFT_ARCH) --show-bin-path)/$(APP_NAME)"; \
	rm -rf "$(BUNDLE_DIR)"; \
	mkdir -p "$(BUNDLE_DIR)/Contents/MacOS"; \
	mkdir -p "$(BUNDLE_DIR)/Contents/Resources"; \
	cp "$$SWIFT_BIN" "$(BUNDLE_DIR)/Contents/MacOS/$(APP_NAME)"; \
	cp macos/Resources/Info.plist "$(BUNDLE_DIR)/Contents/Info.plist"; \
	cp macos/Resources/MenuIcon.pdf "$(BUNDLE_DIR)/Contents/Resources/MenuIcon.pdf"; \
	cp macos/Resources/MenuIconZh.pdf "$(BUNDLE_DIR)/Contents/Resources/MenuIconZh.pdf"; \
	cp macos/Resources/MenuIconEn.pdf "$(BUNDLE_DIR)/Contents/Resources/MenuIconEn.pdf"; \
	if [ -f macos/Resources/AppIcon.icns ]; then cp macos/Resources/AppIcon.icns "$(BUNDLE_DIR)/Contents/Resources/AppIcon.icns"; fi; \
	cp -R macos/Resources/en.lproj "$(BUNDLE_DIR)/Contents/Resources/en.lproj"; \
	cp -R macos/Resources/zh-Hans.lproj "$(BUNDLE_DIR)/Contents/Resources/zh-Hans.lproj"; \
	cp -R themes "$(BUNDLE_DIR)/Contents/Resources/themes"; \
	cp -R plugins "$(BUNDLE_DIR)/Contents/Resources/plugins"; \
	mkdir -p "$(BUNDLE_DIR)/Contents/Resources/data/synced"; \
	cp data/mock_lexicon.tsv data/mock_bigrams.tsv data/base_chars.tsv data/modern_lexicon.tsv data/polyphone_readings.tsv "$(BUNDLE_DIR)/Contents/Resources/data/"; \
	if [ -f data/synced/google_pinyin_65k.txt.gz ]; then cp data/synced/google_pinyin_65k.txt.gz "$(BUNDLE_DIR)/Contents/Resources/data/synced/"; fi; \
	if [ -f data/synced/cedict_ts.u8.gz ]; then cp data/synced/cedict_ts.u8.gz "$(BUNDLE_DIR)/Contents/Resources/data/synced/"; fi; \
	if [ -d data/bergamot ]; then cp -R data/bergamot "$(BUNDLE_DIR)/Contents/Resources/bergamot"; fi; \
	mkdir -p "$(BUNDLE_DIR)/Contents/Helpers/$(APP_NAME)Preferences.app/Contents/MacOS"; \
	mkdir -p "$(BUNDLE_DIR)/Contents/Helpers/$(APP_NAME)Preferences.app/Contents/Resources"; \
	cp "$$SWIFT_BIN" "$(BUNDLE_DIR)/Contents/Helpers/$(APP_NAME)Preferences.app/Contents/MacOS/$(APP_NAME)Preferences"; \
	cp macos/Resources/PreferencesInfo.plist "$(BUNDLE_DIR)/Contents/Helpers/$(APP_NAME)Preferences.app/Contents/Info.plist"; \
	if [ -f macos/Resources/AppIcon.icns ]; then cp macos/Resources/AppIcon.icns "$(BUNDLE_DIR)/Contents/Helpers/$(APP_NAME)Preferences.app/Contents/Resources/AppIcon.icns"; fi
	codesign --force --deep --sign "$(SIGN_IDENTITY)" "$(BUNDLE_DIR)"
	codesign --verify --deep --strict "$(BUNDLE_DIR)"
	@echo "✅ Built and signed $(BUNDLE_DIR) (arch: $$(lipo -archs "$(BUNDLE_DIR)/Contents/MacOS/$(APP_NAME)"))"

pkg: bundle
	chmod +x scripts/packaging/build_pkg.sh
	INSTALLER_IDENTITY="$(INSTALLER_IDENTITY)" scripts/packaging/build_pkg.sh "$(APP_NAME)" "$(VERSION)" "$(BUNDLE_DIR)" "$(DIST_DIR)" "$(ARTIFACT_SUFFIX)"

dist: pkg
	cd "$(DIST_DIR)" && shasum -a 256 "$(APP_NAME)-$(VERSION)$(ARTIFACT_SUFFIX).pkg" > "SHA256SUMS$(ARTIFACT_SUFFIX).txt"
	@echo "📦 Release artifacts ready in $(DIST_DIR)/:"
	@ls -lh "$(DIST_DIR)"

install: bundle
	-launchctl bootout gui/$$(id -u)/$(LAUNCH_AGENT_LABEL) 2>/dev/null || true
	-killall $(APP_NAME)Preferences LearnLanguageIMEPreferences 2>/dev/null || true
	-killall $(APP_NAME) LearnLanguageIME 2>/dev/null || true
	mkdir -p "$(HOME)/Library/Input Methods"
	rm -rf "$(HOME)/Library/Input Methods/LearnLanguageIME.app"
	rm -rf "$(INSTALL_DIR)"
	cp -R "$(BUNDLE_DIR)" "$(INSTALL_DIR)"
	/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -u "$(HOME)/Library/Input Methods/LearnLanguageIME.app" 2>/dev/null || true
	/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$(INSTALL_DIR)" || true
	@# Clear stale per-app & system IntlDataCache (fixes WeChat/QQ/sandboxed apps staying on old cache & crashing in TUINSCursorUIController without logout)
	find "$$(getconf DARWIN_USER_CACHE_DIR)" -maxdepth 2 \( -name "com.apple.IntlDataCache*" -o -name "com.apple.scriptmanager2.le.cache" \) -delete 2>/dev/null || true
	@# IMPORTANT: Never kill `imklaunchagent` here! Sandboxed apps (WeChat, Notes, Pages) obtain Keyling's
	@# XPC endpoint from `imklaunchagent` (`com.apple.inputmethodkit.getxpcendpoint`); killing `imklaunchagent`
	@# after Keyling launches wipes `setxpcendpoint` and severs running sandboxed apps' IMK broker pipes!
	-killall KeyboardSettings TextInputMenuAgent TextInputSwitcher CursorUIViewService 2>/dev/null || true
	@# Install user LaunchAgent so Keyling daemon starts automatically at login & stays alive for global clipboard hotkey even in ABC mode
	mkdir -p "$(HOME)/Library/LaunchAgents"
	printf '%s\n' \
		'<?xml version="1.0" encoding="UTF-8"?>' \
		'<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">' \
		'<plist version="1.0">' \
		'<dict>' \
		'    <key>Label</key>' \
		'    <string>$(LAUNCH_AGENT_LABEL)</string>' \
		'    <key>ProgramArguments</key>' \
		'    <array>' \
		'        <string>/usr/bin/open</string>' \
		'        <string>-g</string>' \
		'        <string>-a</string>' \
		'        <string>$(INSTALL_DIR)</string>' \
		'    </array>' \
		'    <key>RunAtLoad</key>' \
		'    <true/>' \
		'    <key>KeepAlive</key>' \
		'    <false/>' \
		'    <key>LimitLoadToSessionType</key>' \
		'    <string>Aqua</string>' \
		'    <key>ProcessType</key>' \
		'    <string>Interactive</string>' \
		'</dict>' \
		'</plist>' > "$(LAUNCH_AGENT_PLIST)"
	plutil -lint "$(LAUNCH_AGENT_PLIST)" >/dev/null
	launchctl bootout gui/$$(id -u)/$(LAUNCH_AGENT_LABEL) 2>/dev/null || true
	launchctl bootstrap gui/$$(id -u) "$(LAUNCH_AGENT_PLIST)" 2>/dev/null || open -g -a "$(INSTALL_DIR)" || true
	sleep 0.2
	swift -e 'import Carbon; import Foundation; let cfgPath = NSString(string: "~/Library/Application Support/Keyling/config.json").expandingTildeInPath; var enMode = true; if let d = try? Data(contentsOf: URL(fileURLWithPath: cfgPath)), let j = try? JSONSerialization.jsonObject(with: d) as? [String: Any], let v = j["enable_english_mode"] as? Bool { enMode = v }; let url = URL(fileURLWithPath: NSString(string: "~/Library/Input Methods/$(APP_NAME).app").expandingTildeInPath) as CFURL; print("TISRegisterInputSource:", TISRegisterInputSource(url)); for sid in ["com.keyling.inputmethod.Keyling", "com.keyling.inputmethod.Keyling.zh"] { let f = [kTISPropertyInputSourceID as String: sid] as CFDictionary; if let list = TISCreateInputSourceList(f, true)?.takeRetainedValue() as? [TISInputSource], let src = list.first { print("TISEnableInputSource(\(sid)):", TISEnableInputSource(src)) } }; let fEn = [kTISPropertyInputSourceID as String: "com.keyling.inputmethod.Keyling.en"] as CFDictionary; if let listEn = TISCreateInputSourceList(fEn, true)?.takeRetainedValue() as? [TISInputSource], let srcEn = listEn.first { print(enMode ? "TISEnableInputSource(en): \(TISEnableInputSource(srcEn))" : "TISDisableInputSource(en): \(TISDisableInputSource(srcEn))") }; if let cur = TISCopyCurrentKeyboardInputSource()?.takeRetainedValue(), let p = TISGetInputSourceProperty(cur, kTISPropertyInputSourceID) { let curId = Unmanaged<CFString>.fromOpaque(p).takeUnretainedValue() as String; if curId.hasPrefix("com.keyling.inputmethod.Keyling"), let ascii = TISCopyCurrentASCIICapableKeyboardInputSource()?.takeRetainedValue() { TISSelectInputSource(ascii); usleep(100_000); let f = [kTISPropertyInputSourceID as String: "com.keyling.inputmethod.Keyling.zh"] as CFDictionary; if let list = TISCreateInputSourceList(f, false)?.takeRetainedValue() as? [TISInputSource], let target = list.first { TISSelectInputSource(target) } } }'
	pgrep -x $(APP_NAME) >/dev/null || open -g -a "$(INSTALL_DIR)" || true
	@echo "✅ Installed and hot-registered $(INSTALL_DIR) (no logout required!)"

uninstall:
	launchctl bootout gui/$$(id -u)/$(LAUNCH_AGENT_LABEL) 2>/dev/null || true; rm -f "$(LAUNCH_AGENT_PLIST)"
	-killall $(APP_NAME)Preferences LearnLanguageIMEPreferences 2>/dev/null || true
	-killall $(APP_NAME) LearnLanguageIME 2>/dev/null || true
	rm -rf "$(INSTALL_DIR)"
	@if [ -d "/Library/Input Methods/$(APP_NAME).app" ]; then echo "⚠️  System-wide install detected at /Library/Input Methods/$(APP_NAME).app — run: sudo rm -f /Library/LaunchAgents/$(LAUNCH_AGENT_LABEL).plist && sudo rm -rf \"/Library/Input Methods/$(APP_NAME).app\""; fi
	@echo "🗑️ Uninstalled $(INSTALL_DIR)"

clean:
	cargo clean
	rm -rf macos/.build build "$(DIST_DIR)"
