# Keyling

简体中文 | [English](README.en.md)

Keyling 是一个面向语言学习场景的输入法，目前支持 **macOS 13+**（原生 `InputMethodKit`）。核心引擎、词库、主题和插件系统用 Rust 实现，通过 C ABI 静态链接到 Swift 宿主，便于后续扩展至其他平台。

输入中文或英文时，候选栏会实时给出目标语言译文、音标/拼音和词典释义；按 `Tab` 可以直接切换为目标语言候选上屏，按 `Shift+Tab` 可随手收入生词本。

---

## 目录

- [安装与启用](#安装与启用)
- [使用说明](#使用说明)
- [主题制作与导入](#主题制作与导入)
- [翻译插件开发](#翻译插件开发)
- [从源码构建与开发](#从源码构建与开发)
- [常见问题](#常见问题)
- [License](#license)

---

## 安装与启用

### 方式一：安装包（推荐）

从 Releases 下载对应架构的 `Keyling-<version>-arm64.pkg`（Apple Silicon）或 `Keyling-<version>-x86_64.pkg`（Intel），双击按提示安装到 `/Library/Input Methods/Keyling.app`，安装脚本会自动注册并启用输入法，无需注销。

### 方式二：从源码安装

需要 macOS 13+、Rust（stable）和 Xcode Command Line Tools（Swift 5.10+）：

```bash
git clone https://github.com/shawngao-org/Keyling.git
cd Keyling
make install
```

`make install` 会编译 Rust 静态库与 Swift 宿主，签名后安装到 `~/Library/Input Methods/Keyling.app` 并自动注册输入源。

### 在 macOS 中添加输入法

安装脚本会自动尝试启用输入源；如果顶部菜单栏尚未出现 **Keyling**：

1. 打开 **系统设置 → 键盘 → 输入法 → 编辑 → `+`**。
2. 在 **简体中文** 下选择 **Keyling（简体中文）**，或在 **英文** 下选择 **Keyling（英文）**（两者可只加其一，也可同时添加）。
3. 切换至 **Keyling** 后，点击顶部输入法菜单里的 **偏好设置与主题管理...** 即可配置语言、主题、快捷键、插件和词库。

> 如果在安装/更新期间「系统设置」一直处于打开状态，按 `⌘Q` 退出并重新打开即可刷新列表。

### 卸载

```bash
# 用户目录安装（make install）
make uninstall

# 系统目录安装（.pkg 安装）
launchctl bootout "gui/$(id -u)/com.keyling.inputmethod.agent" 2>/dev/null || true
killall Keyling KeylingPreferences 2>/dev/null || true
sudo rm -f "/Library/LaunchAgents/com.keyling.inputmethod.agent.plist"
sudo rm -rf "/Library/Input Methods/Keyling.app"
```

用户数据位于 `~/Library/Application Support/Keyling/`，卸载应用不会自动删除，如需彻底清除可手动删除该目录。

---

## 使用说明

### 默认按键

所有全局快捷键均可在「偏好设置 → 快捷键」中自定义。

| 操作 | 中文模式 | 英文候选模式 |
| --- | --- | --- |
| 确认上屏当前候选 | `Space` / 数字键 `1-6` | `Enter` |
| 插入空格 / 原始编码上屏 | `Enter`（上屏原始拼音） | `Space`（输入空格拼写整句；高亮补全词时接受并加空格） |
| 切换目标语言候选上屏 | `Tab` | `Tab`（切换后 `Enter` / `Space` 均可上屏译文） |
| 收藏 / 取消收藏生词 | `Shift+Tab` | `Shift+Tab` |
| 候选词移动 / 拼音内光标编辑 | `←` / `→`（首位继续按 `←` 移入拼音内修改） | `←` / `→` |
| 翻页 | `-` / `=` 或 `,` / `.` | `-` / `=` |
| 展开 / 收起候选网格 | `↓`（横版）/ `` ` `` | `↓`（横版）/ `` ` `` |
| 中 / 英模式切换 | 单击 `Shift` | 单击 `Shift` |
| 切换传统 / AI 翻译 | `Ctrl+T` | `Ctrl+T` |
| 切换全角 / 半角标点 | `Ctrl+.` | `Ctrl+.` |
| 打开 / 关闭剪贴板历史（全局，含 ABC） | `Ctrl+Shift+V` | `Ctrl+Shift+V` |

### 输入与词库

- **拼音方案与组词引擎**：支持全拼，以及小鹤、微软、自然码、搜狗、智能 ABC 五种双拼；支持最长 8 音节简拼与简全混拼（如 `zg` → 中国、`zgwt` → 这个问题、`sgsrf` → 搜狗输入法）、末音节边打边出预测（如 `gengxi` → 更新、`dabuda` → 达不到）、常见口语异读容错（如 `jiaose` → 角色、`shuifu` → 说服）、邻键/换位纠错，以及基于 14 万+ 二元搭配（含子词回退）的 Viterbi 整句解码与动态调频。
- **中文模式下英文混输与补全**（兼容全拼与五种双拼，可在偏好设置中开关）：无需切换输入模式，直接识别首字母大写、驼峰与全大写输入（如 `Book`、`iPhone`、`macOS`、`GitHub`、`API`，以及 `Bzhan` → `B站`、`UPzhu` → `UP主`、`Upan` → `U盘` 等中英混合词）和常见小写英文单词（如 `book`、`hello`、`python`、`docker`），支持 `Space` / `Enter` 上屏，并在高亮英文候选时自动展示中文释义与音标。
- **模糊音与自定义映射**（兼容全拼与双拼）：
  - 内置 31 项规则与方言预设：涵盖声母（`z/c/s ↔ zh/ch/sh`、`l ↔ n`、`f ↔ h`、`r ↔ l`、`r ↔ y`、`g ↔ k`、`b ↔ p`、`d ↔ t`、尖团音 `j/q/x ↔ z/c/s`）、韵母（`an/en/in/ian/uan ↔ ang/eng/ing/iang/uang`、`eng ↔ ong`、`un ↔ ong`、`in ↔ en`、`uo ↔ o`、`ai ↔ ei`、`ao ↔ ou`、`iong ↔ un`）及方言音节（`wang ↔ huang`、`fei ↔ hui`、`fu ↔ hu`、`fen ↔ hun`、`fa ↔ hua`、`feng ↔ hong`），提供南方、西南、粤闽等快捷预设。
  - 自定义映射管理：支持在偏好设置中手动添加、编辑、启停和删除声母、韵母或整音节规则，可分别指定双向（`↔`）或单向（`→`，如仅 `z → zh`、`fong → feng`），并支持纯文本或 Rime `derive` 规则批量导入。
- **`u` 笔画与拆字输入**：输入 `u` 开头进入笔画/拆字模式，支持五笔画（`h` 横、`s` 竖、`p` 撇、`n`/`d` 捺点、`z` 折，如 `uhspn` → `木`）及部件拆字（如 `uhuohuohuo` → `焱`、`uriyue` → `明`），候选旁自动标注带声调拼音；双拼模式下使用 `uu` 或 `u'` 触发。
- **Emoji 输入**：中英文模式下输入对应词或拼音自动联想常用 Emoji（如 `kaixin` → `😄`、`kafei` → `☕`、`emoji` / `biaoqing` 浏览常用表情）；英文模式下亦支持 `:fire`、`:smile` 等冒号关键词检索。
- **多语言日期与时间快捷输入**：支持简中、繁中、英语、日语、韩语、法语、德语、西班牙语、俄语的本地化日期、时间、日期时间、星期与时间戳快捷上屏，并会自动附带当前学习目标语言的对应格式：

| 类别 | 中文模式触发词（含双拼） | 英文 / 拉丁模式触发词 | 输出示例（遵循各语言书写习惯） |
| --- | --- | --- | --- |
| 日期 | `rq` / `riqi` / `jintian` / `mt` / `zt` | `date` / `today` / `tomorrow` / `yesterday` | `2026年12月21日`、`December 21, 2026`、`2026-12-21` |
| 时间 | `sj` / `shijian` / `xianzai` | `time` / `now` | `12:27`、`12点27分`、`12:27 PM` |
| 日期时间 | `rqsj` / `riqishijian` | `datetime` | `2026年12月21日 12:27`、`December 21, 2026 12:27 PM` |
| 星期 / 年份 | `xq` / `xingqi` / `jinnian` | `week` / `weekday` / `year` | `星期一`、`Monday`、`2026年` |
| 时间戳 / ISO | `sjc` / `shijianchuo` | `timestamp` / `isodate` / `:iso` | `1797827265`、`2026-12-21T12:27:45+08:00` |
| 其他常见语言 | `rqja` / `sjde` / `rqsjfr` / `xqko` 等（后缀支持 `tw`/`en`/`ja`/`ko`/`fr`/`de`/`es`/`ru`） | 原生词：`hiduke`/`jikan`（日）、`naljja`/`sigan`（韩）、`datum`/`uhrzeit`（德）、`fecha`/`hora`（西）、`aujourdhui`/`heure`（法）、`segodnya`/`vremya`（俄）；或冒号命令 `:date-ja`、`:time de`、`:datetime-fr` | `令和8年12月21日`、`2026년 12월 21일`、`21.12.2026, 12:27 Uhr`、`21 décembre 2026`、`21 de diciembre de 2026`、`21 декабря 2026 г.` |

- **剪贴板历史（类 Windows `Win+V`，全输入法通用）**：后台随登录自动常驻，在系统自带 `ABC` 等任意输入法下均可按全局快捷键 `Ctrl+Shift+V`（可自定义）或通过顶部输入法菜单在光标附近呼出悬浮剪贴板面板；支持文本与截图记录、自动去重、固定置顶（`P`）、单项删除（`⌫`）、清空未固定项，通过 `↑/↓` + `Enter`、数字键 `1-9` 或鼠标单击选择条目后，在 Keyling 激活或已授权「辅助功能」时直接自动粘贴（其他输入法未授权时自动复制到剪贴板供 `⌘V` 粘贴），并自动跳过密码管理器的敏感剪贴板内容（`ConcealedType` / `TransientType`）。
- **标点与自动补全**：中文模式下自动映射全角标点（保留数字上下文中的小数点如 `3.14`）；所有语言默认开启括号/引号自动补全，删除空括号对时会成对删除。
- **多源现代词库与定时增量同步**：内置 43 万+ 现代汉语拼音词条、14 万+ 二元词组搭配与 10 万+ 双语释义；后台支持按 12 小时 / 24 小时 / 7 天 / 30 天周期通过 HTTP `ETag` / `Last-Modified` 增量同步多个持续维护的开源词库源（万象拼音每日词库、中文维基/网络流行语词库、`mozillazg/phrase-pinyin-data`、Google AOSP Pinyin 65k 与 CC-CEDICT），并支持订阅自定义 Rime `.dict.yaml` / `.tsv` / `.zip` 词库链接、导入导出 Google Gboard 个人词典 TSV 及自造词持久化。

### 翻译与学习

- **中英双侧独立目标语言**：在「语言学习」中可分别为中文输入和英文输入指定目标翻译语言（支持英语、简/繁体中文、日语、韩语、法语、德语、西班牙语、俄语或关闭）。
- **离线优先**：
  - 传统模式（默认）：按 `内存缓存 → 本地双语词典 / 离线 JS 插件 → Bergamot 本地离线神经翻译（可选开关，macOS 13–26 通用） / Apple 端侧离线神经翻译（macOS 26+） → 在线免费翻译插件` 的顺序获取结果。
  - AI 模式：接入 OpenAI 兼容 API、Gemini 或本机 Ollama，可选开启表达润色与语法提示。
  - 联网总开关：在顶部菜单或偏好设置中关闭后，核心层会拦截全部外部 HTTP 请求，纯本地运行。
- **生词本**：按 `Shift+Tab` 手动收藏或移除，也支持在设置中开启自动记录，支持导出 Anki TSV 和 CSV。
- **界面语言**：默认跟随 macOS 系统语言，可在「通用与输入 → 界面语言」中随时切换简体中文、English、日本語，设置窗口与顶部输入法菜单实时生效。

### 数据目录

默认配置文件与用户数据存放在 `~/Library/Application Support/Keyling/`：

```text
~/Library/Application Support/Keyling/
├── config.json           # 主配置
├── plugin_settings.json  # 插件开关与密钥（权限 0600）
├── keyling_user.db       # SQLite (WAL) 用户词频、自造词、二元词组、生词本
├── dicts/                # 定时增量同步的多源词库与 ETag 缓存（万象每日词库 / 维基热词 / Google 65k / CC-CEDICT）
├── bergamot/             # 可选下载的 Mozilla Bergamot 本地离线神经翻译模型
├── themes/               # 用户导入或新建的主题目录
└── plugins/              # 用户自定义翻译插件（.json / .js）
```

---

## 主题制作与导入

Keyling 的主题由一份清单文件（`theme.json` 或 `theme.yaml`）及可选的 `assets/` 素材目录组成，分发时打包为 `.lltheme`（或 `.zip`）单个压缩包，在「偏好设置 → 主题外观 → 导入主题包...」中导入，也可以直接在界面里可视化编辑或导出。

参考内置主题：[themes/default.json](themes/default.json)、[themes/editorial-card.json](themes/editorial-card.json) 及动漫示例主题包 [themes/sakura-anime.lltheme](themes/sakura-anime.lltheme)。

### 压缩包结构

```text
my-theme.lltheme (ZIP)
├── theme.json            # 也可以是 theme.yaml / theme.yml
└── assets/
    ├── bg_light.png      # 可选：背景图
    └── mascot.png        # 可选：角落贴纸（支持 PNG / JPEG / WebP / GIF / 安全 SVG）
```

### 核心配置项

- `meta`：`id`、`name`、`author`、`version`、`description`（不能覆盖内置 ID `default` / `editorial-card`）。
- `layout`：横/竖版方向、圆角、边框宽度、内边距、每页候选数、展开网格行列数，以及可自由重排的 `slots` 数组（支持 `preedit`、`candidates`、`translation_preview`、`learning_card` 四类槽位）。
- `typography`：字体族（如 `SF Pro Text`、`SF Rounded`、`PingFang SC`、`New York`）与各区域字号。
- `tokens.light` / `tokens.dark`：15 个 HEX 颜色项（`#RRGGBB` 或 `#RRGGBBAA`）、毛玻璃材质 `vibrancy`（`none` / `popover` / `hud_window` / `sidebar`）、可选双色渐变 `background_gradient` / `gradient_angle`，以及可选背景图 `background_image` / `background_image_opacity`。
- `decorations`：四角破框装饰贴纸数组，每个元素支持 `id`、`image`、`anchor`（`top_left` / `top_right` / `bottom_left` / `bottom_right`）、`width`、`height`、`offset_x`、`offset_y`、`opacity`。

导入时会执行前置校验：检查所有数值范围、颜色格式、素材相对路径与魔数头（拒绝路径穿越、含 `<script>`/`javascript:` 的 SVG、单文件 > 10 MB 或解压总量 > 25 MB 的异常压缩包）。

---

## 翻译插件开发

将 `.json` 或 `.js` 插件放入 `~/Library/Application Support/Keyling/plugins/`，在偏好设置中重新加载或启用即可生效。参考内置实现：[plugins/](plugins/)。

### 1. 声明式 HTTP 插件（`.json`）

适用于接入 REST / OpenAI 兼容 / 本地 Ollama 等服务，无需写代码：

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

- `kind`：`"traditional"` 或 `"ai"`。
- 模板变量：`{{text}}`、`{{text_urlencoded}}`、`{{text_json}}`、`{{source_lang}}`、`{{target_lang}}`、`{{secret.<key>}}`、`{{config.<key>|<default>}}`。
- `response_path`：按点号取 JSON 路径，支持 `*` 通配拼接数组（如 Google Translate 的 `0.*.0`）。响应体本身若是 JSON 对象，还可返回 `translation` / `translations`、`ipa`、`pos`、`meaning`、`example`、`polish`、`grammar_note` 等结构化字段。

### 2. 沙盒 JavaScript 插件（`.js`）

运行在纯 Rust 的 `boa_engine` 沙盒中（限制循环次数与递归深度，无文件系统与网络权限），适合离线短语表、领域术语映射或自定义文本处理：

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
      meaning: "常见示例问候语"
    });
  }
  return "";
}
```

---

## 从源码构建与开发

### 目录与架构

```text
Keyling.app (LSBackgroundOnly IMK Daemon)      KeylingPreferences.app (独立前台设置进程)
  ├── LLIMKInputController (IMK 宿主)             └── PreferencesWindow (SwiftUI 设置与主题编辑)
  ├── CandidatePanel (无焦点浮动候选窗)                        │
  └── CoreBridge ────────── C ABI (llime_core.h) ─────────────┘
                                  │                 ▲
                            libllime_ffi.a          │ DistributedNotificationCenter (LlimeIPC)
                                  │                 │ 跨进程热重载 config / themes / plugins / db
            ┌─────────────────────┴─────────────────┘
            ▼
      llime-core (会话状态机、标点/成对补全、快捷键、后台词库调度)
       ├── llime-engine     DAT 双数组 Trie、拼音/双拼/模糊音/纠错、Viterbi N-gram、英文候选
       ├── llime-storage    异步 SQLite WAL 线程、Gboard TSV、Anki/CSV 导出、词库同步
       ├── llime-translate  离线优先翻译协调器、LRU 缓存、联网隐私闸门
       ├── llime-plugin     HTTP 声明式插件 + boa_engine 沙盒 JS 运行时
       └── llime-theme      主题解析、安全校验、.lltheme/.zip 打包与解包
```

| 路径 | 职责 |
| --- | --- |
| `crates/llime-engine` | 词库加载、Double-Array Trie、拼音切分、双拼映射、模糊音、纠错、Viterbi 解码、英文补全 |
| `crates/llime-storage` | 独立后台线程 SQLite (WAL) 持久化、多源词库 ETag 增量同步与 Gzip 原子写入 |
| `crates/llime-theme` | 主题 JSON/YAML 解析、导入前严格校验、`.lltheme` 压缩包导入导出 |
| `crates/llime-plugin` | HTTP 模板渲染与 JSON Path 提取、`boa_engine` JS 沙盒、插件配置持久化 |
| `crates/llime-translate` | 同步本地查词 + Tokio 异步翻译协调 + 离线隐私门控 |
| `crates/llime-core` | 完整输入法状态机、配置读写、跨进程 `reload_from_disk` |
| `crates/llime-ffi` | `extern "C"` JSON FFI 导出与内存释放接口，编译为 `libllime_ffi.a` |
| `macos/Sources/CLlimeCore` | C 头文件 `include/llime_core.h`（SwiftPM 桥接模块） |
| `macos/Sources/Keyling` | macOS IMK 控制器、候选面板、主题渲染器、Apple 离线翻译桥接、偏好设置与多语言层 |
| `scripts/` | 图标生成脚本与 `.pkg` 打包脚本 |

### 设计约束（修改代码前请留意）

1. **按键热路径零磁盘 IO，延迟 < 10ms**：所有按键处理只查内存中的 DAT 与 overlay；SQLite 写入走 `crossbeam-channel` 到独立后台线程，词库加载与网络翻译走 Tokio worker，再通过回调或原子槽位热更新。
2. **IMK 守护进程与偏好设置进程隔离**：macOS 的 `IMKServer` 进程以 `LSBackgroundOnly = true` 运行，**绝不能**调用 `NSApp.setActivationPolicy` 或 `NSApp.activate`，否则系统会立即停用当前输入法并切回 ABC。偏好设置因此拆分为独立 Bundle ID（`com.keyling.preferences`）的内嵌助手应用 `Contents/Helpers/KeylingPreferences.app`，两端通过 `DistributedNotificationCenter`（`LlimeIPC`）触发 `llime_reload_from_disk` 实时同步。
3. **顶部菜单栏扁平化**：macOS `TextInputMenuAgent` 通过 XPC 转发 `IMKInputController.menu()` 时会丢弃子菜单回调和 `representedObject`，因此顶部菜单项统一使用顶层菜单项与固定 `@objc` selector。
4. **FFI 修改需同步三处**：新增 FFI 函数时需同时更新 `crates/llime-ffi/src/lib.rs`、`macos/Sources/CLlimeCore/include/llime_core.h` 和 `macos/Sources/Keyling/Bridge/CoreBridge.swift`。`Makefile` 在 `swift-build` 前会自动删除旧的 Swift 可执行产物以强制重新链接 `libllime_ffi.a`。

### 常用命令

```bash
# 运行全部 Rust 单元测试（包含全量词库 <10ms 延迟断言与主题安全校验测试）
cargo test --release --workspace

# 仅编译打包 build/Keyling.app（不安装）
make bundle

# 编译、签名、安装到 ~/Library/Input Methods/Keyling.app 并热注册
make install

# 构建分发安装包（输出到 dist/）
make pkg          # dist/Keyling-<version>.pkg
make dist         # 生成 .pkg 与 SHA256SUMS.txt

# 使用 Apple Developer ID 证书正式签名
make dist VERSION=0.1.0 \
  SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" \
  INSTALLER_IDENTITY="Developer ID Installer: Your Name (TEAMID)"

# 清理构建产物
make clean
```

### 调试与日志

查看 IMK 菜单、IPC 跨进程同步与输入法切换日志：

```bash
log stream --predicate 'subsystem == "com.keyling.inputmethod"' --style compact
```

独立启动偏好设置窗口调试（不影响正在运行的 IMK 进程）：

```bash
open ~/Library/Input\ Methods/Keyling.app/Contents/Helpers/KeylingPreferences.app
```

---

## 常见问题

**1. 安装或更新后，系统设置的「添加输入法」列表没刷新或出现空白行**  
macOS 的 `Keyboard-Settings.extension` 会缓存旧的 `IntlDataCache`。按 `⌘Q` 彻底退出「系统设置」后重新打开即可；如仍有残留，运行一次 `make install`（脚本会自动清理该扩展的陈旧缓存并重启菜单服务）。

**2. 离线状态下如何获得更自然的整句翻译？**  
在 macOS 15 及以上系统，打开「偏好设置 → 语言学习 → Apple 离线翻译」点击下载离线语言包（或前往「系统设置 → 通用 → 语言与地区 → 翻译语言」手动下载），下载后断网也可走端侧神经翻译。

**3. 关闭「英文候选与翻译」后为什么打字还是出候选框？**  
确认当前处于**英文模式**（单击 `Shift` 切换，或顶部菜单显示 `输入模式：英文 EN` / 系统输入源为 `Keyling（英文）`）。在中文模式下输入字母仍按拼音组词。

**4. 如何只构建核心 Rust 引擎（例如为其他平台移植）？**  
Rust workspace 完全独立于 macOS 代码，在任意平台直接运行 `cargo build --release -p llime-core` 或 `cargo test --workspace` 即可，前端只需对接 `llime-ffi` 暴露的 JSON 接口。

---

## License

代码以 **MIT** 协议开源。内置及运行时可选同步的开源词库遵循各自上游许可协议：

- [amzxyz/rime_wanxiang](https://github.com/amzxyz/rime_wanxiang) & [amzxyz/RIME-LMDG](https://github.com/amzxyz/RIME-LMDG) — `CC-BY-4.0`
- [mozillazg/pinyin-data](https://github.com/mozillazg/pinyin-data) & [mozillazg/phrase-pinyin-data](https://github.com/mozillazg/phrase-pinyin-data) — `MIT`
- [thunlp/THUOCL](https://github.com/thunlp/THUOCL) & [fxsjy/jieba](https://github.com/fxsjy/jieba) — `MIT`
- Google AOSP `PinyinIME` — `Apache-2.0`
- MDBG `CC-CEDICT` & [felixonmars/fcitx5-pinyin-zhwiki](https://github.com/felixonmars/fcitx5-pinyin-zhwiki)（双语词典与运行时可选同步词源）— `CC-BY-SA-4.0`
