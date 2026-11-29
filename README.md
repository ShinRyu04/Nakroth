<p align="center">
  <img src="docs/screenshots/nakroth-icon.png" width="92" height="92" alt="Nakroth logo" />
</p>

<h1 align="center">Nakroth</h1>

<p align="center">
  <strong>Abyssal AI Command IDE &amp; Multi-Agent Cockpit — built 100% from scratch in Pure Rust and GPUI.</strong><br />
  Native 120 FPS code editor, parallel agent orchestrator, fullscreen AI chat, and 16-lab Creator workbench — zero Electron, zero Chromium, open source under <strong>GNU AGPL-3.0</strong>.
</p>

<p align="center">
  <a href="https://github.com/ShinRyu04/Nakroth/releases/latest"><img src="https://img.shields.io/github/v/release/ShinRyu04/Nakroth?display_name=tag&label=release&color=DC2626" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-DC2626" alt="GNU AGPL-3.0 License" /></a>
  <img src="https://img.shields.io/badge/engine-Pure%20Rust%20%2B%20GPUI%20(120%20FPS)-991B1B" alt="Pure Rust + GPUI" />
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-18181B" alt="Platforms" />
  <img src="https://img.shields.io/badge/i18n-EN%20%7C%20ID%20%7C%20%E4%B8%AD%E6%96%87%20%7C%20VI%20%7C%20TH%20%7C%20JA-27272A" alt="6 Languages" />
  <a href="CONTRIBUTING.md"><img src="https://img.shields.io/badge/PRs-welcome-10B981" alt="Contributions Welcome" /></a>
</p>

<p align="center">
  <a href="https://shinryu04.github.io/Nakroth/">Website</a> ·
  <a href="#download--install-v115">Download</a> ·
  <a href="#build-from-source">Build from Source</a> ·
  <a href="#contributing-open-for-contributors">Contribute</a> ·
  <a href="#bahasa-indonesia">Bahasa Indonesia</a> ·
  <a href="#中文-mandarin">中文</a> ·
  <a href="LICENSE">AGPL-3.0 License</a>
</p>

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

## What's New in `v1.1.5`

- **Now Open Source (`GNU AGPL-3.0`) & Open for Contributors**: Full 31-crate Pure Rust + GPUI source code is now public — fork, build, open PRs, and evolve Nakroth together! See [CONTRIBUTING.md](CONTRIBUTING.md).
- **6-Language Localization (`EN` / `ID` / `中文` / `Tiếng Việt` / `ไทย` / `日本語`)**: Instant full-IDE language switching via a clean Language Dropdown in `Settings › General` and quick switcher in the sidebar.
- **Native OS AI Completion Notifications + Full 21/27 Embedded Voice Pack**: Automatic Windows Action Center Toast / macOS / Linux OS notifications when AI finishes, errors, or awaits approval while unfocused, paired with embedded `RustEmbed` full-length **21 AoV Executioner** & **27 Yuki Kaji Dimension Breaker** voice lines & live voice preview (works out-of-the-box on installer and portable builds).
- **Creator Mode Permanent Versioning, Inline Diff & 1-Click Rollback**: Every workspace file, skill, rule, Theme Forge look, and Icon Pack edit in Creator Mode is versioned (`v1`, `v2`, …) in `.nakroth/creator-versions.json` with inline Diff preview and instant `↺ Rollback` in Vault.
- **Pro VT100 ConPTY Terminal Overhaul**: Win32 `EnumFontFamiliesExW` exact monospace font resolution, single-`StyledText` GPU rendering, seamless full-bleed sidebar shading for TUI apps (`opencode`, `omp`, PowerShell 7), SGR 1006 mouse wheel scrolling, and true `CSI 3 J` scrollback clear.
- **Universal `~/.agents/skills` & Isolated Extension Host**: Automatic discovery of universal agent skills alongside per-provider skill folders, plus crash-isolated Node Extension Host monitoring with automatic recovery.
- **Flush-Left GitHub Markdown Preview & Native Windows 11 Dragging**: Full-width cached Markdown preview with native GitHub HTML `<table>` 2-column card grids, nested inline bold+code rendering, native Windows 11 Aero Snap / multi-monitor titlebar dragging, global sticky-drag protection, and a decluttered Computer Use control panel.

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

Measured on Windows 11 x64 (`v1.1.5` release build):

| Metric | Nakroth (`v1.1.5`) |
| --- | --- |
| **Baseline smoke RAM** (`--smoke-boot`) | `2.6 MB` |
| **Active IDE RAM** (Editor + Explorer + Terminal + AI Panel) | `~15–61 MB` |
| **Frame pacing target** | `120 FPS` native GPU (Direct3D 11 / Vulkan / Metal) |
| **Windows installer size** (`Nakroth-Setup-1.1.5-x64.exe`) | `31.74 MB` (includes CLI & remote server) |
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

