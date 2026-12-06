# bmvp-text 整体架构文档

> 本文档基于当前仓库源码梳理，描述 `bmvp-text` 的设计原则、分层架构、模块职责、核心子系统实现、CI/CD 发布体系以及目标重构演进蓝图。  
> 针对当前代码中已识别的缺陷、性能瓶颈与待完善项，请参阅配套文档 [optimization-roadmap.md](optimization-roadmap.md)。

---

## 1. 项目概述与设计原则

### 1.1 项目定位
`bmvp-text` 是一个完全参考 **Zed** 页面设计语言与交互体验的极致轻量级文本/代码编辑器，基于 **Pure Rust (Edition 2024) + GPUI 0.2** 构建。

### 1.2 核心技术栈（来自 `Cargo.toml`）

| 依赖 Crate | 版本 | 用途 |
| :--- | :--- | :--- |
| `gpui` | `0.2` | 跨平台 GPU 加速 UI 框架与窗口/事件/字体系统 |
| `ropey` | `1.6` | Rope 数据结构，用于大文本切片、行索引与编辑 |
| `anyhow` | `1.0` | 通用错误处理类型 |
| `rfd` | `0.18.0` | 原生系统文件/文件夹打开与保存对话框 |
| `walkdir` | `2.5.0` | 工作区目录递归扫描（用于 `FileFinder`） |
| `serde` / `serde_json` | `1.0` | 主题与编辑器配置的 JSON 序列化与反序列化 |
| `raw-window-handle` | `0.6` | 获取底层窗口句柄以实现 Windows 原生窗口拖拽与控制 |
| `regex` | `1` | 查找与替换中的正则表达式匹配支持 |
| `alacritty_terminal` | `0.26` | Zed 同源跨平台 ConPTY/Unix PTY 与 VT/ANSI 终端状态机内核 |
| `pulldown-cmark` | `0.12` | 纯 Rust GFM Markdown 解析器（支持表格、删除线、任务列表） |

### 1.3 架构约束与非目标
- **轻量与秒开优先**：保持直接依赖精简，避免引入重量级运行时、内置浏览器内核或复杂的插件沙箱。
- **零 AI 膨胀 / 零重量级 LSP 消耗**：专注于高响应的本地文件浏览、文本编辑、轻量词法着色与内嵌系统 Shell。
- **跨平台可构建**：需保证在 Windows (`x86_64-pc-windows-msvc`)、macOS (`aarch64-apple-darwin` / `x86_64-apple-darwin`) 与 Linux (`x86_64-unknown-linux-gnu`) 三端编译与通过 CI 检查。
- **Release 体积与性能约束**：在 `Cargo.toml` 中启用 `opt-level = 3`、`lto = "thin"`、`codegen-units = 1`、`panic = "abort"` 与 `strip = true`。

---

## 2. 整体分层架构

当前项目采用以 `EditorView` 为核心状态协调者的 5 层架构：

```mermaid
flowchart TD
    L1["1. 入口与窗口宿主层 (main.rs / lib.rs / platform::window_controls)"]
    L2["2. 根视图与状态协调层 (ui::editor_view / editor_commands / editor_input)"]
    L3["3. 解耦 UI 组件与浮层 (ui::*，通过 UiAction* 纯回调与宿主通信)"]
    L4["4. 核心领域引擎 (core::buffer / syntax / sidebar / git 与 terminal::session / ansi)"]
    L5["5. 配置、主题与 OS 边界层 (config::settings / ui::theme / Win32 FFI / rfd / Command)"]

    L1 --> L2
    L2 --> L3
    L2 --> L4
    L3 --> L4
    L2 --> L5
    L3 --> L5
    L4 --> L5
```

