# Keyling

[简体中文](README.md) | English

Keyling is an input method built for language learning, currently targeting **macOS 13+** via native `InputMethodKit`. The input engine, dictionaries, theme validator, and plugin runtime are written in Rust and statically linked into the Swift host over a C ABI, keeping the core portable to other platforms.

While typing in Chinese or English, the candidate window shows live translations, phonetics/Pinyin, and glosses in your chosen target language. Press `Tab` to switch candidates to the target language and commit directly; press `Shift+Tab` to bookmark or remove words from your vocabulary list.

---

## Contents

- [Installation](#installation)
- [Usage](#usage)
- [Themes](#themes)
- [Translation Plugins](#translation-plugins)
- [Development](#development)
- [Troubleshooting](#troubleshooting)
- [License](#license)

---

## Installation

### Prebuilt Installer

Download `Keyling-<version>-arm64.pkg` (Apple Silicon) or `Keyling-<version>-x86_64.pkg` (Intel) from Releases and run the installer. It installs to `/Library/Input Methods/Keyling.app` and runs a `postinstall` script that registers and enables the input sources for the active GUI user without logging out.

### From Source

Requires macOS 13+, Rust (stable), and Xcode Command Line Tools (Swift 5.10+):

```bash
git clone https://github.com/shawngao-org/Keyling.git
cd Keyling
make install
```

`make install` compiles the Rust static library and Swift executable, ad-hoc signs `Keyling.app`, installs it to `~/Library/Input Methods/Keyling.app`, and registers the input sources.

### Enabling in macOS

If **Keyling** does not appear in the menu bar immediately after installation:

1. Open **System Settings → Keyboard → Text Input → Input Sources → Edit → `+`**.
2. Select **Keyling (Simplified Chinese)** under **Chinese, Simplified**, and/or **Keyling (English)** under **English**.
3. Switch to **Keyling** and open **Preferences & Themes...** from the input menu bar to configure languages, themes, shortcuts, plugins, and dictionaries.

> If System Settings was already open during installation, quit (`⌘Q`) and reopen it so macOS refreshes the input source catalog.

### Uninstall

```bash
# User-level install (make install)
make uninstall

# System-level install (.pkg)
killall Keyling KeylingPreferences 2>/dev/null || true
sudo rm -rf "/Library/Input Methods/Keyling.app"
```

User data lives in `~/Library/Application Support/Keyling/` and is preserved on uninstall. Delete that directory manually if you want a clean wipe.

---

## Usage

### Default Keybindings

All global shortcuts can be customized under **Preferences → Shortcuts**.

| Action | Chinese Mode | English Candidate Mode |
| --- | --- | --- |
| Commit candidate | `Space` / `1-6` | `Enter` |
| Space / raw code | `Enter` (commit raw Pinyin) | `Space` (insert space in sentence, or accept highlighted completion + space) |
| Toggle target-language candidates | `Tab` | `Tab` (`Enter` or `Space` commits translation) |
| Bookmark / unbookmark word | `Shift+Tab` | `Shift+Tab` |
| Move selection / edit preedit | `←` / `→` (`←` at index 0 moves caret into Pinyin) | `←` / `→` |
| Page navigation | `-` / `=` or `,` / `.` | `-` / `=` |
| Expand / collapse grid | `↓` (horizontal) / `` ` `` | `↓` (horizontal) / `` ` `` |
| Switch ZH / EN mode | Tap `Shift` | Tap `Shift` |
| Switch Traditional / AI mode | `Ctrl+T` | `Ctrl+T` |
| Toggle punctuation width | `Ctrl+.` | `Ctrl+.` |
| Toggle clipboard history | `Ctrl+Shift+V` | `Ctrl+Shift+V` |

### Input Engine & Dictionaries

- **Pinyin schemes**: Full Pinyin plus five Shuangpin layouts (Xiaohe, Microsoft, Ziranma, Sogou, Zhineng ABC), initialism and mixed Jianpin (`zg` → 中国, `zgren` → 中国人), per-pair fuzzy Pinyin, adjacency/transposition typo tolerance, Viterbi N-gram sentence decoding, and dynamic frequency promotion.
- **`u`-mode stroke & radical-split input**: Start with `u` for five-stroke input (`h` 一, `s` 丨, `p` 丿, `n`/`d` 丶, `z` 乙, e.g. `uhspn` → `木`) or radical composition (`uhuohuohuo` → `焱`, `uriyue` → `明`), with tone-marked Pinyin shown next to each character (use `uu` or `u'` in Shuangpin schemes where `u` maps to `sh`).
- **Emoji input**: Contextual emoji candidates in both Chinese and English modes (e.g. `kaixin` → `😄`, `coffee` → `☕`, `emoji`/`biaoqing`), plus `:keyword` search in English mode (e.g. `:fire` → `🔥`).
- **Multilingual date & time quick inputs**: Locale-aware quick insertion for Simplified/Traditional Chinese, English, Japanese, Korean, French, German, Spanish, and Russian, automatically surfacing your active learning target language's format alongside the primary locale:

| Type | Chinese Mode (Full / Jianpin / Shuangpin) | English / Latin Mode | Example Output |
| --- | --- | --- | --- |
| Date | `rq` / `riqi` / `jintian` / `mt` / `zt` | `date` / `today` / `tomorrow` / `yesterday` | `2026年12月21日`, `December 21, 2026`, `2026-12-21` |
| Time | `sj` / `shijian` / `xianzai` | `time` / `now` | `12:27`, `12点27分`, `12:27 PM` |
| Date & Time | `rqsj` / `riqishijian` | `datetime` | `2026年12月21日 12:27`, `December 21, 2026 12:27 PM` |
| Weekday / Year | `xq` / `xingqi` / `jinnian` | `week` / `weekday` / `year` | `星期一`, `Monday`, `2026` |
| Timestamp / ISO | `sjc` / `shijianchuo` | `timestamp` / `isodate` / `:iso` | `1797827265`, `2026-12-21T12:27:45+08:00` |
| Other languages | `rqja`, `sjde`, `rqsjfr`, `xqko` (suffixes: `tw`/`en`/`ja`/`ko`/`fr`/`de`/`es`/`ru`) | Native triggers: `hiduke`/`jikan` (JA), `naljja`/`sigan` (KO), `datum`/`uhrzeit` (DE), `fecha`/`hora` (ES), `aujourdhui`/`heure` (FR), `segodnya`/`vremya` (RU); or colon commands `:date-ja`, `:time de`, `:datetime-fr` | `令和8年12月21日`, `2026년 12월 21일`, `21.12.2026, 12:27 Uhr`, `21 décembre 2026`, `21 de diciembre de 2026`, `21 декабря 2026 г.` |

- **Clipboard history (Win+V style)**: Press `Ctrl+Shift+V` (customizable) or use the top input menu to open a floating themed clipboard history panel near the caret. Captures text and screenshots locally in SQLite (WAL), supports deduplication, pinning (`P`), deletion (`⌫`), clearing unpinned items, `↑`/`↓` + `Enter` / `1-9` / mouse click pasting, and automatically ignores concealed/transient password-manager entries.
- **Punctuation & auto-pairing**: Automatic full-width Chinese punctuation (preserving decimal points such as `3.14`); bracket/quote auto-pairing across all languages with paired Backspace deletion of empty pairs.
- **Dictionaries**: Background loading and scheduled sync of Google AOSP Pinyin 65k and CC-CEDICT, plus Google Gboard personal dictionary TSV import/export and persistent user-coined words.

### Translation & Learning

- **Independent target languages**: Configure separate translation targets for Chinese input and English input (English, Simplified/Traditional Chinese, Japanese, Korean, French, German, Spanish, Russian, or Off).
- **Offline-first pipeline**:
  - Traditional mode (default): `in-memory LRU cache → local bilingual dictionary / offline JS plugins → optional Mozilla Bergamot local offline NMT (macOS 13–26) / Apple on-device neural translation (macOS 26+) → online HTTP plugins`.
  - AI mode: Supports OpenAI-compatible endpoints, Gemini, and local Ollama, with optional expression polishing and grammar notes.
  - Network gate: Turning off network access blocks all outbound HTTP requests in core so Keyling runs strictly offline.
- **Vocabulary book**: Toggle with `Shift+Tab` (or enable auto-save in Preferences) and export to Anki TSV or CSV.
- **Interface language**: Defaults to macOS system language; switchable live between Follow System, Simplified Chinese, English, and Japanese.

### Data Directory

```text
~/Library/Application Support/Keyling/
├── config.json           # Main configuration
├── plugin_settings.json  # Plugin enabled states & API keys (chmod 0600)
├── keyling_user.db       # SQLite (WAL) user frequencies, coined words, bigrams, vocabulary
├── dicts/                # Synced Google 65k / CC-CEDICT files
├── bergamot/             # Optional downloaded Mozilla Bergamot offline NMT models
├── themes/               # Imported or custom themes
└── plugins/              # Custom translation plugins (.json / .js)
```

---

## Themes

Themes are packaged as single `.lltheme` (or `.zip`) archives containing `theme.json` (or `theme.yaml`) and an optional `assets/` folder. Import archives under **Preferences → Themes → Import...**, or create, edit, and export themes directly in the built-in editor.

See [themes/default.json](themes/default.json), [themes/editorial-card.json](themes/editorial-card.json), and the sample archive [themes/sakura-anime.lltheme](themes/sakura-anime.lltheme).

### Archive Layout

```text
my-theme.lltheme (ZIP)
├── theme.json            # or theme.yaml / theme.yml
└── assets/
    ├── bg_light.png      # optional background image
    └── mascot.png        # optional corner sticker (PNG / JPEG / WebP / GIF / safe SVG)
```

### Schema Highlights

- `meta`: `id`, `name`, `author`, `version`, `description` (`default` and `editorial-card` are reserved built-in IDs).
- `layout`: Orientation, corner radius, border width, padding, candidates per page, expanded grid dimensions, and reorderable `slots` (`preedit`, `candidates`, `translation_preview`, `learning_card`).
- `typography`: Font family and per-region sizes.
- `tokens.light` / `tokens.dark`: 15 `#RRGGBB`/`#RRGGBBAA` color tokens, `vibrancy`, optional `background_gradient`/`gradient_angle`, and optional `background_image`/`background_image_opacity`.
- `decorations`: Up to 4 corner peeking stickers (`top_left`, `top_right`, `bottom_left`, `bottom_right`) with size, offset, and opacity controls.

All imported archives go through strict pre-import validation: numeric bounds, HEX color checks, relative-only asset paths with canonical containment, magic-byte verification (blocking `<script>`/`javascript:` in SVG), and anti-ZIP-bomb limits (10 MB per file, 25 MB total, max 64 entries).

---

## Translation Plugins

Drop `.json` or `.js` files into `~/Library/Application Support/Keyling/plugins/`. See [plugins/](plugins/) for built-in examples.

### 1. Declarative HTTP Plugins (`.json`)

```json
{
  "id": "my-translator",
  "name": "My Translator",
  "version": "1.0.0",
  "kind": "traditional",
  "enabled": true,
  "priority": 80,
  "requires_network": true,
  "is_local_loopback": false,
  "runtime": {
    "type": "http",
    "method": "GET",
    "url": "https://api.example.com/translate?sl={{source_lang}}&tl={{target_lang}}&q={{text_urlencoded}}",
    "headers": {
      "Authorization": "Bearer {{secret.api_key}}"
    },
    "timeout_ms": 2500,
    "response_path": "data.translation"
  }
}
```

- Template placeholders: `{{text}}`, `{{text_urlencoded}}`, `{{text_json}}`, `{{source_lang}}`, `{{target_lang}}`, `{{secret.<key>}}`, `{{config.<key>|<default>}}`.
- `response_path` supports dot paths and `*` array wildcards (e.g. `0.*.0` for Google Translate). Structured JSON responses can also supply `translation`/`translations`, `ipa`, `pos`, `meaning`, `example`, `polish`, and `grammar_note`.

### 2. Sandboxed JavaScript Plugins (`.js`)

Executed in a pure-Rust `boa_engine` sandbox with strict loop/recursion limits and no filesystem or network access:

```js
var pluginMeta = {
  id: "my-phrasebook",
  name: "Custom Phrasebook",
  version: "1.0.0",
  kind: "traditional",
  enabled: true,
  priority: 60,
  requires_network: false
};

function translate(text, sourceLang, targetLang) {
  if (targetLang === "en" && text === "你好世界") {
    return JSON.stringify({
      translation: "Hello, World!",
      ipa: "/həˈloʊ wɜːrld/",
      pos: "phrase",
      meaning: "Classic greeting"
    });
  }
  return "";
}
```

---

## Development

### Architecture

```text
Keyling.app (LSBackgroundOnly IMK Daemon)      KeylingPreferences.app (Standalone Foreground App)
  ├── LLIMKInputController (IMK host)             └── PreferencesWindow (SwiftUI settings & theme editor)
  ├── CandidatePanel (non-activating panel)                    │
  └── CoreBridge ────────── C ABI (llime_core.h) ─────────────┘
                                  │                 ▲
                            libllime_ffi.a          │ DistributedNotificationCenter (LlimeIPC)
                                  │                 │ Cross-process hot reload
            ┌─────────────────────┴─────────────────┘
            ▼
      llime-core (session state machine, punctuation/pairing, shortcuts, dict scheduler)
       ├── llime-engine     Double-Array Trie, Pinyin/Shuangpin/fuzzy/typo, Viterbi N-gram, EN candidates
       ├── llime-storage    Dedicated SQLite WAL worker, Gboard TSV, Anki/CSV export, dict sync
       ├── llime-translate  Offline-first coordinator, LRU cache, network privacy gate
       ├── llime-plugin     HTTP template engine + boa_engine JS sandbox
       └── llime-theme      Theme parser, security validator, .lltheme/.zip archiver
```

| Path | Responsibility |
| --- | --- |
| `crates/llime-engine` | Static lexicon, DAT index, Pinyin/Shuangpin/fuzzy/typo engine, Viterbi decoder, English completion |
| `crates/llime-storage` | Background-thread SQLite WAL persistence, official dictionary sync |
| `crates/llime-theme` | Theme JSON/YAML schema, pre-import validation, `.lltheme` import/export |
| `crates/llime-plugin` | Declarative HTTP runtime, `boa_engine` JS sandbox, persisted plugin settings |
| `crates/llime-translate` | Sync local lookup + Tokio async translation + offline gate |
| `crates/llime-core` | Input session state machine, config management, `reload_from_disk` |
| `crates/llime-ffi` | C-ABI JSON bridge compiled into `libllime_ffi.a` |
| `macos/Sources/CLlimeCore` | C header `include/llime_core.h` exposed to SwiftPM |
| `macos/Sources/Keyling` | IMK controller, candidate panel, theme renderer, Apple Translation bridge, Preferences, L10n |
| `scripts/` | Icon generator and `.pkg` packaging scripts |

### Implementation Notes

1. **Zero main-thread disk IO (< 10ms keystroke budget)**: Keystrokes hit in-memory DAT and overlays only. SQLite writes go through `crossbeam-channel` to a worker thread; dictionary hydration and network requests run on Tokio workers.
2. **Separate Preferences process**: macOS `IMKServer` daemons (`LSBackgroundOnly = true`) must never call `NSApp.setActivationPolicy` or `NSApp.activate`, or macOS immediately deactivates the server and switches input source back to ABC. Preferences therefore runs as a nested helper app (`Contents/Helpers/KeylingPreferences.app`, bundle ID `com.keyling.preferences`), syncing changes live via `DistributedNotificationCenter` and `llime_reload_from_disk`.
3. **Flat IMK menu items**: macOS `TextInputMenuAgent` drops submenu callbacks and `representedObject` over XPC, so `IMKInputController.menu()` uses flat top-level items with explicit `@objc` selectors.
4. **Updating FFI**: Any C-ABI change must update `crates/llime-ffi/src/lib.rs`, `macos/Sources/CLlimeCore/include/llime_core.h`, and `macos/Sources/Keyling/Bridge/CoreBridge.swift`. `Makefile` deletes the previous Swift binary before `swift build` so `libllime_ffi.a` always relinks.

### Make Targets

```bash
cargo test --release --workspace   # Run all Rust tests (including <10ms full-lexicon latency test)
make bundle                        # Build & sign build/Keyling.app
make install                       # Build, install to ~/Library/Input Methods/Keyling.app, hot-register
make pkg                           # Build dist/Keyling-<version>.pkg
make dist                          # Build .pkg and dist/SHA256SUMS.txt
make clean                         # Remove build artifacts

# Signed release build with Apple Developer IDs:
make dist VERSION=0.1.0 \
  SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" \
  INSTALLER_IDENTITY="Developer ID Installer: Your Name (TEAMID)"
```

### Debugging

Stream live IMK menu, mode switch, and IPC logs:

```bash
log stream --predicate 'subsystem == "com.keyling.inputmethod"' --style compact
```

Launch the standalone Preferences app directly:

```bash
open ~/Library/Input\ Methods/Keyling.app/Contents/Helpers/KeylingPreferences.app
```

---

## Troubleshooting

**System Settings shows a stale name or blank row in Add Input Source**  
`Keyboard-Settings.extension` keeps its own `IntlDataCache`. Quit System Settings (`⌘Q`) and reopen it. If it persists, rerun `make install` (which clears that cache and restarts menu agents).

**Natural sentence translation while offline**  
On macOS 15+, download the Apple offline language packs via **Preferences → Learning → Apple Offline Translation** (or **System Settings → General → Language & Region → Translation Languages**).

**Candidates still appear after disabling English Candidates**  
Check that you are currently in English mode (tap `Shift`, or check `Mode: English` in the menu bar / `Keyling (English)` input source). Letters typed in Chinese mode still trigger Pinyin composition.

**Porting to another platform**  
The Rust workspace has no macOS dependency. Run `cargo build --release -p llime-core` or `cargo test --workspace` on any platform and bind your native IME frontend to `llime-ffi`.

---

## License

MIT