## Download & Install (`v1.1.5`)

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
| **Windows 10/11 (x64)** | `Nakroth-Setup-1.1.5-x64.exe` | Double-click installer (adds `nakroth` / `nk` CLI, Explorer menu & optional code file associations) |
| **Windows Portable (x64)** | `Nakroth-Windows-x64-Portable.zip` | Extract anywhere and run `nakroth.exe` |
| **Linux — Ubuntu / Debian** | `nakroth_1.1.5_amd64.deb` | `sudo apt install ./nakroth_1.1.5_amd64.deb` |
| **Linux — Fedora / openSUSE / RHEL** | `nakroth-1.1.5-1.x86_64.rpm` | `sudo dnf install ./nakroth-1.1.5-1.x86_64.rpm` |
| **Linux — Universal** | `Nakroth-1.1.5-x86_64.AppImage` | `chmod +x Nakroth-1.1.5-x86_64.AppImage && ./Nakroth-1.1.5-x86_64.AppImage` |
| **macOS (Apple Silicon M1–M4)** | `Nakroth-1.1.5-arm64.dmg` / `.pkg` | Drag to Applications (or run `.pkg`); unsigned first launch: `xattr -cr /Applications/Nakroth.app` |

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

**Nakroth `v1.1.5`** adalah IDE AI-first dan kokpit multi-agen open-source (**GNU AGPL-3.0**) yang dibangun 100% murni dengan **Rust + GPUI** (tanpa Electron/Chromium) untuk Windows, Linux, dan macOS.

- **Open Source (AGPL-3.0) & Open Contributors**: Seluruh source code Rust kini terbuka untuk publik — siapa saja bebas ikut berkontribusi, bikin fitur baru, memperbaiki bug, dan mengembangkan update Nakroth bareng ke depannya! Cek [CONTRIBUTING.md](CONTRIBUTING.md).
- **4 Mode Terpadu (`Ctrl+1`–`Ctrl+4`)**: **Editor**, **Fleet** (Fleet Classic + Multi-Agent Session Lanes lintas git worktree), **Chat** (ruang AI fullscreen + Memory Bank SQLite), dan **Creator Mode** (lab kreatif tema/ikon/logo/CSS/API/skill + Diagram & Flow → Studio UI Designer + versioning permanen, inline Diff preview & 1-klik Rollback di Vault).
- **Notifikasi OS Toast AI + Full 21/27 Suara Maskot Embedded**: Notifikasi desktop Windows Action Center / macOS / Linux otomatis saat AI selesai, error, atau butuh approval, lengkap dengan 21 voice line Executioner & 27 voice line Dimension Breaker Yuki Kaji tertanam langsung di binary.
- **Terminal ConPTY Pro & Universal `~/.agents/skills`**: Render font monospace native Win32, kompatibel mulus dengan TUI modern (`opencode`, `omp`, PowerShell 7), SGR 1006 mouse scroll, `CSI 3 J`, plus deteksi skill global otomatis.
- **6 Bahasa Penuh (`EN / ID / 中文 / VI / TH / JA`)** dengan dropdown bersih, Markdown Preview rata kiri + grid kartu HTML GitHub, drag window native Windows 11, dan integrasi Windows Explorer (`<2ms` tanpa UAC).
- **Unduh**: Ambil installer terbaru di [Releases](https://github.com/ShinRyu04/Nakroth/releases/latest).

---

## 中文 (Mandarin)

**Nakroth `v1.1.5`** 是一款基于 **GNU AGPL-3.0** 开源协议、使用 **纯 Rust + GPUI** 从零构建的原生 AI 指挥中心 IDE 与多智能体工作台（零 Electron / Chromium 占用），全面支持 Windows、Linux 和 macOS。

- **开源与欢迎贡献者（AGPL-3.0）**：完整 31 Crate Rust 源码现已公开，欢迎世界各地的开发者提交 Issue 和 Pull Request，与我们一起迭代和共建 Nakroth！详见 [CONTRIBUTING.md](CONTRIBUTING.md)。
- **四大工作区模式 (`Ctrl+1`–`Ctrl+4`)**：**编辑器**、**舰队**（经典编队 + 独立多智能体工作树通道）、**对话** 与 **创作中心**（整合可视化工作室、流程图、主题/图标/品牌/API/技能工坊，支持永久版本记录、内联 Diff 预览与一键回滚）。
- **原生系统 AI 完成通知与内置完整语音包**：AI 完成任务、报错或等待审批时自动推送系统通知，并内置 21 条 Executioner 与 27 条 Dimension Breaker 完整语音包（安装版与便携版开箱即用）。
- **专业 VT100 ConPTY 终端与通用 `~/.agents/skills`**：原生等宽字体解析、完美适配 `opencode` / `omp` / PowerShell 7、支持 SGR 1006 滚轮与 `CSI 3 J` 清屏。
- **完整六语界面（英语 / 印尼语 / 简体中文 / 越南语 / 泰语 / 日语）**、GitHub 卡片式 Markdown 预览与原生 Windows 资源管理器集成。
- **立即下载**：前往 [Releases](https://github.com/ShinRyu04/Nakroth/releases/latest) 获取最新版安装包。

---

## License

Nakroth is free software licensed under the **GNU Affero General Public License v3.0 (AGPL-3.0)**.  
Copyright © 2026 [ShinRyu04](https://github.com/ShinRyu04) and Nakroth Contributors. See [LICENSE](LICENSE) for full terms.