- **入口与窗口宿主层**：`main.rs` 解析 CLI 参数并初始化 GPUI `Application`、无边框窗口与 `on_window_should_close`；`lib.rs` 统一导出纯逻辑与视图模块供桌面端与 `tests/` 复用；`platform::window_controls` 封装跨平台窗口控制。
- **根视图与状态协调层**：按职责拆分为 `editor_view.rs`（结构体状态与组合渲染）、`editor_commands.rs`（文件对话框、标签页、查找替换与剪贴板命令）、`editor_input.rs`（鼠标/键盘路由与 `EntityInputHandler` IME 输入）。
- **解耦 UI 组件与浮层**：`TitleBar`、`TabBar`、`BreadcrumbBar`、`SidebarView`、`TerminalDock`、`StatusBar`、`FindState`、`FileFinder`、`SettingsModal`、`ConfirmModal` 全部通过 `src/ui/mod.rs` 中的 `UiAction` / `UiAction1` / `UiAction2` / `UiMouseAction` 回调结构体与宿主解耦，不再反向持有 `Context<EditorView>`。
- **核心领域引擎**：由 `core::{buffer, syntax, sidebar, git}` 与 `terminal::{session, ansi}` 组成，提供纯内存/无窗口可测的文本编辑、行级词法高亮缓存、增量目录树、Git 分支探测、ANSI 解析缓存与非阻塞 Shell 会话管理。
- **配置、主题与 OS 边界层**：负责 `settings.json` 读写（`#[serde(default)]` 向后兼容）、含独立 `SyntaxColors` 的 4 套主题、`rfd` 异步对话框、Win32 FFI 与子进程/文件系统交互。

---

## 3. 目录结构与模块职责矩阵

### 3.1 仓库目录概览

