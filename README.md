# bmvp-text

> 一个完全参考 **Zed** 页面设计语言与交互体验的极致轻量级代码编辑器。  
> 基于 **Pure Rust (Edition 2024) + GPUI 0.2** 构建，追求秒开、低内存占用与纯粹打字体验。  
> **零 AI 膨胀 · 零 WebView 内核 · 零重量级 LSP 消耗**，专注轻量高响应的代码编辑、原生 Markdown 预览与真 PTY 终端体验。

---

## ✨ 核心特性

- **Zed 原生极简质感**：默认 `Zed Dark` 深色外观（内置 `Zed Dark`、`One Dark`、`Zed Light`、`Nord` 四套主题色板与独立语法/终端配色），适配三端系统原生 UI 字体（Windows `Segoe UI`、macOS `.SystemUIFont`、Linux `sans-serif`）及全套内嵌矢量 SVG 文件与界面图标。
- **纯原生 GPUI Markdown 预览**：打开 `.md` / `.markdown` / `.mdx` / `.mkd` 文件支持 `源码 / 左右分栏 / 纯预览` 三态切换（`Ctrl/Cmd + Shift + V`），完整支持 GFM（标题、粗斜体/删除线/行内代码、表格对齐、任务列表、引用块、语法高亮代码块、安全系统浏览器链接跳转）、可拖拽分栏比例与源码比例联动滚动。
- **Zed 同源 `alacritty_terminal` 控制台**：基于 Windows ConPTY / Unix PTY 驱动真实交互式 Shell（`pwsh`、`powershell`、`cmd`、`bash`、`zsh`、`fish`），支持原始按键直通、原生 `Tab` 补全与 TUI 应用（如 `vim`、`fzf`）、视口自适应 `cols × rows`、1/2/3 击单元格/词/行选区、右键或快捷键复制粘贴，以及**底部 / 右侧停靠位置一键切换**、**Dock 最大化/还原**与 **6px 易抓拖拽拉伸**。
- **高响应纯内存核心**：`ropey` Rope 文本缓冲、按行哈希缓存词法着色（`HighlightCache`）、增量目录树折叠（`.gitignore` 过滤）、后台异步模糊文件搜索（`FileFinder`）、大小写/全词/正则查找替换、中文 IME 输入法光标定位与未保存关闭确认保护。

---

## 🎨 工作区布局设计

