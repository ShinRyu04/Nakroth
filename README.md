![Nakroth — Abyssal AI Command IDE](docs/screenshots/banner.jpg)

# Nakroth

**English** · [Bahasa Indonesia](#bahasa-indonesia) · [中文 (Mandarin)](#中文-mandarin) · [Website](https://shinryu04.github.io/Nakroth/) · [Download Latest (`v1.1.12`)](https://github.com/ShinRyu04/Nakroth/releases/latest) · [Contribute](CONTRIBUTING.md) · [Issues](https://github.com/ShinRyu04/Nakroth/issues)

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
  <sub>Four native Rust GPUI workspaces (<code>Ctrl+1</code> .. <code>Ctrl+4</code>) running in one binary at 120 FPS — 2.3 MB baseline smoke RAM.</sub>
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

## What's New in `v1.1.12`

- **Agent context:** Codex, Claude, ACP, Pi, and OMP read model or session context limits where available; BYOK keeps limits per connection and model. Astra 6, 6.1, and 6.2 request a 1M Codex window unless a user override exists.
- **Agent continuity:** New CLI sessions receive more prior conversation and compact summaries, while provider sessions remain separate.
- **Codex and terminal:** Remove an unsupported Codex CLI flag, deliver fallback prompts through stdin, and correct targeted Caps Lock and Ctrl+Shift terminal input paths.
- **Validation:** Context parser and workspace tests passed locally; live provider limits and the reported ordinary typing issue still need interactive validation.

See the [v1.1.12 release notes](https://github.com/ShinRyu04/Nakroth/releases/tag/v1.1.12) for details and validation limits.

## What's New in `v1.1.10`

- **Fleet task continuity:** Follow-ups include the task conversation. Interrupted workers need review after restart, Conflict Radar checks the committed task branch before integration, and late events from stopped runs cannot change a newer worker's status. The Fleet layout stays the same.
- **Shared project todos:** Agents and BYOK chat can update `.nakroth/todos.md`; pending, in-progress, blocked, and completed states persist across refreshes. Chats running in isolated directories still write to the project board.
- **Terminal and dsh-TUI:** A single-canvas grid reduces seams between cells. Synchronized frames, scrollback, modified Enter, and TUI wheel input work more reliably. The live dsh-TUI session exposes its own **Choose model…** action.
- **Chat and reliability:** Edit tool cards show inline diff previews. The crash guard checks whether the process holding the running lock is still alive.

See the [v1.1.10 release notes](https://github.com/ShinRyu04/Nakroth/releases/tag/v1.1.10) for details and all seven platform packages.

## What's New in `v1.1.9`

CLI session continuity in Threads, dsh-TUI terminal input/rendering improvements, right-side AI chat fixes, close confirmation for unsaved tabs or running agents, searchable active shortcuts, and inline diff review notes with batch AI submission. See the [v1.1.9 release notes](https://github.com/ShinRyu04/Nakroth/releases/tag/v1.1.9) for details and verified packages.

## What's New in `v1.1.8`

- **AI Chat Copy, Cross-Block Drag-Select, Clean Typography & Inline Media**: Drag-select across messages and blocks (`Ctrl+C` / `Esc`), 1-click Copy on every User and AI bubble, crisp `12px` default chat font with `1.5x` line-height, subtle left accent bars, auto-fold for long prompts, inline Markdown/HTML image previews with click-to-zoom lightbox, and automatic AI Composer scroll-tracking as prompts grow.
- **Compact Flat Tool Cards & Visual Previews**: Single-line `10.5px` flat tool call rows with 1-click output copy and clickable `180×112` inline PNG thumbnails for Computer Use screenshots.
- **Exact-Bounds Terminal Selection, OSC 52 & `Ctrl+F` Navigation**: Accurate cell hit-testing from painted glyph bounds, pane-level cross-row drag-select, smart `Ctrl+C` & right-click copy, `Shift+drag` override inside TUI apps, OSC 52 clipboard sync, and `Ctrl+F` match navigation (`Enter` / `Shift+Enter` + `▲`/`▼`).
- **Accurate Context Meter, Manual `/compact` & Zero-Freeze AI Workers**: Separated live per-step context occupancy from cumulative turn billing totals across all AI agents (fixing inflated readings and cache double-counting), defaulted auto-compact to OFF with a single-row `/compact` control that preserves drafts, moved all CLI cold-boots and bounded shadow checkpoints off the UI thread, and added clean auto-dismissing notifications.
- **Developer Mode & Live Extension Runtime**: Built-in `--dev` / `Settings › General` Developer Mode with `● DEV` topbar pill, disk `assets/` live loader, `Ctrl+Shift+F5` 0ms runtime reload, background build & hot-swap (`scripts/dev-watch.ps1`), plus live VS Code Extension Host, Ghost Text inline completions, and 20+ language ConPTY task runner (`v1.1.7`–`v1.1.8`).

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

Measured on Windows 11 x64 (`v1.1.8` release build):

| Metric | Nakroth (`v1.1.8`) |
| --- | --- |
| **Baseline smoke RAM** (`--smoke-boot`) | `2.3 MB` |
| **Active IDE RAM** (Editor + Explorer + Terminal + AI Panel) | `~15–61 MB` |
| **Frame pacing target** | `120 FPS` native GPU (Direct3D 11 / Vulkan / Metal) |
| **Windows installer size** (`Nakroth-Setup-1.1.8-x64.exe`) | `32.15 MB` (includes CLI & remote server) |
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

## Download & Install (`v1.1.12`)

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
| **Windows 10/11 (x64)** | [Nakroth-Setup-1.1.16-x64.exe](https://github.com/ShinRyu04/Nakroth/releases/download/v1.1.16/Nakroth-Setup-1.1.16-x64.exe) | Double-click installer (adds `nakroth` / `nk` CLI, Explorer menu & optional code file associations) |
| **Windows Portable (x64)** | [Nakroth-Windows-x64-Portable.zip](https://github.com/ShinRyu04/Nakroth/releases/download/v1.1.16/Nakroth-Windows-x64-Portable.zip) | Extract anywhere and run `nakroth.exe` |
| **Linux — Ubuntu / Debian** | [nakroth_1.1.16_amd64.deb](https://github.com/ShinRyu04/Nakroth/releases/download/v1.1.16/nakroth_1.1.16_amd64.deb) | `sudo apt install ./nakroth_1.1.16_amd64.deb` |
| **Linux — Fedora / openSUSE / RHEL** | [nakroth-1.1.16-1.x86_64.rpm](https://github.com/ShinRyu04/Nakroth/releases/download/v1.1.16/nakroth-1.1.16-1.x86_64.rpm) | `sudo dnf install ./nakroth-1.1.16-1.x86_64.rpm` |
| **Linux — Universal** | [Nakroth-1.1.16-x86_64.AppImage](https://github.com/ShinRyu04/Nakroth/releases/download/v1.1.16/Nakroth-1.1.16-x86_64.AppImage) | `chmod +x Nakroth-1.1.16-x86_64.AppImage && ./Nakroth-1.1.16-x86_64.AppImage` |
| **macOS (Intel + Apple Silicon via Rosetta 2)** | [Nakroth-1.1.16-x64.dmg](https://github.com/ShinRyu04/Nakroth/releases/download/v1.1.16/Nakroth-1.1.16-x64.dmg) / [Nakroth-1.1.16-x64.pkg](https://github.com/ShinRyu04/Nakroth/releases/download/v1.1.16/Nakroth-1.1.16-x64.pkg) | Drag to Applications (or run `.pkg`); unsigned first launch: `xattr -cr /Applications/Nakroth.app` |

> **v1.1.16 Lite** ships without the bundled VS Code extension host (installer ~33 MB, installed ~75 MB; native AI panel, terminal, Source Control and Git graph unchanged). Need the full extension host (Copilot, Claude Code `.vsix`, full Pylance, Git Graph webview)? Install **[v1.1.15](https://github.com/ShinRyu04/Nakroth/releases/tag/v1.1.15)** — that release stays available for the full extension experience.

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

**Nakroth `v1.1.12`** adalah IDE AI-first dan kokpit multi-agen open-source (**GNU AGPL-3.0**) yang dibangun 100% murni dengan **Rust + GPUI** (tanpa Electron/Chromium) untuk Windows, Linux, dan macOS.

Rilis ini memperbaiki pembacaan batas konteks dari metadata sesi dan model pada agent serta koneksi BYOK, handoff percakapan saat berganti provider, argumen CLI Codex, dan jalur input terminal tertentu. [Catatan rilis v1.1.12](https://github.com/ShinRyu04/Nakroth/releases/tag/v1.1.12) memuat rincian dan batas verifikasinya.

Fitur dari rilis sebelumnya:

- **AI Chat Copy, Drag-Select, Tipografi Bersih & Kartu Tool Ringkas**: Drag-select lintas pesan (`Ctrl+C` / `Esc`), tombol Copy 1-klik di setiap bubble User/AI, font `12px` dengan jarak baris `1.5x`, auto-fold prompt panjang, pratinjau gambar inline + lightbox zoom, kartu tool 1-baris (`10.5px`) + thumbnail PNG Computer Use, dan auto-scroll composer AI.
- **Terminal Seleksi Akurat, OSC 52 & Navigasi `Ctrl+F`**: Hit-test sel presisi tinggi, drag lintas baris, copy cerdas `Ctrl+C` / klik kanan, override `Shift+drag` di aplikasi TUI, sinkronisasi clipboard OSC 52, serta navigasi hasil `Ctrl+F` (`Enter` / `Shift+Enter`).
- **Context Meter Akurat, `/compact` Manual & Worker AI Bebas Freeze**: Memisahkan pemakaian konteks aktual per-langkah dari total billing kumulatif di semua agen AI, auto-compact default OFF dengan kontrol `/compact` 1-baris, seluruh cold-boot CLI & shadow checkpoint berjalan non-blocking di luar thread UI, ditambah Developer Mode (`--dev`, reload 0ms `Ctrl+Shift+F5`) dan notifikasi auto-dismiss.
- **4 Mode Terpadu (`Ctrl+1`–`Ctrl+4`) & 6 Bahasa Penuh (`EN / ID / 中文 / VI / TH / JA`)**: **Editor** (Live LSP, DAP Debugger, VS Code Extension Host, Ghost Text, 20+ bahasa ConPTY Runner), **Fleet** (Git worktree terisolasi & Conflict Radar), **Chat**, dan **Creator Mode** (16 lab kreatif + versioning/rollback).
- **Unduh**: Ambil installer terbaru di [Releases](https://github.com/ShinRyu04/Nakroth/releases/latest).

---

## 中文 (Mandarin)

**Nakroth `v1.1.12`** 是一款基于 **GNU AGPL-3.0** 开源协议、使用 **纯 Rust + GPUI** 从零构建的原生 AI 指挥中心 IDE 与多智能体工作台（零 Electron / Chromium 占用），全面支持 Windows、Linux 和 macOS。

本次更新改进了各智能体会话与 BYOK 连接的模型上下文上限读取、切换提供商时的对话交接，并修正了 Codex CLI 参数及部分终端输入路径。详情与验证限制见 [v1.1.12 发布说明](https://github.com/ShinRyu04/Nakroth/releases/tag/v1.1.12)。

此前版本的功能：

- **AI 对话自由复制、跨块拖选与紧凑工具卡片**：支持跨消息拖拽选择 (`Ctrl+C` / `Esc`)、用户与 AI 气泡一键复制、清晰 `12px` 排版与长提示自动折叠、内联图片预览与放大查看、单行 `10.5px` 工具调用卡片 + Computer Use 缩略图，以及输入框自动跟随滚动。
- **高精度终端选择、OSC 52 与 `Ctrl+F` 导航**：基于真实绘制边界的单元格命中检测、跨行拖选、智能 `Ctrl+C` / 右键复制、TUI 内 `Shift+drag` 覆盖、OSC 52 剪贴板同步与 `Ctrl+F` 匹配项跳转。
- **精准上下文计量、零卡顿异步智能体与开发者模式**：区分单步真实上下文占用与累计计费总量（修复所有智能体上下文虚高），默认关闭自动压缩并保留草稿的手动 `/compact`，所有 CLI 启动与影子检查点移出 UI 线程，内置 `--dev` 开发者模式（`Ctrl+Shift+F5` 0ms 热重载）及自动消失通知。
- **四大工作区模式 (`Ctrl+1`–`Ctrl+4`) 与 6 国语言**：完整集成编辑器（LSP/DAP/VS Code 扩展宿主/Ghost Text）、舰队（真实 Git Worktree 隔离）、对话与创作中心。
- **立即下载**：前往 [Releases](https://github.com/ShinRyu04/Nakroth/releases/latest) 获取最新版安装包。

---

## License

Nakroth is free software licensed under the **GNU Affero General Public License v3.0 (AGPL-3.0)**.  
Copyright © 2026 [ShinRyu04](https://github.com/ShinRyu04) and Nakroth Contributors. See [LICENSE](LICENSE) for full terms.