| 路径 | 所属层级 | 核心职责 |
| :--- | :--- | :--- |
| `src/main.rs` | 入口层 | 精简二进制入口：解析 CLI `StartupArgs`，启动 GPUI `Application` 与主窗口并注册 `on_window_should_close` |
| `src/lib.rs` | 库导出层 | 统一暴露 `core`、`config`、`platform`、`terminal`、`ui` 与 `StartupArgs`/`parse_startup_args` |
| `src/core/buffer.rs` | 核心引擎 | `TextBuffer`（Rope 编辑、UTF-8/UTF-16 索引、`revision` 脏状态、原子保存、查找替换与单元测试） |
| `src/core/syntax.rs` | 核心引擎 | 单行词法扫描 `highlight_line`、行内容哈希缓存 `HighlightCache` 与主题化 `token_color` |
| `src/core/sidebar.rs` | 核心引擎 | 项目目录树 `Sidebar`、`FileNode`，支持增量 `toggle_expand`、`.gitignore` 过滤与滚动夹紧 |
| `src/core/git.rs` | 核心引擎 | 向上遍历 `.git/HEAD`（含 worktree gitfile 与 detached HEAD）检测当前分支 |
| `src/core/logging.rs` | 核心引擎 | 零依赖轻量结构化日志工具（`LogLevel`、`format_log_line`、`info`/`warn`/`error`） |
| `src/core/markdown.rs` | 核心引擎 | GFM Markdown 解析器（`parse_markdown`）与按 `(tab_id, revision)` 缓存的 `MarkdownCache` |
| `src/terminal/session.rs` | 终端引擎 | 基于 `alacritty_terminal` 0.26 的真实 PTY `SystemTerminal`、选区提取与 `TerminalNotifier` 事件唤醒 |
| `src/terminal/input.rs` | 终端引擎 | GPUI 按键与 Bracketed Paste 编码为标准 VT/xterm 控制序列（支持 Application Cursor 与功能键） |
| `src/terminal/ansi.rs` | 终端引擎 | ANSI SGR 辅助解析与剥离工具 |
| `src/config/settings.rs` | 配置层 | `AppConfig` 与 `EditorSettings`（默认 `ZedDark` 主题、`markdown_split_ratio` 与向后兼容反序列化） |
| `src/platform/window_controls.rs` | 平台边界 | Win32 / macOS / Linux 原生窗口控制、三端 `UI_FONT_FAMILY` 与外部安全 URL 浏览器拉起 |
| `src/ui/mod.rs` | UI 基础 | UI 子模块声明与共享回调别名（`UiAction` / `UiAction1` / `UiAction2` / `UiMouseAction`） |
| `src/ui/theme.rs` | UI 主题 | 四套 `ThemeMode`（`ZedDark`/`ZedLight`/`OneDark`/`Nord`）、`SyntaxColors` 与终端 16 色 `TerminalColors` 色板 |
| `src/ui/icons.rs` | UI 图标 | 零外部依赖的内嵌单色矢量 SVG 图标集（`EmbeddedAssets` 实现 `gpui::AssetSource`）与语义化文件类型图标映射 |
| `src/ui/scrollbar.rs` | UI 基础 | 极简垂直滚动条滑块计算与绘制组件（供编辑器、侧边栏与 Markdown 预览复用） |
| `src/ui/editor_view.rs` | 根视图层 | `EditorView` 状态字段、初始化、回调组装、Markdown 分栏调度与 `Render` 布局 |
| `src/ui/editor_commands.rs` | 根视图层 | 标签页生命周期、未保存退出保护、Markdown 模式切换、终端最大化与异步文件查找命令 |
| `src/ui/editor_input.rs` | 根视图层 | 鼠标选区/分栏与面板拖拽、键盘路由（含 PTY 原始按键直通）与 `EntityInputHandler` IME 对接 |
| `src/ui/code_canvas.rs` | UI 组件 | GPUI 自定义 `Element` `CodeCanvas` 与 `CodeLayoutState`，结合 `HighlightCache` 绘制代码行与选区/光标 |
| `src/ui/markdown_preview.rs` | UI 组件 | 纯原生 GPUI GFM 渲染器（标题、表格、任务列表、代码高亮块、链接跳转与按比例滚动同步） |
| `src/ui/terminal_canvas.rs` | UI 组件 | GPUI 自定义 `Element` `TerminalCanvas`，按 `alacritty_terminal::Term` 网格渲染 16/256/RGB 色彩、选区与光标 |
| `src/ui/title_bar.rs` / `tab_bar.rs` / `breadcrumb.rs` | UI 组件 | 32px 极简顶栏、无缝标签栏（右侧集成 Markdown 三态/查找/行号工具栏）与 22px 无边框面包屑 |
| `src/ui/sidebar_view.rs` / `terminal_dock.rs` / `status_bar.rs` | UI 组件 | 侧边栏资源管理器（SVG 文件图标）、支持底部/右侧停靠切换与最大化的多标签终端 Dock、24px 底部状态栏 |
| `src/ui/find_replace.rs` / `file_finder.rs` / `settings_modal.rs` / `confirm_modal.rs` | UI 浮层 | 查找替换条、后台异步扫描+模糊打分排序 `FileFinder`、分组卡片设置弹窗与未保存确认弹窗（纯回调解耦） |
| `.github/workflows/` | CI/CD | `ci.yml`（三端 check/test/clippy/fmt）与 `release.yml`（tag 正式发布与 `main` `dev-latest` 预发布） |
| `scripts/` 与 `package/windows/` | 打包脚本 | `package-windows.ps1` / `package-macos.sh` / `package-linux.sh` 与 Inno Setup 安装包配置 |
| `tests/core_integration.rs` | 集成测试 | 纯内存/临时目录跨模块集成测试（缓存、主题、目录增量展开、模糊搜索、ANSI、Shell 转义、Git、配置兼容） |

### 3.2 模块依赖关系（单向无环解耦）

```mermaid
flowchart LR
    main["main.rs"] --> lib["lib.rs"]
    lib --> ev["ui::editor_view / commands / input"]

    ev --> core["core::{buffer, syntax, sidebar, git}"]
    ev --> term["terminal::{session, ansi}"]
    ev --> cfg["config::settings"]
    ev --> plat["platform::window_controls"]
    ev --> canvas["ui::code_canvas"]
    ev --> widgets["ui::{title_bar, tab_bar, breadcrumb, sidebar_view, terminal_dock, status_bar, find_replace, file_finder, settings_modal, confirm_modal}"]

    widgets -->|"UiAction* 回调（无反向依赖）"| ev
    widgets --> icons["ui::{icons, scrollbar}"]
    icons --> theme["ui::theme"]
    canvas --> core
    canvas --> theme
    core --> theme
    term --> cfg
    cfg --> theme
    widgets --> theme
```

---

## 4. 核心子系统设计

