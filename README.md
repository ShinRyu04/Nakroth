![Nakroth — Abyssal AI Command IDE](docs/screenshots/banner.jpg)

# Nakroth

**English** · [Bahasa Indonesia](#bahasa-indonesia) · [中文 (Mandarin)](#中文-mandarin) · [Website](https://shinryu04.github.io/Nakroth/) · [Download Latest (`v1.1.6`)](https://github.com/ShinRyu04/Nakroth/releases/latest) · [Contribute](CONTRIBUTING.md) · [Issues](https://github.com/ShinRyu04/Nakroth/issues)

**Abyssal AI Command IDE & Multi-Agent Cockpit — built 100% from scratch in Pure Rust and GPUI. Open source under GNU AGPL-3.0.**

[![Latest Release](https://img.shields.io/github/v/release/ShinRyu04/Nakroth?display_name=tag&label=release&color=DC2626)](https://github.com/ShinRyu04/Nakroth/releases/latest)
[![License: AGPL v3](https://img.shields.io/badge/license-AGPL--3.0-DC2626)](LICENSE)
![Engine](https://img.shields.io/badge/engine-Pure%20Rust%20%2B%20GPUI%20(120%20FPS)-991B1B)
![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-18181B)
![Locales](https://img.shields.io/badge/i18n-EN%20%7C%20ID%20%7C%20%E4%B8%AD%E6%96%87%20%7C%20VI%20%7C%20TH%20%7C%20JA-27272A)
[![Contributions Welcome](https://img.shields.io/badge/PRs-welcome-10B981)](CONTRIBUTING.md)

<p align="center">
  <img src="docs/screenshots/nakroth-modes.webp?v=2" width="880" alt="Nakroth switching seamlessly across its four native Rust GPUI modes: Editor (Ctrl+1), Fleet (Ctrl+2), Chat (Ctrl+3), and Creator (Ctrl+4)" />
</p>

<p align="center">
  <sub>Four native Rust GPUI workspaces (<code>Ctrl+1</code> .. <code>Ctrl+4</code>) running in one binary at 120 FPS — 2.6 MB baseline smoke RAM.</sub>
</p>

---

<p align="center">
  <img src="docs/screenshots/nakroth-fleet.webp?v=2" width="880" alt="Multi-Agent Fleet Fan-Out: one prompt dispatched to Claude Code, Google Antigravity (agy), and OpenCode in parallel isolated Git worktrees with live File-Collision Radar and native OS AI Toast notification" />
</p>

<p align="center">
  <sub>Multi-Agent Fleet workflow illustration: dispatch one prompt to parallel CLI agents on isolated Git worktrees, watch live diffs with 0-conflict File-Collision Radar, merge cleanly, and get notified via native OS Toast + embedded voice chime.</sub>
</p>

---

Nakroth connects natively to every AI coding CLI you already use (**Claude Code**, **Google Antigravity (`agy`)**, **Oh My Pi (`omp`)**, **OpenCode**, **Codex CLI**, **Gemini CLI**, **Pi**, **GitHub Copilot**, and **BYOK API / Ollama**) via persistent bidirectional workers — inside a single fast native binary with **zero Electron or Chromium overhead**.

## What's New in `v1.1.6`

- **Universal Computer Use for ALL AI Agents**: Real PNG desktop & window screenshots with automatic downscale-to-native coordinate rescaling, 16 native BYOK OpenAI vision tools with live PNG feedback, enforced `confirm_destructive` (Guarded) safety mode, foreground & matched-title `blocked_apps` checks, human mouse-override drift guard, global `Shift+Esc` / double-`Esc` emergency kill switch, and multithreaded HTTP bridge (`Expect: 100-continue`, JSON object/string args).
- **Clean-Room Worktree Fleet (`Ctrl+2`) & Chat Mode (`Ctrl+3`) Overhaul**: Real isolated Git worktrees, read-only Conflict Radar (`git merge-tree --write-tree`), structured Captain `<fleet_proposal>` approval cards, independent per-task PTYs, all-CLI + BYOK HTTP Fleet worker fallback, persisted Chat threads with rich Markdown Artifact Preview, collapsible Editor Threads drawer, `Ctrl+F` match highlights, and Shadow Checkpoints with 1-click `↺ Rewind` & `↷ Undo Rewind`.
- **Live LSP, Real DAP Debugger & Live MCP Runtime**: Auto-start LSP servers on file open with hover & edit sync, real DAP adapter discovery (`codelldb` / `lldb-dap` / `debugpy-adapter` / `dlv`) with live Call Stack & Variables, live BYOK `mcp_list_tools` / `mcp_call`, ACP `.mcp.json` forwarding, real `nakroth mcp-stdio` JSON-RPC 2.0 server, and `SKILL.md` injection respecting `disabled_skills`.
- **Pro Editor, Git, Remote & Real Power Studios**: Independent Split Editor scrolling/minimap, atomic Multi-Cursor editing, custom `keymap.json` chords, all 17 Command Palette commands active, Git Branches/Stash/Diff-aware AI Commit/Scrollable Graph, interactive WSL2 & SSH PTY shells, Collab Room OT sync, live FPS statusbar, Output channel switcher, Vim Visual range/word-back/macros (`@<reg>`), Creator Mode full-token AI Labs, and real backends across all Power Studios.

---

## Four Workspaces, One Binary

Code, orchestrate parallel agents, think in fullscreen chat, or forge themes, icons, diagrams, visual Studio flows, schemas, and docs — switch seamlessly (`Ctrl+1` .. `Ctrl+4`) without losing state.

<table>
<tr>
<td width="50%" valign="top">
<h3>1. Editor Mode (<code>Ctrl+1</code>)</h3>
<p>120 FPS Tree-sitter editor (24+ languages), GPU minimap, LSP &amp; DAP stdio clients, inline Git hunk review, Pro VT100 ConPTY terminal, Remote VPS/SSH auto-upload, and docked AI cockpit.</p>
<a href="docs/screenshots/editor.png"><img src="docs/screenshots/editor.png" alt="Nakroth Editor Mode with code, minimap, terminal, and AI panel" width="100%" /></a>
</td>
<td width="50%" valign="top">
<h3>2. Fleet Mode &amp; Multi-Agent Lanes (<code>Ctrl+2</code>)</h3>
<p>Fleet Classic Captain/Lead orchestration plus isolated Multi-Agent Session Lanes across Git worktrees, live File-Collision Radar, and 1-click Context Hand-off.</p>
<a href="docs/screenshots/fleet.png"><img src="docs/screenshots/fleet.png" alt="Nakroth Fleet Mode with parallel agents and formation graph" width="100%" /></a>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<h3>3. Chat Mode (<code>Ctrl+3</code>)</h3>
<p>Distraction-free fullscreen AI workspace with synced past CLI sessions, live streaming transcripts, SQLite cross-session Memory Bank, and floating workspace document cards.</p>
<a href="docs/screenshots/chat.png"><img src="docs/screenshots/chat.png" alt="Nakroth Chat Mode fullscreen AI workspace" width="100%" /></a>
</td>
<td width="50%" valign="top">
<h3>4. Creator Mode (<code>Ctrl+4</code>)</h3>
<p>All-in-one pure-Rust &amp; AI creative workbench (Full Identity Pack, Theme Forge, Icon &amp; Pack Lab, Brand &amp; Logo Kit, Diagram &amp; Flow → Studio UI Designer, API &amp; Schema Forge, README &amp; Docs, Git PR, Skill &amp; Rule Forge, Fleet Blueprint, and Vault) with permanent versioning, inline Diff preview, and 1-click Rollback.</p>
<a href="docs/screenshots/creator.png"><img src="docs/screenshots/creator.png" alt="Nakroth Creator Mode Full Identity Pack with Live Preview" width="100%" /></a>
</td>
</tr>
</table>

---

## Supported AI Agents & Providers

Bring your existing CLI subscriptions, local models, or custom BYOK endpoints — every active agent is automatically connected to Nakroth's MCP broker, universal `~/.agents/skills`, and Computer Use bridge.

| Agent / Provider | Transport | Highlights |
| --- | --- | --- |
| **Claude Code** (`claude`) | Persistent bidirectional `stream-json` | 0ms follow-up cold boot, `MCP_CONNECTION_NONBLOCKING=1`, thinking deltas, tool cards, token meter |
| **Google Antigravity** (`agy`) | Persistent ACP JSON-RPC 2.0 + `stream-json` | Warm prompt cache, live `session/set_model`, `Login via agy` terminal auth |
| **Oh My Pi (`omp`) & Pi (`pi`)** | Persistent `--mode rpc` | Live model switching, 1-click Windows NTFS junction repair, synced past sessions |
| **OpenCode** (`opencode`) | Persistent ACP + Structured JSON stream | Isolated OpenCode model matrix + optional per-agent API connection binding |
| **Codex CLI** (`codex`) | Structured `--json` stream | Reasoning steps, shell execution cards, session resume |
| **Gemini CLI · Copilot · Hermes · Qwen · Kimi · Grok · Goose · Aider · Cursor** | Auto-discovered CLI connectors | Canonical `PATH` detection, 1-click terminal login, isolated per-agent model lists |
| **BYOK Direct API & Ollama** | Native HTTP / SSE + Tool Calling | OpenAI, Anthropic, Gemini, DeepSeek, Z.ai, OpenRouter, Ollama, and custom endpoints (strictly separated from OpenCode) |

---

## Measured Footprint & Responsiveness

Measured on Windows 11 x64 (`v1.1.6` release build):

| Metric | Nakroth (`v1.1.6`) |
| --- | --- |
| **Baseline smoke RAM** (`--smoke-boot`) | `2.6 MB` |
| **Active IDE RAM** (Editor + Explorer + Terminal + AI Panel) | `~15–61 MB` |
| **Frame pacing target** | `120 FPS` native GPU (Direct3D 11 / Vulkan / Metal) |
| **Windows installer size** (`Nakroth-Setup-1.1.6-x64.exe`) | `31.99 MB` (includes CLI & remote server) |
| **Local slash commands** (`/status`, `/doctor`, `/cost`, `/context`, `/learn`) | `< 10 ms` (0 tokens spent) |
| **Windows Explorer Shell Registration** | `< 2 ms` native Win32 Registry FFI (0 UAC prompts) |
| **Persistent follow-up latency** (Claude / Antigravity `agy` Turn 2) | `~5.8 s` / `~6.6 s` first token (skips ~20s cold boot) |

---

## Built-in Native Viewers, Mobile Cockpit & Power Studios

Everything runs lazily on demand (0 MB until opened) inside native GPUI tabs:

- **Mobile Companion PWA**: 10-screen OLED mobile cockpit paired via ISO QR code + Custom VPS Relay (SSH `-R` / HTTPS reverse proxy) — zero API keys on phone.
- **Data & Binary**: SQLite Studio (read/write SQL bar), CSV/Parquet Grid, Hex/PE/ELF/WASM Inspector, ZIP Archive preview, GitHub-flavored Markdown/FluxDoc, Jupyter `.ipynb`.
- **DevOps & API**: REST/GraphQL/cURL Studio (`.http`), OpenAPI Explorer + mock server, Docker Cockpit, Remote VPS/SSH Explorer with `Ctrl+S` auto-upload, Port/Tunnel Manager, `.env` Vault & secret-leak guard.
- **Security & Quality**: SAST Auditor + CVSS triage, Dependency/License Auditor, CyberChef/JWT/Regex Lab, Local SQLite FTS5 Hybrid RAG, Git Commit Graph & Shadow Checkpoints with 1-click Rewind.
- **Extensions & Personalization**: Native VS Code `.vsix` Marketplace + crash-isolated Node Extension Host + Edge WebView2 bridge, custom background & acrylic glass, Icon Pack Mixer, Discord Rich Presence, 15-frame companion mascot + embedded 21/27 voice packs + OS Toast notifications, full **EN / ID / 中文 / VI / TH / JA** localization, and Vim modal editing.

---

## Download & Install (`v1.1.6`)

### One-Line Quick Install
- **Windows (PowerShell)**:
  ```powershell
  irm https://github.com/ShinRyu04/Nakroth/releases/latest/download/install.ps1 | iex
  ```
- **Linux / macOS (Shell)**:
  ```sh
  curl -fsSL https://github.com/ShinRyu04/Nakroth/releases/latest/download/install.sh | sh
  ```

### Direct Packages ([Releases](https://github.com/ShinRyu04/Nakroth/releases/latest))

| Platform | Package | Install / Run |
| --- | --- | --- |
| **Windows 10/11 (x64)** | `Nakroth-Setup-1.1.6-x64.exe` | Double-click installer (adds `nakroth` / `nk` CLI, Explorer menu & optional code file associations) |
| **Windows Portable (x64)** | `Nakroth-Windows-x64-Portable.zip` | Extract anywhere and run `nakroth.exe` |
| **Linux — Ubuntu / Debian** | `nakroth_1.1.6_amd64.deb` | `sudo apt install ./nakroth_1.1.6_amd64.deb` |
| **Linux — Fedora / openSUSE / RHEL** | `nakroth-1.1.6-1.x86_64.rpm` | `sudo dnf install ./nakroth-1.1.6-1.x86_64.rpm` |
| **Linux — Universal** | `Nakroth-1.1.6-x86_64.AppImage` | `chmod +x Nakroth-1.1.6-x86_64.AppImage && ./Nakroth-1.1.6-x86_64.AppImage` |
| **macOS (Apple Silicon M1–M4)** | `Nakroth-1.1.6-arm64.dmg` / `.pkg` | Drag to Applications (or run `.pkg`); unsigned first launch: `xattr -cr /Applications/Nakroth.app` |

Verify integrity using `SHA256SUMS.txt` and `latest.json` attached to every release.

---

## Build from Source

Requires [Rust (stable)](https://rustup.rs/) and Git:

```sh
git clone https://github.com/ShinRyu04/Nakroth.git
cd Nakroth
cargo test --release -j 2 --workspace
cargo build --release -j 2 -p nakroth
./target/release/nakroth
```

On Linux, install Vulkan/Wayland/X11 build libraries first — see [CONTRIBUTING.md](CONTRIBUTING.md) for the exact one-line `apt` command.

---

## Contributing (Open for Contributors)

**Nakroth is open for contributors!** Everyone is welcome to help build features, fix bugs, improve Linux/macOS parity, add translations, expand Creator Mode labs, and shape future updates together.

- Read [CONTRIBUTING.md](CONTRIBUTING.md) for the crate layout, build commands, and PR checklist.
- Open an [Issue](https://github.com/ShinRyu04/Nakroth/issues) to propose ideas or report bugs, or submit a Pull Request directly!

---

## Bahasa Indonesia

**Nakroth `v1.1.6`** adalah IDE AI-first dan kokpit multi-agen open-source (**GNU AGPL-3.0**) yang dibangun 100% murni dengan **Rust + GPUI** (tanpa Electron/Chromium) untuk Windows, Linux, dan macOS.

- **Computer Use Universal untuk Semua Agent AI**: Screenshot PNG asli + auto-scaling koordinat, 16 tool vision native BYOK OpenAI, mode Guarded (`confirm_destructive`), proteksi `blocked_apps` & override kursor manusia, serta kill-switch global `Shift+Esc` / double-`Esc`.
- **4 Mode Terpadu (`Ctrl+1`–`Ctrl+4`)**: **Editor** (Live LSP, DAP Debugger, Split Editor, Multi-Cursor, Keymap chord, Vim Visual/makro), **Fleet** (Git worktree terisolasi, Conflict Radar read-only, approval Captain, PTY independen per task, semua CLI + BYOK), **Chat** (persistensi sesi, Markdown Artifact Preview, Shadow Checkpoints & 1-klik Rewind), dan **Creator Mode** (16 lab kreatif AI full-token + versioning/rollback).
- **MCP Live Runtime, Git, Remote & Power Studios**: Tool BYOK `mcp_list_tools`/`mcp_call`, ACP `.mcp.json`, server `nakroth mcp-stdio`, Git Branches/Stash/Diff-aware AI Commit/Scrollable Graph, PTY interaktif WSL2/SSH, Collab Room OT sync, dan backend live di seluruh Power Studios.
- **6 Bahasa Penuh (`EN / ID / 中文 / VI / TH / JA`)** + notifikasi OS Toast AI + voice pack 21/27 embedded.
- **Unduh**: Ambil installer terbaru di [Releases](https://github.com/ShinRyu04/Nakroth/releases/latest).

---

## 中文 (Mandarin)

**Nakroth `v1.1.6`** 是一款基于 **GNU AGPL-3.0** 开源协议、使用 **纯 Rust + GPUI** 从零构建的原生 AI 指挥中心 IDE 与多智能体工作台（零 Electron / Chromium 占用），全面支持 Windows、Linux 和 macOS。

- **全智能体通用 Computer Use**：原生 PNG 截屏与坐标自动缩放、16 个 BYOK OpenAI 视觉工具、受保护破坏性操作拦截、防误触鼠标接管与全局 `Shift+Esc` 急停。
- **四大工作区模式 (`Ctrl+1`–`Ctrl+4`)**：**编辑器**（实时 LSP、DAP 调试器、独立分屏、多光标、自定义快捷键与 Vim 宏）、**舰队**（真实 Git Worktree、只读冲突雷达、任务级独立 PTY、全 CLI 与 BYOK 协同）、**对话**（会话持久化、Markdown 工件预览、影子检查点一键回滚）与 **创作中心**（全 Token 主题与 AI 实验室）。
- **实时 MCP 运行时、Git/SSH/WSL 与全栈工具链**：内置 `nakroth mcp-stdio`、Git 分支/暂存/提交图谱、WSL2/SSH 交互式 PTY 终端、协作室 OT 同步与全套 Power Studios 实时后端。
- **立即下载**：前往 [Releases](https://github.com/ShinRyu04/Nakroth/releases/latest) 获取最新版安装包。

---

## License

Nakroth is free software licensed under the **GNU Affero General Public License v3.0 (AGPL-3.0)**.  
Copyright © 2026 [ShinRyu04](https://github.com/ShinRyu04) and Nakroth Contributors. See [LICENSE](LICENSE) for full terms.