```text
┌────────────────────────────────────────────────────────────────────────────────────────┐
│ 📂 bmvp-text   ⎇ main                                                   🔍  ⚙  │ — □ ✕ │
├─────────────────┬──────────────────────────────────────────────────────────────────────┤
│ PROJECT   + ⟳ 📂│ [⟨⟩ main.rs ×] [✎ README.md  ●] [+]              [<>|◫|👁]  🔍  #    │
├─────────────────┼──────────────────────────────────────────────────────────────────────┤
│ ⌄ src           │ src › README.md                                                      │
│   ⟨⟩ main.rs    ├──────┬──────────────────────────┬────────────────────────────────────┤
│   ⟨⟩ core/      │    1 │ # bmvp-text              │ bmvp-text                          │
│   ⚙ Cargo.toml  │    2 │                          │ ────────────────────────────────── │
│   ✎ README.md   │    3 │ > Zed-style editor       │ │ Zed-style editor                 │
│                 ├──────┴──────────────────────────┴────────────────────────────────────┤
│                 │ [>_ pwsh 1 ×] [+]           bmvp-text   ■ 🗑 ⟳ ↗ ◨ ⌃ ✕               │
│                 │ PS D:\projects\bmvp-text> cargo test                                 │
│                 │     Finished `test` profile in 0.63s                                 │
├─────────────────┴──────────────────────────────────────────────────────────────────────┤
│ [◧] [>_]  ● Modified                  Ln 3, Col 19   Markdown   Spaces: 4   UTF-8   LF │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

1. **极简顶部栏（Title Bar，32px）**：
   - 左侧放置项目目录选择器与 Git 分支标识；中间为宽裕的无边框窗口拖拽区（双击最大化/还原）；右侧收纳 Quick Open 搜索、设置弹窗入口与原生窗口控制按钮（macOS 自动保留左侧交通灯安全边距）。
2. **全高项目侧边栏（Explorer Sidebar）**：
   - 32px `PROJECT` 表头与标签栏等高对齐，采用系统 UI 字体、矢量 SVG 文件类型图标、层级缩进引导线与当前打开文件高亮，支持鼠标滚轮与右侧 6px 隐形拖拽热区自由调整宽度（双击复位默认 `230px`）。
3. **Zed 风格无缝标签栏（Tab Bar，32px）**：
   - 激活标签底色与编辑区无缝衔接；非激活标签隐藏关闭按钮并在悬浮时显隐，存在未保存修改时显示琥珀色圆点并在悬浮时自动切换为关闭 `×`。
   - **右侧行内工具栏**：编辑 Markdown 文件时自动显示 `源码 / 分栏 / 预览` 三态切换按钮，旁侧集成文件查找与行号显示开关。
4. **轻量化面包屑栏（Breadcrumb Bar，22px）**：
   - 无底边设计融入编辑区背景，展示当前文件相对于工作区根目录的路径层级。
5. **双栏实时 Markdown 预览（Markdown Preview）**：
   - 支持各标签独立记忆 `Source` / `Split` / `Preview` 模式；分栏模式下提供 6px 拖拽分隔线调节左右比例（双击恢复 `0.5`，自动持久化）并随源码滚轮按比例联动滚动预览区。
6. **真 PTY 控制台 Dock（Terminal Dock）**：
   - 顶部工具栏支持多终端标签切换、`+` 新建、中断（`Ctrl+C`）、清屏、重启、打开外部系统终端、**底部 ↔ 右侧停靠位置切换**、**最大化展开 ↔ 还原**与关闭 Dock；底部模式支持上下自由拉伸，右侧模式支持左右自由拉伸，双击分隔线分别复位默认尺寸（高度 `240px` / 宽度 `420px`）。
7. **底部状态栏（Status Bar，24px）**：
   - 左下角统一收纳左侧项目面板与终端 Dock 开关、修改态提示与状态 Toast；右下角显示光标行列号、选区字数、语言名称、Tab 缩进空格数（点击循环 `2 / 4 / 8`）、`UTF-8` 编码与 `LF` / `CRLF` 换行符。

---

## ⌨️ 常用快捷键列表

| 快捷键（Windows/Linux · macOS 使用 `Cmd`） | 功能描述 |
| :--- | :--- |
| **Ctrl + P** | 打开全局快速文件查找弹窗（File Finder / Quick Open，支持模糊权重排序） |
| **Ctrl + F** / **Ctrl + H** | 打开/关闭文件内查找框或查找替换面板（支持大小写/全词/正则 `Aa`/`W`/`.*`） |
| **Ctrl + Shift + V** | 在 Markdown 文件编辑区切换源码 / 左右分栏实时预览（在终端中为粘贴） |
| **Ctrl + `** / **Ctrl + Shift + `** | 展开/收起终端 Dock / 新建终端标签 |
| **Ctrl + ,** | 打开偏好设置弹窗（切换主题、字体、字号、终端 Shell、Tab 宽度、行号等） |
| **Ctrl + B** | 展开/折叠左侧项目工程面板（Explorer） |
| **Ctrl + O** | 打开系统文件选择对话框 |
| **Ctrl + S** | 保存当前文件（原子写入；未命名文件弹出另存为对话框） |
| **Ctrl + N** / **Ctrl + W** | 新建 / 关闭编辑器标签页（存在未保存修改时弹窗确认） |
| **Ctrl + Shift + T** / **Ctrl + Shift + W** | 在终端获得焦点时新建 / 关闭当前终端标签 |
| **Ctrl + Shift + C** / **Ctrl + Shift + V** | 终端复制选区文本 / 粘贴至终端（macOS 支持 `Cmd + C` / `Cmd + V`；也支持 `Shift + Insert` 与鼠标右键复制/粘贴） |
| **Shift + PageUp** / **PageDown** | 终端获得焦点时向上/向下翻看滚动缓冲区历史 |
| **Ctrl + Z** / **Ctrl + Y** | 撤销 / 重做（也支持 `Ctrl + Shift + Z` 重做） |
| **Ctrl + C** / **X** / **V** | 编辑区复制、剪切、粘贴（终端中 `Ctrl + C` 直接向 PTY 发送 SIGINT `\x03`） |
| **Ctrl + A** / **Ctrl + D** / **Ctrl + /** | 全选当前文档 / 复制当前行 / 切换当前行注释 |
| **Ctrl + Q** | 退出应用（存在未保存标签时触发确认保护） |
| **Tab** | 插入设定宽度空格缩进（`Shift + Tab` 反缩进；终端中直通 Shell 原生补全） |
| **Esc** | 关闭浮层或查找框（在终端中直通 `\x1b` 给底层 TUI 程序） |

---

## 🏗️ 架构与文档

更多分层设计、模块职责与渲染/事件流转说明请参阅 [docs/architecture.md](docs/architecture.md) 与 [docs/optimization-roadmap.md](docs/optimization-roadmap.md)。

---

## 🚀 CI / CD 与多平台构建流程

本项目已配置基于 **GitHub Actions** 的全自动 CI/CD 与跨平台安装包构建流程：

### 1. 持续集成（CI: `.github/workflows/ci.yml`）
- **触发条件**：对 `main`、`develop` 分支的代码 Push 或 PR。
- **矩阵检查**：涵盖 Windows (`windows-latest`)、macOS (`macos-latest`)、Linux (`ubuntu-22.04`)。
- **执行内容**：`cargo check`、`cargo test`、`cargo clippy`、`cargo fmt`。

### 2. 持续交付与版本发布（CD: `.github/workflows/release.yml`）
- **触发条件**：
  - **正式版**：创建并推送版本 Tag（如 `git tag v0.4.1 && git push origin v0.4.1`）。
  - **自动滚动测试版**：推送至 `main` 分支且 `CI` 通过后，自动构建并更新 `dev-latest` Pre-release（支持在 Actions 中手动触发）。
- **自动化产物构建**：
  - **Windows (x86_64)**：构建便携版 `bmvp-text-windows-x64.zip` 与独立安装包。
  - **macOS (Apple Silicon & Intel)**：生成标准的 `.app` 应用程序包并打包为 `.dmg` 与 `.tar.gz`。
  - **Linux (x86_64)**：自动打包便携版 `.tar.gz` 以及 Debian/Ubuntu 标准 `.deb` 安装包。

### 3. 本地打包脚本

- **Windows 打包**：
  ```powershell
  .\scripts\package-windows.ps1
  ```
  产物位于 `dist/bmvp-text-windows-x64.zip`。若系统安装有 Inno Setup，将自动编译生成安装向导。

- **macOS 打包**：
  ```bash
  chmod +x ./scripts/package-macos.sh
  ./scripts/package-macos.sh aarch64-apple-darwin
  ```
  产物位于 `dist/bmvp-text-aarch64-apple-darwin.dmg`。

- **Linux 打包**：
  ```bash
  chmod +x ./scripts/package-linux.sh
  ./scripts/package-linux.sh
  ```
  产物位于 `dist/bmvp-text-linux-x64.tar.gz` 与 `dist/bmvp-text-linux-x64.deb`。

---

## 🛠️ 本地开发与构建

确保已安装 **Rust 1.88+** 工具链（项目使用 Edition `2024`）：

```bash
# 检查格式化
cargo fmt --all -- --check

# 检查编译与 Clippy 零警告门禁
cargo clippy --all-targets -- -D warnings

# 运行全部纯内存单元测试与集成测试
cargo test --all-targets

# 可选：手动运行真机 PTY 回显冒烟测试
cargo test test_live_pty_echo_smoke -- --ignored --nocapture

# 启动编辑器（支持直接传入目录或文件路径）
cargo run -- . README.md

# 构建高性能发布二进制
cargo build --release
```