### 4.1 文本缓冲区（`src/core/buffer.rs`）
- **底层存储**：基于 `ropey::Rope` 存储文本，支持大文件下的局部修改与按行查询（`line`、`line_to_char`、`char_to_line`）。
- **坐标与选区模型**：
  - `Position { row, col }` 表示 0 基行列位置。
  - `Selection { anchor, head }` 使用字符索引（char index）表示选区起止，支持反向拖选（`range()` 自动取 `min..max`）。
- **历史栈（Undo/Redo）**：
  - 使用 `VecDeque<HistoryEntry>`（上限 `120` 步），基于 `revision` 与 `saved_revision` 精确判断 `is_dirty()`（撤销回保存点自动恢复未修改态），并支持 500ms 同类单字符输入/退格合并与空操作去重。
- **文件与元信息**：
  - `open_file` 先读取字节并显式校验 UTF-8；`save_file` 采用同目录临时文件 + `sync_all` + `rename` 原子替换并同步 `saved_revision`。
  - `language()` 根据文件后缀（`.rs`、`.toml`、`.md`、`.json`、`.py`、`.js/.jsx`、`.ts/.tsx`、`.html`、`.css`、`.sh/.bash`、`.c/.h`、`.cpp/.hpp`）返回语言名称，无文件路径的未命名缓冲区默认为 `"Rust"`。
  - `line_ending()` 检查第 0 行末尾是否为 `\r\n` 返回 `"CRLF"` 或 `"LF"`。
  - `find_matches_with_options()` 支持大小写敏感、全词匹配与正则表达式查找，并配套 `replace_range_match` / `replace_all_matches`。

### 4.2 词法语法高亮与行级缓存（`src/core/syntax.rs`、`src/ui/theme.rs`）
- **工作方式**：纯函数 `highlight_line(line: &str, lang: &str) -> Vec<SyntaxToken>`，按单行无状态扫描，并由 `HighlightCache::get_or_highlight` 按行内容哈希与语言缓存分词结果（上限 `1024` 条），避免每帧重复扫描未修改行。
- **Token 分类（`TokenType`）**：`Default`、`Keyword`、`Type`（首字母大写的标识符）、`Function`（后跟 `(` 的标识符）、`StringLiteral`、`NumberLiteral`、`Comment`（`//` 或针对 Python/TOML/Shell 的 `#`）、`Operator`。
- **主题化配色映射**：`Theme` 结构体新增独立 `SyntaxColors` (`theme.syntax`)，`token_color(token_type, theme)` 直接读取当前主题的语法色板，使 `ZedLight`、`ZedDark`、`OneDark`、`Nord` 拥有各自差异化的语法高亮配色。

### 4.3 UI 布局与渲染管线（`src/ui/`）
- **顶层视觉结构（Zed 原生工作区骨架）**：
  - 根容器为纵向 `flex_col`，自上而下分为三段：
    1. **顶部通栏 `TitleBar`**（`title_bar.rs`，32px）：左侧为项目选择器与 Git 分支标识；中间为纯拖拽区域；右侧为 Quick Open 搜索、设置图标与窗口控制按钮（macOS 保留左侧交通灯安全边距）。
    2. **中间工作区（`flex_1` 水平 `flex_row`）**：
       - 左侧为全高 `SidebarView`（32px `PROJECT` 表头、矢量 SVG 文件图标、层级缩进引导线与当前激活文件高亮）与 1px `cursor_col_resize` 拖拽分隔条。
       - 右侧主工作区纵向堆叠：
         1. `TabBar`（`tab_bar.rs`，32px）：与编辑区无缝衔接的 Zed 风格标签页（SVG 文件图标、hover 显隐关闭按钮与脏点切换），右侧集成 Markdown 三态视图切换（源码 / 分栏 / 预览）、查找与行号开关。
         2. `BreadcrumbBar`（`breadcrumb.rs`，22px）：无底边轻量化相对路径面包屑。
         3. `EditorPane`（`flex_1`）：支持纯代码区（`CodeCanvas`）、左右分栏实时 Markdown 预览（带可拖拽比例分隔线与比例联动滚动）及纯预览模式（`MarkdownPreview`）。
         4. `TerminalResizer` 与 `TerminalDock`（`terminal_dock.rs` + `terminal_canvas.rs`）：真实 PTY + `alacritty_terminal` 网格终端，支持 6px 拖拽热区自由调整尺寸、底部/右侧停靠位置一键切换、多终端 Tab、最大化展开/还原、鼠标单元格拖选与右键复制粘贴。
    3. **底部通栏 `StatusBar`**（`status_bar.rs`，24px）：左下角统一收纳侧边栏/终端 Dock 开关、修改态提示与状态 Toast；右侧为行列号/选区字数、语言、缩进空格数、编码与行尾序列。
  - 最外层通过 `modal_overlay` / `confirm_overlay` 条件叠加异步扫描的 `FileFinder`（`file_finder.rs`）、分组卡片布局与色块预览的 `SettingsModal`（`settings_modal.rs`）或 `ConfirmModal`（`confirm_modal.rs`）。
- **原生窗口控制（`src/platform/window_controls.rs`）**：Windows 下通过 `raw-window-handle` 提取 `HWND`，调用 `user32` 的 `ShowWindowAsync`、`IsZoomed`、`ReleaseCapture`、`SendMessageW(..., WM_NCLBUTTONDOWN, HTCAPTION, ...)` 实现平滑无边框拖拽与最大化；非 Windows 平台回退至 GPUI 内置窗口方法。

### 4.4 键盘事件路由与 7 级焦点分层
`EditorView::handle_key_down`（位于 `src/ui/editor_input.rs`）采用自顶向下的截获链，根据弹窗与焦点状态决定按键归属：

```mermaid
flowchart TD
    K["KeyDownEvent 进入 EditorView::handle_key_down"] --> F0{"0. pending_close.is_some() ?"}
    F0 -->|"是"| H0["仅响应 Enter (确认保存) / Esc (取消), 屏蔽其余输入"]
    F0 -->|"否"| F1{"1. file_finder.is_open ?"}
    F1 -->|"是"| H1["拦截 Esc / Up / Down / Enter / Backspace / 文本输入"]
    F1 -->|"否"| F2{"2. show_settings ?"}
    F2 -->|"是"| H2["若字体下拉打开: 过滤/上下滚动; 否则仅响应 Esc 关闭"]
    F2 -->|"否"| F3{"3. find_state.is_open 且 find_focused 且非终端焦点 ?"}
    F3 -->|"是"| H3["拦截 Esc / Ctrl+F / Enter(Shift+Enter) / Backspace / 搜索词输入"]
    F3 -->|"否"| F4{"4. show_terminal 且 terminal_focused ?"}
    F4 -->|"是"| H4["处理终端 Ctrl+Shift+C 与 Ctrl 组合键 (C/L/U/A/E/V/T/W/P/,/B/`) 及终端行编辑"]
    F4 -->|"否"| F5{"5. 全局 Ctrl / Cmd 快捷键 ?"}
    F5 -->|"匹配"| H5["文件/标签/撤销重做/剪贴板/全选/复制行/注释/弹窗切换/退出"]
    F5 -->|"未匹配"| H6["6. 编辑器正文命令/导航按键; 普通字符放行至 EntityInputHandler (支持 IME)"]
```

### 4.5 内嵌真实 PTY 终端与 `alacritty_terminal` 网格引擎（`src/terminal/`）
`SystemTerminal` 基于 Zed 同源的 `alacritty_terminal`（Windows ConPTY / Unix PTY）驱动真实交互式 Shell（`pwsh`、`powershell`、`cmd`、`bash`、`zsh`、`fish`），由 `EventLoop` 与 `Term<TermEventProxy>` 维护单元格网格、选区与滚动缓冲，并采用 `TerminalNotifier` 异步事件唤醒替代固定定时轮询：

```mermaid
sequenceDiagram
    participant UI as EditorView / TerminalCanvas
    participant Term as SystemTerminal (alacritty_terminal::Term)
    participant Loop as "EventLoop 后台线程"
    participant PTY as "ConPTY / Unix PTY Shell"

    UI->>Term: new() / write_bytes(encode_key_event)
    Term->>Loop: EventLoopSender::send(Msg::Input / Resize / Shutdown)
    Loop->>PTY: 写入原始按键/VT序列/IME文本
    PTY-->>Loop: 输出原生 ANSI / VT 字节流
    Loop->>Term: parser.advance(&mut Term) + Event::PtyWrite 应答查询
    Loop->>UI: Event::Wakeup -> TerminalNotifier::notify()
    UI->>Term: poll_output() 刷新并绘制 renderable_content() 网格
```

- **全按键直通与查询应答**：`TermEventProxy` 将 `Event::PtyWrite` 直接反馈给 `EventLoopSender`（保障 PSReadLine `\x1b[6n` 等状态查询即时响应），`terminal/input.rs` 将方向键（支持 `APP_CURSOR`）、`Tab` 补全、`Escape`、`Ctrl+A..Z`、`Alt+Key`、`F1..F12` 与 Bracketed Paste 序列直通 PTY。
- **网格渲染、自由缩放与停靠切换**：`TerminalCanvas` 自动测量等宽字体单元格尺寸并同步 `Msg::Resize`，支持 ANSI 16/256/TrueColor、多种光标形态、双/三击选词选行、`Ctrl+Shift+C`/`Ctrl+Shift+V`（macOS 支持 `Cmd+C`/`Cmd+V`）与右键复制粘贴，并支持底部与右侧停靠自由切换与 6px 热区拖拽拉伸。
- **生命周期与非阻塞退出**：启动探测使用纯内存 `find_executable_in_path` 扫描 `PATH`；`Drop` 与 `kill_session` 通过 `Msg::Shutdown` 非阻塞结束事件循环与子进程。

### 4.6 配置与主题系统（`src/config/settings.rs`、`src/ui/theme.rs`）
- **配置持久化**：`AppConfig` 与 `EditorSettings` 均启用结构体级 `#[serde(default)]`，缺省字段与旧版配置均可无损兼容升级；`resolve_config_path_for` 按操作系统分别解析至 Windows（`%APPDATA%\bmvp-text\settings.json` / `%USERPROFILE%\.bmvp-text\settings.json`）、macOS（`~/Library/Application Support/bmvp-text/settings.json`）与 Linux（`$XDG_CONFIG_HOME/bmvp-text/settings.json` / `~/.config/bmvp-text/settings.json`），并通过临时文件原子替换写盘与显式错误返回。
- **主题系统**：内置 `ZedLight`、`ZedDark`、`OneDark`、`Nord` 四套 `ThemeMode`，每套均定义背景层级、边框、文字、状态色与独立的 `SyntaxColors` 语法高亮色板。

---

## 5. 构建、测试与 CI/CD 发布架构

- **持续集成（`.github/workflows/ci.yml`）**：
  - 触发条件：`push` 到 `main`/`develop`，或针对 `main` 的 `pull_request`。
  - 跨平台矩阵：`windows-latest`、`ubuntu-22.04`（安装 Vulkan/Wayland/X11/GTK3/FreeType 等 GPUI 系统依赖）、`macos-latest`。
  - 门禁命令：`cargo check --all-targets`、`cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings` 与 `cargo fmt --all -- --check`。
- **持续交付（`.github/workflows/release.yml`）**：
  - 触发条件：推送 `v*` 标签（正式 Release）、`main` 分支 CI 成功后触发 `workflow_run`（更新滚动 `dev-latest` Pre-release）或手动 `workflow_dispatch`。
  - 统一打包：CI 统一调用 `scripts/package-windows.ps1`、`scripts/package-macos.sh`、`scripts/package-linux.sh`（支持 `-SkipBuild` / `SKIP_BUILD=1`），消除 CI 与本地脚本漂移，生成 Windows `.zip`（本地支持 `-BuildInstaller` 编译含 PATH 注册的 Inno Setup 安装向导）、macOS `.dmg`/`.tar.gz` 与 Linux `.tar.gz`/`.deb`。
- **本地打包脚本（`scripts/`）**：提供 `package-windows.ps1`、`package-macos.sh`、`package-linux.sh`。

---

## 6. 已落地模块化目录结构

经过 P2 与 P3 迭代重构，`src/editor.rs` 的单文件膨胀、组件耦合及跨平台工程短板已全面修复，当前目录结构如下：

```text
src/
├── main.rs                    # 命令行参数解析（StartupArgs）、GPUI 应用引导与窗口创建（含 macOS 交通灯位置）
├── lib.rs                     # 导出 core / config / platform / terminal / ui 供应用与 tests/ 调用
├── core/
│   ├── mod.rs
│   ├── buffer.rs              # TextBuffer（UTF-8/CRLF 安全、增量 Undo/Redo、原子保存、查找替换）
│   ├── syntax.rs              # 无状态词法扫描器与按行 HighlightCache 缓存
│   ├── sidebar.rs             # 项目目录树增量展开/折叠模型与 .gitignore 过滤
│   ├── git.rs                 # .git/HEAD（含 worktree 与 detached HEAD）分支探测
│   ├── markdown.rs            # GFM Markdown 解析器与 MarkdownCache
│   └── logging.rs             # 轻量结构化日志输出（info / warn / error）
├── terminal/
│   ├── mod.rs
│   ├── session.rs             # 基于 portable-pty + vt100 的真实 PTY 会话与事件唤醒
│   ├── input.rs               # 按键与 Bracketed Paste 编码为 VT/xterm 序列
│   └── ansi.rs                # ANSI SGR 辅助解析与剥离工具
├── config/
│   ├── mod.rs
│   └── settings.rs            # 配置读写与 #[serde(default)] 向后兼容反序列化
├── platform/
│   ├── mod.rs
│   └── window_controls.rs     # Win32 / 非 Windows 原生窗口控制、UI_FONT_FAMILY 与安全外部 URL 跳转
└── ui/
    ├── mod.rs                 # UI 子模块与共享回调类型别名（UiAction* / UiMouseAction）
    ├── editor_view.rs         # EditorView 状态字段、初始化、回调组装与 Render 布局
    ├── editor_commands.rs     # 标签页、文件对话框、Markdown 模式切换、查找替换与剪贴板命令
    ├── editor_input.rs        # 鼠标选区/分栏拖拽、键盘路由（含 PTY 直通）与 IME
    ├── code_canvas.rs         # GPUI 自定义画布（精确命中、光标、选区与 HighlightCache 绘制）
    ├── markdown_preview.rs    # 纯原生 GPUI Markdown 预览（三态模式、GFM 渲染与滚动联动）
    ├── terminal_canvas.rs     # GPUI 自定义终端网格画布（vt100::Screen、16/256/RGB、选区与光标）
    ├── title_bar.rs           # 32px 极简顶部栏与窗口控制条
    ├── tab_bar.rs             # 32px 无缝标签页栏与右侧工具栏
    ├── breadcrumb.rs          # 22px 无边框相对路径面包屑
    ├── terminal_dock.rs       # 底部多终端停靠栏（支持最大化展开/还原、选区与右键复制粘贴）
    ├── sidebar_view.rs        # 项目树侧边栏视图
    ├── file_finder.rs         # 快速文件查找弹窗（后台异步扫描 + fuzzy_score 排序）
    ├── find_replace.rs        # 查找替换浮层
    ├── settings_modal.rs      # 偏好设置弹窗（含 zsh/fish 选项与字体搜索）
    ├── confirm_modal.rs       # 未保存更改退出/关闭确认弹窗
    ├── status_bar.rs          # 底部状态栏
    └── theme.rs               # 含独立 SyntaxColors 语法色板的四套主题定义
tests/
└── core_integration.rs        # 跨模块纯内存/临时目录集成测试
```

**已落地的解耦通信原则**：
- UI 子组件不持有 `Context<EditorView>`，而是通过 `UiAction` / `UiAction1` / `UiAction2` / `UiMouseAction` 回调结构体向 `EditorView` 发送用户意图，并由 `EditorView` 在 `cb0`/`cb1`/`cb2` 中统一调度。
- 后台线程/异步任务不捕获瞬态数组下标（如 `active_tab`、`active_terminal`），而是绑定稳定 ID（如 `tab_id`、`scan_generation`）。
