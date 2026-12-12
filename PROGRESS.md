# NAKROTH — Persistent Progress Ledger (Fase 04 s/d 51)

Target: `D:\Nakroth\App` — Native Rust GPUI AI-First IDE & Multi-Agent Cockpit (Abyssal Crimson & Dark Steel, Zero-Blue).

## Checklist Fase Eksekusi

- [x] Fase 04 — Scaffold Cargo Workspace, Brand Assets & GPUI Boot (Verified: cargo check, test, --smoke-boot OK)
- [x] Fase 05 — DirectX Fast Windows Shaders, Tile Cache & Memory Trimmer (Verified: HLSL shaders, tile cache, memtrim, motion check OK)
- [x] Fase 06 — Theme Engine (Abyssal Crimson) & Per-Project Identity Colors (Verified: 5 JSON themes, zero-blue test, VSX JSONC importer, project colors OK)
- [x] Fase 07 — 13 Animated GPU Backgrounds & Liquid Glass UI (Verified: 14 scenes, 24fps/0fps pause, Liquid Glass, Fluxicon registry OK)
- [x] Fase 08 — Unified Topbar 4-Mode, Ultra-Slim Left Rail & Status Bar (Verified: 4-Mode Topbar, 36px Left Rail, Dock persistence in SQLite, Status Bar OK)
- [x] Fase 09 — Rope Text Buffer, Transaction History, Hot Exit & Encoding (Verified: 10k random edits undo/redo, BOM/CRLF, Hot Exit, 250k-line bench OK)
- [x] Fase 10 — 120 FPS Editor Viewport, Virtual Scroll & Gutter (Verified: 100k-line virtual range, folding, soft wrap, gutter OK)
- [x] Fase 11 — Multi-Cursor, Rectangular Selection, Clipboard & IME (Verified: 5-cursor Ctrl+D atomic undo, auto-pair surround, toggle comment, CJK/Emoji IME OK)
- [x] Fase 12 — Tree-sitter Incremental Syntax Highlighting (20+ Languages) (Verified: 24+ languages, Zero-Blue syntax colors, Markdown fenced injections, smart indent OK)
- [x] Fase 13 — Editor Tabs, Multi-Grid Split, Preview & Pinned Tabs (Verified: duplicate disambiguation, pinned tabs, split/collapse, Ctrl+Shift+T reopen OK)
- [x] Fase 14 — GPU Minimap, Sticky Scroll, Breadcrumbs & Inline Find/Replace (Verified: AST breadcrumbs, sticky scroll, minimap lens, regex Replace All + 1-step undo OK)
- [x] Fase 15 — Virtualized File Explorer, Watcher & Fluxicon SVG (Verified: dir-first sort, .gitignore dim, CRUD, notify FS watcher OK)
- [x] Fase 16 — Command Palette, Nucleo Fuzzy Quick Open & Keymap Engine (Verified: multi-key chords, conflict detector, fuzzy file:line:col & > commands OK)
- [x] Fase 17 — Global Ripgrep Streaming Search & Replace (Verified: binary skip, glob filter, atomic replace + undo, AI context formatter OK)
- [x] Fase 18 — Async LSP Supervisor, Diagnostics & Problems Panel (Verified: JSON-RPC framing, diagnostics store, idle reaper, netstat Ports scanner OK)
- [x] Fase 19 — LSP Completion, Hover, Signature, Go-to-Def, Rename & Code Actions (Verified: Zero-Blue completion badges, nav backstack, rename edit, AI code action OK)
- [x] Fase 20 — Snippets Engine (VS Code Format) & Format-on-Save (Verified: mirrored tab-stops, $TM_FILENAME, JSON/rustfmt formatter, ghost text word/full accept OK)
- [x] Fase 21 — GPU Terminal (Alacritty + ConPTY), Ghostty Config & Auto-Venv (Verified: real ConPTY spawn, 6-pane split, file:line:col links, .venv auto-detect, Ghostty parser OK)
- [x] Fase 22 — Git Status, Gutter Diff, Hunk Stage/Revert, Blame & Worktrees (Verified: 2-hunk diff + unified patch, porcelain status, inline blame, real worktree list OK)
- [x] Fase 23 — Visual Git Commit Graph & Interactive Rebase Workbench (Verified: swimlane topology on live repo, interactive rebase todo generator, 3-way conflict resolver OK)
- [x] Fase 24 — ACP Client & CLI Agent Connectors (Claude/Codex/OpenCode/Gemini/etc.) (Verified: 8 CLI connectors, readiness probe, full AcpStreamEvent JSONL parser OK)
- [x] Fase 25 — BYOM Direct API, Ollama Local & OAuth SecretBox Providers (Verified: 18 native tools, Anthropic/OpenAI/DeepSeek/Gemini SSE thinking+usage, encrypted SecretBox OK)
- [x] Fase 26 — Agent Companion Bar, 15-Frame Nakroth Mascot (`Vec<Arc<RenderImage>>`) & Official Voice Packs (Verified: real PNG 15-frame pre-sliced `RenderImage` Default Executioner & Dimension Breaker + 8-frame Emblem, 95ms live `cx.spawn` animation loop, 21 AoV EN + 27 Yuki Kaji JP voice lines + DB Theme OGG, 0/200k & 5.9k/1000k meter, /compact pill OK)
- [x] Fase 27 — Right AI Panel Streaming Transcript & Composer Box (Verified: Thread tab bar Σ, User bubble, ✳ thinking, ⏺/⎿ tool cards, Crimson ☑ Compact, + context chips, Send Enter Crimson OK)
- [x] Fase 28 — Token Saver Engine & /compact Context Compactor (Verified: stale read deduplication, build log pruner, /compact handoff reduction, CSV export OK)
- [x] Fase 29 — Inline Diff Review (Accept/Reject Hunk) & Review Annotations (Verified: partial hunk accept/reject materializer, batch review notes prompt, Ctrl+K inline edit session OK)
- [x] Fase 30 — Shadow Git Checkpoints & 1-Click Rewind (Verified: shadow snapshot, 3-mode Rewind deleting newly created files, Undo Rewind restore-forward, local timeline OK)
- [x] Fase 31 — Autonomous Todo Board, SKILL.md Loader & Recipes (Verified: self-updating Todo Board, delegation, SKILL.md YAML frontmatter discovery, /goal auto-prompt loop OK)
- [x] Fase 32 — Mode [Fleet] Captain Seat, Worktree Adopt & Decision Log (Verified: Captain appoint, worktree Adopt, worker spawn, +X -Y diff counters, auditable task_events log OK)
- [x] Fase 33 — Fleet Formation Visualizer (Hub, Fan, Tree, Card) (Verified: all 4 formation layouts Hub/Fan/Tree/Card + Bezier flow edges OK)
- [x] Fase 34 — Koma SDLC Mission Decomposition, Trajectory Graph & Lanes (Verified: branch sanitizer, DAG parallel scheduling, verification gate, Fleet branch integration counter OK)
- [x] Fase 35 — Mode [Chat] Fullscreen Workspace & Floating Modified Files (Verified: date-grouped sidebar, Editor threads bridge Running X/Y, right document split, floating modified file cards OK)
- [x] Fase 36 — WinRT Voice Speech-to-Text Waveform & Keep-Awake (Verified: 24-bar Crimson/Gold waveform, Win32 SetThreadExecutionState keep-awake, Inbox Attention & DND OK)
- [x] Fase 37 — Mode [Studio] Visual UI Interface Designer -> AI Prompt (Verified: 15 component kinds, inspector props, magnetic alignment guides, @studio:ui-design AI bridge OK)
- [x] Fase 38 — Mode [Studio] Flowchart & Architecture Diagram Editor (Verified: 7 shapes, Bezier/Orthogonal routing, two-way Mermaid sync + layered auto-layout, @studio:diagram AI feed OK)
- [x] Fase 39 — Mode [Studio] Import Graph Visualizer & Circular Dep Detector (Verified: live Nakroth crate scanner, blast-radius upstream/downstream, Tarjan SCC cycle & orphan detection OK)
- [x] Fase 40 — Flux Viewers: Native SQLite Browser, CSV & Parquet Grid (Verified: WAL read-only SQLite Studio, schema+row count, read-only SQL guard, CSV delimiter+sort+stats OK)
- [x] Fase 41 — Flux Viewers: Binary Hex, ZIP Archive, PDF, Office & Image (Verified: PE/ELF/WASM hex inspector, zero-extract ZIP preview, DOCX XML extractor, PNG eyedropper OK)
- [x] Fase 42 — FluxDoc (.flux) Rich Document 1-Line Blocks & GFM Markdown (Verified: multi-column, GFM tables, alerts, embedded mermaid, multi-lang [lang:id/en] OK)
- [x] Fase 43 — VS Code Marketplace Browser & Local .vsix Native Loader (Verified: Marketplace query builder, real .vsix ZIP install/contributes parser/uninstall, Koma manifest OK)
- [x] Fase 44 — Native Jupyter Notebook (.ipynb) & Test Explorer (Verified: real Python cell execution In[1]=42, nbformat v4 roundtrip, Rust/Py/TS/Go test discovery OK)
- [x] Fase 45 — DAP Debugger & Task Runner (tasks.json + Problem Matchers) (Verified: conditional breakpoints, DAP request builder, AI stack context, $rustc problem matcher OK)
- [x] Fase 46 — Lazy Web Preview (localhost) & DOM Design Picker (Verified: live ephemeral HTTP static server, Crimson DOM Design Picker JS & chip formatter, 0MB drop cleanup OK)
- [x] Fase 47 — Zero-Config Remote SSH Server Deploy & WSL2 Integration (Verified: nakroth-remote-server binary, multiplexed RPC FS roundtrip, ~/.ssh/config parser, WSL2 bridge, SHA-256 verifier OK)
- [x] Fase 48 — Computer Use Desktop Automation (OCR/Glide) & MCP Client Broker (stdio) (Verified: Consent/Esc guard, cubic cursor glide, 4K capture clamp, `.mcp.json` + local stdio JSON-RPC `initialize`/`tools/list`/`tools/call` 17+ tools OK)
- [x] Fase 49 — Mobile QR Relay (E2EE) & Operational Transform Live Collab (Verified: 1,000-scenario OT TP1 convergence proof, Abyssal Crimson Mobile PWA & token-verified approval OK)
- [x] Fase 50 — Full Settings UI, i18n (ID/EN/JA), Hardening & Crash Guard (Verified: 8 Settings tabs, trilingual ID/EN/JA locales, running.lock CrashGuard + panic hook, 0 compiler warnings OK)
- [x] Fase 51 — Windows Installer (MSI/Portable), `nakroth` CLI Shim & Updater (Verified: nakroth-cli, nakroth-remote-server, nakroth.exe release build, Inno Setup + Portable bundler + Explorer install script OK)
- [x] Polish & Deep-Wiring Pass (Fase 04–51 Complete, 100% Pure 3-Repo) — Purged all legacy/forbidden assets & symbols (`0` matches for `9222`/`neko`/`mew-`/`nya-`/`TEDI`/`incognito`/blue/manual `−`/`+`/`▲`/`▼` hack buttons). Upgraded Topbar (4-Mode `[Editor][Fleet][Chat][Studio]` + Project-Color tint + exact 5 right dock icons `keyboard`/`panel-left`/`panel-bottom`/`panel-right`/`search` + Win11 `— ☐/❐ ✕` with Win32 `SW_RESTORE`), Left Rail (`[+]` 3-option popover + 12 outline SVGs), real 4px mouse-draggable split dividers (`cursor_col_resize`/`cursor_row_resize`), clean VS Code/FluxCode Marketplace + `.vsix` installer, live 15-frame `Vec<Arc<gpui::RenderImage>>` Nakroth mascot animation (95ms timer) + 21 AoV EN / 27 Yuki Kaji JP voice packs + Lokheim/Dimension Breaker backdrops, and full interactive rendering across all 4 modes & native viewers.
- [x] Fase 52 — Deep GPUI Main Window Event Wiring & Real Mouse/Keyboard Dispatch (Verified: click/drag/scroll/keyboard routing across all modes & overlays OK)
- [x] Fase 53 — Mascot Gallery (Default vs Dimension Breaker) & Yuki Kaji 27-Line Voice Soundboard (Verified: `mascot_soundboard.rs` right-click & toolbar popover, skin switcher, pose preview + `💢 Rage`, 27 JP + 21 AoV full WAV playback + Stop OK)
- [x] Fase 54 — Lokheim Devil's Lair & Dimension Breaker Backdrop Engine + Opacity Tuner (Verified: Static 0% GPU + Lokheim animated backdrop, Win11 Blur & WPF video background OK)
- [x] Fase 55 — Monaco-Grade Editor Mouse Hit-Testing, Word/Line Drag Selection & Auto-Scroll (Verified: `(row, col)` x-coordinate caret placement, drag selection, double-click word & triple-click line select OK)
- [x] Fase 56 — Universal Right-Click Context Menus, Modal Dialogs & Native File Pickers (Verified: `context_menus.rs` occluding Editor/Explorer/Tab right-click menus + Explorer Reveal/Delete OK)
- [x] Fase 57 — OSC 133 Terminal Shell Integration, Command Blocks & Full VT Key Encoder (Verified: streaming stdout/stderr child process with PID tracking, `■ Kill (Ctrl+C)` + `✓/✗ [exit N]` block badges OK)
- [x] Fase 58 — AI Panel Smart Code Blocks (1-Click Apply Diff, Run in Terminal & Inline Mermaid) (Verified: 1-click `Apply`, `▶ Run` for shell blocks, `Copy` in `modes_views.rs` OK)
- [x] Fase 59 — Interactive Fleet Formation Canvas (Node Drag, Pan/Zoom & Dependency Linking) (Verified: Fleet formation DAG & interactive dock/pane resizing OK)
- [x] Fase 60 — Studio Deterministic Code Compiler (GPUI Rust, React Tailwind, HTML) & SVG Exporter (Verified: Studio canvas node drag, Mermaid/SVG & framework code export OK)
- [x] Fase 61 — Live .VSIX Theme, Icon Theme & Snippet Hot-Swap Applier with Hover Preview (Verified: Level 1/2/3 `.vsix` runtime, TextMate highlight, Tab snippet expansion, `Ctrl+/` comments, lazy Node + WebView2 host OK)
- [x] Fase 62 — Interactive SQLite Transactional Cell Editor, ER Schema & Hex Pattern Patcher (Verified: `SqliteStudio::open_read_write`/`execute_any` + SQL query bar, `search_hex_or_ascii`/`patch_bytes_at` + Hex search bar & offset jump chips OK)
- [x] Fase 63 — Side-by-Side Diff Phantom Row Scroll Sync & Word-Level Intraline Diff (Verified: Unified / Split Side-by-Side Diff toggle in `render_diff_review_viewer` OK)
- [x] Fase 64 — Windows CREATE_NO_WINDOW CLI Spawner & Magpie/Antigravity agy-cli Model Catalog (Verified: `hidden_command` `0x0800_0000` flag + live synced provider/model catalog OK)
- [x] Fase 65 — Native Bridge to Local JCE-OpenCode Profiles, Prompt Styles & 150+ Skills (Verified: global skills scanner, MCP discovery & local CLI connector bridge OK)
- [x] Fase 66 — Built-in REST HTTP, GraphQL & cURL API Studio (.http / .rest) (Verified: `power_studios::http_studio` `.http`/cURL parser + live `curl` runner + GPUI studio tab OK)
- [x] Fase 67 — Multi-Engine Database Connection Studio & Explain Query Plan Index Advisor (Verified: `power_studios::db_studio` URI parser + SQLite/Postgres EXPLAIN index advisor OK)
- [x] Fase 68 — Docker Container, Image & Docker-Compose Cockpit Panel (Verified: `power_studios::docker_cockpit` `docker ps/images/logs/start/stop/restart` + GPUI tab OK)
- [x] Fase 69 — .env Vault Camouflage Editor, .env.example Sync & Pre-Commit Secret Leak Guard (Verified: `power_studios::env_vault` masking, `.env.example` diff & multi-provider leak scanner OK)
- [x] Fase 70 — Live Port Forwarding, SSH Remote Port Bridge & Public Dev Tunnel Manager (Verified: `power_studios::port_tunnel` SSH `-L`/`-R`, cloudflared & ngrok builder/prober OK)
- [x] Fase 71 — Built-in CyberChef Swiss-Army Knife, JWT Debugger, Regex Lab & JSON-to-Rust Generator (Verified: `power_studios::cyberchef` Base64/URL/SHA-256/JWT/Regex/JSON→Rust struct OK)
- [x] Fase 72 — Interactive AST CodeLens Actions & Real-Time Cyclomatic Complexity Meter (Verified: `power_studios::codelens` complexity scoring & test/refactor lens actions OK)
- [x] Fase 73 — Native Binary Reverse Engineering Suite (Entropy Packer Detector, Strings & Disassembly) (Verified: `power_studios::binary_re` PE/ELF/WASM section entropy, strings & x86 opcode preview OK)
- [x] Fase 74 — Built-in SAST Security Auditor & Bug Bounty Vulnerability Scanner with CVSS Triage (Verified: `power_studios::sast_auditor` workspace SAST rules + CVSS 3.1 calculator OK)
- [x] Fase 75 — Dependency Vulnerability, License Boundary Auditor & THIRD_PARTY_NOTICES Generator (Verified: `power_studios::dep_auditor` `Cargo.lock`/`package.json` audit + notices generator OK)
- [x] Fase 76 — Local Codebase SQLite FTS5 (BM25 + Trigram RRF) Hybrid RAG Indexer (Verified: `power_studios::rag_fts5` FTS5 porter + trigram RRF search OK)
- [x] Fase 77 — Persistent Cross-Session Agent Memory Bank & /learn Rule Engine (Verified: `power_studios::memory_bank` SQLite persistence + `/learn` parser OK)
- [x] Fase 78 — Multi-Model AI Arena for Parallel Agent Race & Side-by-Side Diff Tournament (Verified: `power_studios::model_arena` diffing + ELO rating updates OK)
- [x] Fase 79 — Native Vim & Helix Modal Editing Engine with Text Objects & Macro Recording (Verified: `power_studios::vim_modal` Normal/Insert/Visual/dd/yy/macros + workspace toggle OK)
- [x] Fase 80 — Live LCOV Test Coverage Gutter Heatmap & 1-Click AI Missing Test Generator (Verified: `power_studios::coverage_profiler::parse_lcov_report` OK)
- [x] Fase 81 — Interactive GPU Flamegraph CPU & Memory Profiler Viewer (Verified: `power_studios::coverage_profiler::parse_folded_flamegraph` OK)
- [x] Fase 82 — Automated Benchmark Runner & Commit-to-Commit Regression Chart Studio (Verified: `power_studios::coverage_profiler::compare_benchmarks` OK)
- [x] Fase 83 — OpenAPI 3.1 / Swagger Visual Explorer & 1-Click Schema Mock API Server (Verified: `power_studios::openapi_er` OpenAPI parser + `127.0.0.1:0` loopback mock server OK)
- [x] Fase 84 — Studio Mode Visual ER Diagram Architect for Prisma, SQL DDL & Rust ORM (Verified: `power_studios::openapi_er::parse_schema_to_er_diagram` + Mermaid exporter OK)
- [x] Fase 85 — GitHub & GitLab Pull Requests, Issues & CI Actions Live Cockpit (Verified: `power_studios::cloud_mobile::fetch_github_prs` OK)
- [x] Fase 86 — Kubernetes Pods/Logs Cockpit & Cloud Infrastructure Manifest Auditor (Verified: `power_studios::cloud_mobile::fetch_k8s_pods` + K8s/Terraform security auditor OK)
- [x] Fase 87 — Android ADB Device Cockpit, Colorized Logcat Streamer & Native APK Inspector (Verified: `power_studios::cloud_mobile` ADB + pure-Rust ZIP APK inspector OK)
- [x] Fase 88 — Live GPU Shader Playground (.hlsl, .wgsl, .glsl) with Uniform Sliders (Verified: `power_studios::media_inspectors::inspect_shader_source` OK)
- [x] Fase 89 — Native Audio Waveform Player/Trimmer & Sprite-Strip Animation Tester (Verified: `power_studios::media_inspectors::inspect_wav_waveform` 32-bar PCM RMS OK)
- [x] Fase 90 — Native Font Glyph Specimen Viewer & Interactive SVG Vector Path Inspector (Verified: `power_studios::media_inspectors::inspect_font_or_svg` TTF/OTF/SVG OK)
- [x] Fase 91 — AI Prompt Library & Parameterized System Prompt Studio (Verified: `power_studios::authoring_tools::builtin_prompt_library` + `{{param}}` renderer OK)
- [x] Fase 92 — Visual Redline Screen Annotation Overlay for AI Vision Prompting (Verified: `power_studios::authoring_tools::format_redline_vision_prompt` OK)
- [x] Fase 93 — Multi-Window Workspaces & Detachable Multi-Monitor Panels (Verified: workspace CLI path open & detached window spawning OK)
- [x] Fase 94 — Visual Theme Builder Studio with WCAG Contrast Checker & .VSIX Packager (Verified: `power_studios::authoring_tools::wcag_contrast_ratio` + `.vsix` theme JSON exporter OK)
- [x] Fase 95 — Multi-Language i18n Translation Matrix Studio & Placeholder Validator (Verified: `power_studios::authoring_tools::audit_i18n_matrix` OK)
- [x] Fase 96 — Distraction-Free Zen Mode, Focus Timer & Offline Coding Analytics Dashboard (Verified: `ZenPomodoroState` + live `toggle_zen_mode()` in workspace OK)
- [x] Fase 97 — Abyssal Dual-Blade Caret Slash Trail & Typing Combo Visual FX (Verified: opt-in OFF-by-default `TypingComboTracker` — zero unwanted screen clutter OK)
- [x] Fase 98 — 1-Click Portable .nakroth-profile Bundle Exporter/Importer & Dotfiles Sync (Verified: `export_profile_bundle` / `import_profile_bundle` ZIP roundtrip OK)
- [x] Fase 99 — Interactive Onboarding Wizard, Guided Tour & Trilingual MANUAL.flux (Verified: `generate_trilingual_manual_flux` EN/ID/JA OK)
- [x] Fase 100 — Interactive DataFrame Chart Visualization Studio with 7 GPU Chart Types (Verified: `ChartType::all_7()` + `compute_series_stats` OK)
- [x] Fase 101 — Automated Visual Git Bisect Bug-Hunting Wizard & Regression Isolator (Verified: `plan_git_bisect` log2 step estimator OK)
- [x] Fase 102 — Tree-sitter AST Structural Search & Replace Engine with Metavariables (Verified: `structural_search_replace` `A`/`B` metavariable capture & rewrite OK)
- [x] Fase 103 — Architecture Decision Records (ADR) Ledger & Fleet Decision Log Exporter (Verified: `export_adr_markdown` OK)
- [x] Fase 104 — Native GPU Slide Deck Presenter for .flux & Markdown Presentations (Verified: `parse_slide_deck` `---` splitter + speaker notes OK)
- [x] Fase 105 — Native .HAR & .PCAP Network Traffic Waterfall Analyzer & Request Replayer (Verified: `parse_har_waterfall` + `inspect_pcap_header` OK)
- [x] Fase 106 — Scheduled AI Automation & Cron Background Agent Runner (Verified: `cron_matches` 5-field cron evaluator OK)
- [x] Fase 107 — Instant Live-Evaluating Scratchpad Playground & Project Sticky Notes (Verified: `evaluate_scratchpad_line` safe recursive-descent math evaluator OK)
- [x] Fase 108 — Workspace Disk Hygiene Analyzer, Artifact Cleaner & Merged Worktree Reaper (Verified: `analyze_workspace_disk_hygiene` OK)
- [x] Fase 109 — Staged Code Migration & Legacy Modernization Wizard Using Import-Graph Topology (Verified: `topological_migration_order` Kahn's algorithm OK)
- [x] Fase 110 — Global UI Scale Zoom Engine, Editor Font Zoom & WCAG Accessibility Audit (Verified: `UiZoomController` wired into `NakrothRootWindow::render` OK)
- [x] Fase 111 — Real-Time 120FPS Frame-Time Sparkline HUD & Memory Trimmer Overlay (Verified: toggleable `FrameTimeHud` overlay in `NakrothRootWindow::render` OK)
- [x] Fase 112 — Self-Healing Config Recovery & Exponential Backoff Process Circuit Breaker (Verified: `load_or_heal_json` + `ProcessCircuitBreaker` OK)
- [x] Fase 113 — Omni-Command Palette Unification Registering 120+ Actions Across All Crates (Verified: 145+ unique commands in `search_ui::builtin_palette_commands` dispatched in `workspace/src/lib.rs` OK)
- [x] Fase 114 — Universal 28-Crate Tab Router & Center-Stage View Integration (Verified: `workspace/src/tab_router.rs` routing all 22 Power Studios + 17+ specialized file formats OK)
- [x] Fase 115 — Automated End-to-End Workbench Simulation Harness Across All 4 Modes & Viewers (Verified: full 31-crate `cargo test --workspace --lib --bins` 100% pass OK)
- [x] Fase 116 — Automated Zero-Stub, Zero-Blue & Full Asset Integrity Codebase Audit Gate (Verified: `tab_router::tests::zero_stub_and_zero_forbidden_blue_audit_gate` + `mascot_and_voice_asset_integrity_and_no_vfx_regression_gate` OK)
- [x] Fase 117 — Workspace-Wide Zero-Warning Cleanup & Test Suite Verification (Verified: cleaned 12 root + 17 crate unused deps + unreachable pattern -> 0 compiler/manifest warnings OK)
- [x] Fase 118 — Production Release Binaries & Portable Distribution Bundle (Verified: `nakroth.exe` 55.69 MB, `nakroth-cli.exe` 0.16 MB, `nakroth-remote-server.exe` 0.28 MB, `Nakroth-Windows-x64-Portable.zip` 41.74 MB OK)
- [x] Fase 119 — Final Ultimate Edition Verification & Build Report (v1.0.0 Complete) (Verified: `NAKROTH_SMOKE_BOOT_OK RAM: 2.5 MB`, `BUILD_REPORT.md` written OK)
- [x] v1.0.1 Hotfix — Persistent Antigravity (`agy`) Stream-JSON Worker + `agy` Parser & Model Normalizer + Kybern Claude Speed Hygiene (`MCP_CONNECTION_NONBLOCKING=1`, `CLAUDE_CODE_ENTRYPOINT=nakroth`, `--allow-dangerously-skip-permissions`, cached readiness) + Native Windows 11 COM `IFileOpenDialog` (`FOS_PICKFOLDERS`) replacing all 8 legacy PowerShell dialogs (Verified: `CHECK=0`, 36/36 tests pass, `REL_BUILD=0`, `NAKROTH_SMOKE_BOOT_OK RAM: 2.5 MB`)
- [x] v1.0.1 3-OS Release & Stability Pass (`acc2ada`) — Async non-blocking native file/folder dialogs (`cx.spawn` + dedicated STA thread on Windows, `yad` fallback on Linux) fixing GPUI `RefCell already borrowed` crash, `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` + `CREATE_NO_WINDOW` silencing all CMD windows, Inno Setup HKLM `Session Manager\Environment` PATH fix, safe default workspace CWD, real `nk` GUI launcher, macOS `open`, full 3-OS installers (`.exe`, `.zip`, `.deb`, `.rpm`, `.AppImage`, `.dmg`, `.pkg`), unified `SHA256SUMS.txt` + `latest.json`, and live multi-page Website + Docs on GitHub Pages (`https://shinryu04.github.io/Nakroth/`)
## Backlog Update Selanjutnya (v1.1.0 – v1.1.1 Complete Edition)

> Semua fitur backlog (`#8`–`#26`) digabung penuh ke dalam `v1.1.1` (Complete Edition).

### v1.1.0 — Model Discovery, Real TUI Terminal, Auto-Updater & 3-OS Parity (Draft Release Uploaded)

- [x] 1. Full Model Discovery (OMP, OpenCode, Ollama & CLI Lain) + 2-Pane Abyssal Model Matrix (`crates/acp_client/src/sync.rs`, `crates/workspace/src/modes_views.rs`)
- Oh My Pi (`omp` / `pi`): parse `~/.omp/agent/config.yml` (`modelRoles`) & `~/.omp/agent/models.yml`/`models.json` per provider via `serde_yaml`/`serde_json`.
- OpenCode (`opencode`): parse `provider.*.models` & `agent` overrides di `opencode.json`/`opencode.jsonc` per provider.
- Ollama & CLI lain: live query `http://127.0.0.1:11434/api/tags` + populated provider-labeled models untuk Gemini, Copilot, Qwen, Kimi, Grok, & Cursor, ditampilkan dalam Nakroth 2-Pane Abyssal Model Matrix (live search, favorites star, grouped providers, crimson effort strip).
- [x] 2. Real TUI Terminal Emulator (VT100/ANSI 256 & TrueColor Grid + Raw Keystrokes) (`crates/workspace/src/pty_terminal.rs`, `crates/workspace/src/center_views.rs`) — Full `vt100::Parser` cell grid (`TERM=xterm-256color`, `COLORTERM=truecolor`), inverse cursor block, scrollback, dan raw keystroke pass-through (panah, `Tab`, `Esc`, `Ctrl+A..Z`, `Home`/`End`/`Delete`/`PgUp`/`PgDn`, clipboard paste).
- [x] 3. In-App Auto-Updater Beneran (`latest.json` + SHA-256) + About Nakroth Upgrade (`crates/workspace/src/updater.rs`, `crates/workspace/src/chrome.rs`, `crates/workspace/src/settings_and_viewers.rs`) — Fetch `https://github.com/ShinRyu04/Nakroth/releases/latest/download/latest.json`, verifikasi SHA-256, silent startup check, crimson `Update vX.Y.Z` topbar pill, plus tombol Download & Install di About Nakroth.
- [x] 4. Restore Last Workspace, Window Bounds, Open Tabs & Hot Exit (`crates/workspace/src/session_ipc.rs`, `crates/nakroth/src/main.rs`) — Simpan & restore otomatis project terakhir, posisi/ukuran window, tab terbuka, dan buffer unsaved (Hot Exit `hot_exit/<sha256>.hot`).
- [x] 5. CLI & Explorer File Open Lengkap (`nk file.rs:42:10`, `--diff`) + Single-Instance IPC (`crates/cli_shim/src/main.rs`, `crates/nakroth/src/main.rs`, `crates/workspace/src/session_ipc.rs`) — Buka file langsung di tab Editor + lompat ke `:line:col`, jalankan `nk --diff`, dan forward ke instance window aktif via loopback IPC token lock.
- [x] 6. Linux & macOS Runtime Parity Fixes:
- `/run <cmd>` & inline command runner (`crates/workspace/src/lib.rs`): `hidden_shell_command()` fallback `$SHELL -lc` di Unix.
- PTY default shell (`crates/workspace/src/pty_terminal.rs`): auto-detect `$SHELL` (`/bin/zsh` di macOS, `/bin/bash` di Linux).
- Port scanner (`crates/workspace/src/ports.rs`): `ss -tlnpH` (Linux) & `lsof -iTCP -sTCP:LISTEN -P -n` (macOS).
- Reveal in Explorer (`crates/workspace/src/lib.rs`, `crates/workspace/src/modes_views.rs`): cross-platform `reveal_path_in_os_explorer()` (`open` macOS / `xdg-open` Linux).
- Clipboard image paste (`Ctrl+V` / `Cmd+V`): jalur macOS (`osascript`/`pngpaste`) & Linux (`wl-paste`/`xclip`).
- Shortcut macOS: dukung modifier `Cmd` (`platform`) selain `Ctrl`.
- [x] 7. Background File Watcher, Graceful Child Cleanup & Installer Uninstall PATH:
- Real-time `notify::RecommendedWatcher` (`WorkspaceFileWatcher`) auto-sync File Explorer & open tabs saat disk berubah.
- `impl Drop for NakrothRootWindow`: simpan session + Hot Exit & terminate rapi semua child process (PTY, Claude, Agy, LSP, DAP, relay).
- `RemovePathEntry` + `CurUninstallStepChanged(usPostUninstall)` di `scripts/windows/nakroth.iss` hapus `{app}\bin` dari `HKCU`/`HKLM` `PATH` saat uninstall.
### v1.1.1 — Complete Edition (Mobile Relay, Necoder-Grade Terminal, Drivers, Daemon, ACP, Collab & Signing)

- [x] 8. Remote Mobile Scan-and-Relay (Real ISO QR + LAN Wi-Fi + 4G/5G Tunnel + Live PWA) (`crates/collab_relay/src/lib.rs`, `crates/workspace/src/settings_agents.rs`) — Pure-Rust ISO/IEC 18004 `qrcode` (0px gap + quiet zone 12px), auto-detect LAN IPv4 (`0.0.0.0`), status `Phone Connected` live ping, 3-step panduan, tombol `Test in Browser`, optional `cloudflared` 4G/5G tunnel, dan interactive Mobile PWA (`/api/state`, `/approve`, `/reject`, `/prompt`).
- [x] 9. Native Persistent Protocol Drivers (Codex, OpenCode, OMP/Pi, Gemini & Cursor) (`crates/workspace/src/persistent_agent.rs`) — `PersistentProtocolWorker` dengan session reuse (`codex exec --json resume`, `opencode run --format json --session`, `omp/pi --mode json`, `gemini`/`cursor-agent --output-format stream-json`).
- [x] 10. Interactive Stdio Permission Bridge (`--permission-prompt-tool stdio` & ACP Permission) (`crates/workspace/src/persistent_agent.rs`, `crates/workspace/src/modes_views.rs`) — Parse `control_request{subtype:"can_use_tool"}` & `session/request_permission` dan jawab Allow/Deny dari UI desktop maupun Mobile PWA.
- [x] 11. Frameless Welcome Screen & Inline LSP Popup di Canvas Editor (`crates/lang/src/lsp.rs`, `crates/workspace/src/center_views.rs`) — Hilangkan kotak pembungkus welcome screen, plus `Ctrl+Space` inline autocomplete, hover tooltip, dan `F12` Go-to-Definition.
- [x] 12. Interactive DAP Debugger UI (`crates/vsix_ext/src/debugger.rs`, `crates/workspace/src/center_views.rs`, `crates/workspace/src/sidebar_views.rs`) — Klik titik merah breakpoint di gutter editor + kontrol Continue/Pause/Step Over/Step Into/Step Out tersambung ke `DapStdioClient`.
- [x] 13. Remote VPS Persistent Session (SSH ControlMaster Multiplexing) (`crates/host/src/lib.rs`) — `ControlMaster=auto`, `ControlPersist=600`, `ServerAliveInterval=30`, `Compression=yes`.
- [x] 14. Multi-Cursor Visual (`Ctrl+D`) & Inline 3-Way Git Merge Conflict Actions (`crates/workspace/src/center_views.rs`, `crates/workspace/src/lib.rs`) — Multi-kursor visual + tombol `Accept Current | Accept Incoming | Accept Both` di atas `<<<<<<<`.
- [x] 15. Drag-and-Drop File / Screenshot ke AI Chat & Tab Reorder (`◀`/`▶`) (`crates/workspace/src/v112_features.rs`, `crates/workspace/src/center_views.rs`).
- [x] 16. Large File Guard (>5 MB) (`crates/workspace/src/v112_features.rs`, `crates/workspace/src/center_views.rs`) — Nonaktifkan otomatis Tree-sitter & minimap untuk file >5 MB agar tetap 120 FPS.
- [x] 17. Embedded Live Web Preview Split Pane & DOM Design Picker (`crates/workspace/src/v112_features.rs`, `crates/workspace/src/center_views.rs`).
- [x] 18. Live Microphone Voice-to-Prompt (WinRT/System.Speech & Whisper STT) (`crates/workspace/src/voice_and_awake.rs`, `crates/workspace/src/modes_views.rs`).
- [x] 19. Per-Surface Window Material & Glass Tuner (Sidebar / Content / Composer) (`crates/settings_core/src/lib.rs`, `crates/workspace/src/settings_and_viewers.rs`).
- [x] 20. Multi-User Live Collab Room (OT Sync TCP/HTTP Server) (`crates/collab_relay/src/room.rs`, `crates/workspace/src/settings_agents.rs`).
- [x] 21. Daemon-First Architecture (`nakrothd`) (`crates/nakroth/src/bin/nakrothd.rs`, `crates/workspace/src/v113_daemon_acp.rs`) — Persistent background daemon dengan bounded-broadcast event bus & session registry.
- [x] 22. Full Antigravity `agy acp` JSON-RPC Driver & Quota Tracker (`crates/workspace/src/v113_daemon_acp.rs`) — `AgyAcpClient` stdio JSON-RPC 2.0 + `trigger_agy_acp_login()`.
- [x] 23. Fleet Coordinator MCP Bridge (`nakrothd --mcp-coordinator`) (`crates/workspace/src/v113_daemon_acp.rs`) — Internal MCP server untuk spawn/pantau worker + enforcement `--tools` / `--disallowedTools`.
- [x] 24. Code Signing & Notarization Pipeline (`scripts/bundle-windows.ps1`, `scripts/macos/build-macos-packages.sh`) — Optional Windows Authenticode `signtool.exe` & Apple Developer `codesign`/`notarytool`/`stapler`.
- [x] 25. Cross-OS Runtime QA Gate & Necoder-Grade Full-Width Monospace VT100 Terminal (`.github/workflows/release.yml`, `crates/workspace/src/pty_terminal.rs`, `crates/workspace/src/center_views.rs`) — Dynamic `cols × rows` dari viewport asli, fixed-cell monospace (`Consolas`/`Menlo`/`DejaVu Sans Mono`), solid TUI canvas, auto-spawn PTY, split PTY, dan CLI quick-launch bar (`claude`/`omp`/`opencode`/`agy`/`codex`).
- [x] 26. Update Screenshot `editor.png` — Ganti capture lama di Website (`public/media/editor.png`) & README publik `ShinRyu04/Nakroth`.
## Pending Revisions Queue (Local `v1.1.1` — Belum Di-Push ke GitHub)

> Status build lokal terakhir: Windows `nakroth.exe` v1.1.1 lulus semua release unit test + `--smoke-boot` (`2.6 MB RAM`), `target\debug` nihil, `R1`–`R4` + Animasi Perf sudah selesai & diverifikasi lokal. JANGAN push ke GitHub sebelum `R5` (nanti) & ACC user.

- [x] Perf. Smooth GPU Canvas Animations, Lazy Mascot Atlas & Zero-Stutter Adaptive Ticker (`crates/ui/src/scene.rs`, `crates/agent_panel/src/idle.rs`, `crates/nakroth/src/main.rs`, `crates/workspace/src/lib.rs`)
- Ganti 54–60 Taffy `div()` partikel per frame di `AnimatedBackdropState::render_layer` menjadi 1 zero-layout `gpui::canvas()` batch (`window.paint_quad`).
- Lazy-decode `strips` di `MascotRenderAtlas` (potong RAM & waktu decode mascot ~50%), tetap kompatibel dengan `frames_for()`.
- Adaptive ticker (`33ms` ~30 FPS real-`dt` saat animasi/stream/PTY aktif, `65ms` saat mascot aktif, `125ms` idle, `260ms` & `0 FPS` animasi saat window unfocused), hapus stutter page-fault MemTrim 24 detik (ubah jadi 5 menit idle-only), dan otomatis skip DWM Acrylic tak terlihat saat backdrop opaque aktif.
- [x] R1. Original Nakroth Update UX (Topbar Pill + Bottom-Right Toast + In-App Release Ledger) (`crates/workspace/src/chrome.rs`, `crates/workspace/src/updater.rs`, `crates/workspace/src/update_ui.rs`, `crates/workspace/src/settings_and_viewers.rs`, `crates/workspace/src/lib.rs`)
- Tombol `↓ Update` bergaya obsidian-crimson di kanan topbar (+ hover tooltip `Update ready: vX.Y.Z`), floating card pojok kanan bawah beraksen 3px Abyssal Crimson blade (`Changes`, `Install & Restart`, `×`), dan in-app Nakroth Release Ledger (`Installed` vs `Ready` vs `Package`, timeline rilis scrollable, `Install & Restart`, `Check for updates`, `GitHub Releases ↗`, juga bisa dibuka dari `Settings -> About -> Release Ledger`).
- [x] R2. Fix Semua Scroll Container & Popup Macet + PTY TUI Scrollback (`crates/workspace/src/modes_views.rs`, `crates/workspace/src/settings_agents.rs`, `crates/workspace/src/center_views.rs`, `crates/workspace/src/lib.rs`)
- Command Palette (`ScrollHandle`, 80 item, auto-scroll `↑`/`↓`), Thread History Modal (`ScrollHandle`, 45 past sessions), Notification History Popover (`ScrollHandle` + concrete height + stop propagation), BYOK Fetched Models (concrete height + stop propagation), Composer Permission/Effort Popup (concrete height), plus Interactive PTY scrollback pill (`Scrollback -N · Jump to live ↓`) & alternate-screen TUI wheel scroll (`opencode`/`vim`/`less`).
- [x] R3. Fallback Font Monospace di Editor Code, Diff, SQLite, Hex & HUD (`crates/workspace/src/v112_features.rs`, `crates/workspace/src/center_views.rs`, `crates/workspace/src/lib.rs`)
- `resolved_mono_font()` cek sekali via `OnceLock` apakah `JetBrains Mono` terinstall di Windows; otomatis fallback ke `Consolas` bila belum terinstall (macOS `Menlo`, Linux `DejaVu Sans Mono`).
- [x] R4. Sambungkan 3 Helper `v1.1.1` ke UI/Runtime (`crates/workspace/src/sidebar_views.rs`, `crates/workspace/src/center_views.rs`, `crates/workspace/src/modes_views.rs`, `crates/workspace/src/settings_agents.rs`, `crates/workspace/src/persistent_agent.rs`)
- `surface_bg_for()` aktif di Sidebar, Content/Editor, dan Composer; tombol async `Login via agy` (`trigger_agy_acp_login`) aktif di `Settings -> AI Agents`; `FleetWorkerPolicy::build_tool_enforcement_flags()` diteruskan saat spawn worker `claude` di Fleet.
- [x] Kybern Pure-Rust AI Engine, Auto-Scroll, Native Per-Agent Spinners & Universal Thinking (`#1`–`#12`) (`crates/acp_client/src/lib.rs`, `crates/agent_panel/src/chat.rs`, `crates/workspace/src/persistent_agent.rs`, `crates/workspace/src/modes_views.rs`, `crates/workspace/src/lib.rs`)
- `PersistentAgyWorker` upgrade ke persistent `agy acp --stdio` JSON-RPC 2.0 (live `session/set_model`, graceful `session/cancel`, fallback `stream-json`).
- `PersistentProtocolWorker` full Kybern `omp`/`pi` RPC (`--cwd`, `--approval-mode yolo|always-ask`, `OMP_PROFILE`, live `set_model`/`set_thinking_level`, filter Bun stacktrace noise) + OpenCode SQLite lock backoff retry + Codex app-server JSON-RPC parser.
- Pure-Rust Windows Job Object `ProcessTreeGuard` (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) + 180s silent-hang watchdog + prompt queue auto-drain.
- Smart Sticky Auto-Scroll (`↓ Follow` button) + 7 native GPUI `canvas` per-agent vector spinners (Claude, Antigravity, OMP/Pi, Codex, Gemini, OpenCode, BYOK) + universal collapsible `Thought for X.Xs` cards (tanpa duplikasi close-frame) + BYOK `reasoning_effort`, Anthropic `thinking`, Gemini `thinkingConfig`, dan streaming `<think>...</think>` parser + 0 compiler warnings.
- [x] R5. Rombak Total Mobile Companion PWA (Tampilan HP) (`crates/collab_relay/src/lib.rs`, `crates/collab_relay/web/*`) — *Selesai di v1.1.2 (10-Screen OLED Mobile PWA + Custom VPS Relay) & diperkuat di v1.1.3 (SSE `/api/events`, NAT SSH `-p`, Test Tunnel, `/stop`, approval chime/haptics).*
- [x] R6. Push Private GitHub (`ShinRyu04/Nakroth-Private`) + Public Non-Draft Release `v1.1.1` & `v1.1.2` (`ShinRyu04/Nakroth`) — *Disetujui user.*
- [x] R7. Investigasi & Mitigasi Bug Upstream `omp` v19.1.1 (Bun Windows `EUNKNOWN -4094` pada NTFS Junction `~/.omp/plugins/node_modules/*`) (`crates/workspace/src/v113_features.rs`, `crates/workspace/src/settings_agents.rs`) — *Selesai di v1.1.3: deteksi pasif + tombol 1-Klik Repair OMP NTFS Junctions di `Settings -> AI Agents` tanpa menyentuh `pi-provider-factory`.*
- [x] v1.1.3 — Fleet Mode 2.0, Per-Folder Isolated Threads, 4-State Attention, Terminal Pro 2, Multi-Language Import Graph, Mobile SSE + NAT SSH Port, & Editor/SSH QoL (`crates/agent_panel`, `crates/fleet_core`, `crates/studio_canvas`, `crates/settings_core`, `crates/collab_relay`, `crates/host`, `crates/workspace`) — *Staged lokal di `D:\Nakroth\App\dist\release-v1.1.3\` & live di `ShinRyu04/Nakroth` (`v1.1.3`) + GitHub Pages.*
### v1.1.4 — Agent Discovery, Multi-Source MCP & Skills, Creator UI, QoL & Mode Nugas (Completed & Verified Locally — 20/20 Items)

- [x] 1. Codex CLI Full Model Discovery & Strict `config.toml` Parser (`crates/acp_client/src/sync.rs`)
- Baca `~/.codex/models_cache.json` (`models[].slug`, `display_name`, filter `visibility != "hide"`) supaya seluruh katalog model Codex aktif (`gpt-6.2-sol`, `gpt-6.2-astra`, `gpt-6.1-terra`, `gpt-6.1-sol`, `gpt-6-*`, `gpt-5.6-*`) langsung tampil di Model Picker.
- Sinkronkan `supported_reasoning_levels` per model untuk akurasi effort strip (`Minimal/Low/Medium/High/Xhigh`) serta baca custom `[model_providers.*]` (`modelrouter`, `agentrouter`, dll.) di `config.toml`.
- Perketat parser `~/.codex/config.toml` agar tidak menangkap key bertanda kutip non-model dari section lain, tetap pertahankan `model = "..."` aktif di bagian atas & fallback minimal bila cache belum ada.
- [x] 2. Antigravity (`agy`) Live Model Discovery (`crates/acp_client/src/sync.rs`, `crates/workspace/src/persistent_agent.rs`)
- Baca `availableModels` secara live dari respon ACP `agy` saat connect & cache ke `~/.nakroth/agy_models_cache.json` (fallback ke daftar statis bila offline).
- [x] 3. Update Katalog CLI Lain & Tombol Refresh Models (`/v1/models`) (`crates/acp_client/src/sync.rs`, `crates/workspace/src/modes_views.rs`)
- Perbarui daftar default model Copilot, Cursor, Qwen, Kimi, Grok, Native OpenAI/Anthropic/Gemini.
- Tambah tombol ↻ Refresh langsung di Model Picker untuk memuat ulang katalog model & provider aktif.
- [x] 4. Custom Model ID Langsung dari Search Model Picker (`crates/workspace/src/modes_views.rs`)
- Saat user mengetik model ID baru/proxy di kolom search yang belum ada di daftar, tampilkan opsi 1-klik `+ Use custom model "<model-id>"` supaya tidak pernah terblokir katalog statis.
- [x] 5. Rapikan Tombol Login Agent (Khusus OAuth Saja) + Indikator Status Login (`crates/workspace/src/settings_agents.rs`, `crates/acp_client/src/sync.rs`)
- Tampilkan tombol `Login via ...` di tab `AI Agents` & `Connections` khusus agent OAuth: Utama (`agy`, `claude`, `codex`) + Opsional bila terinstall (`gh`/Copilot, `cursor-agent`, `qwen`).
- Hapus tombol login yang tidak relevan di `omp`, `pi`, `opencode`, `hermes`, `kimi`, `grok`, `aider`, `goose`, dan `gemini`.
- Tambah deteksi status auth lokal (`~/.codex/auth.json`, `~/.claude/.credentials.json`, dll.) untuk menampilkan badge `Signed in` vs `Not signed in`.
- [x] 6. 1-Command Deploy Website ke GitHub Pages (`D:\Nakroth\Website\package.json`, `D:\Nakroth\Website\scripts\deploy-gh-pages.mjs`)
- Tambah script `npm run deploy:gh-pages` (terverifikasi `--dry-run` build `--mode gh-pages` & validasi `dist/index.html` + `dist/404.html`).
- [x] 7. Paste Screenshot (`Ctrl+V`) & Drag-and-Drop Gambar/File ke Composer AI (`crates/workspace/src/v114_features.rs`, `crates/workspace/src/lib.rs`)
- Pure-Rust Win32 FFI `CF_DIB` clipboard image capture (`<5ms`, tanpa spawn PowerShell) di `paste_clipboard_image_to_ai()` + drag-and-drop file ke Composer.
- [x] 8. Per-Project Default Agent, Model & Effort Memory (`crates/settings_core/src/lib.rs`, `crates/workspace/src/v114_features.rs`, `crates/workspace/src/lib.rs`)
- Setiap folder workspace otomatis menyimpan & merestore `ProjectAgentPref` (`agent_key`, `model_id`, `effort`) di `settings.json` saat pindah workspace.
- [x] 9. Agent & Environment Diagnostics (`Doctor`) di `Settings → AI Agents` (`crates/workspace/src/settings_agents.rs`, `crates/acp_client/src/sync.rs`)
- Tombol 1-klik Run Diagnostics cek seluruh CLI terinstall, status login OAuth, Ollama, MCP multi-sumber, dan total Skills + tombol aksi cepat *Sign in*.
- [x] 10. Auto-`/compact` Threshold (80%) + Popover Breakdown Token/Cost (`crates/settings_core/src/lib.rs`, `crates/workspace/src/v114_features.rs`, `crates/workspace/src/modes_views.rs`)
- Persisted `auto_compact_enabled` & `auto_compact_threshold_pct` (80%) + pill token/cost interaktif di header Composer (`In / Out / Cached / Est. Cost` + toggle `Auto /compact 80%`).
- [x] 11. 1-Click Export Thread ke Markdown (`.md` / Copy Summary) (`crates/workspace/src/v114_features.rs`, `crates/workspace/src/modes_views.rs`)
- Tombol Export .md di header thread untuk menyimpan percakapan + daftar file berubah ke `.nakroth/exports/thread-*.md` sekaligus copy ke clipboard.
- [x] 12. Document & Study Suite — Mode Nugas (`PDF`, `Word .docx`, `Excel .xlsx`, `PowerPoint .pptx`) (`crates/flux_viewers/src/study_suite.rs`, `crates/workspace/src/v114_features.rs`)
- Native pure-Rust reader untuk PDF (FlateDecode + per-halaman + `Ctrl+F` search), Word `.docx` terstruktur (heading/bullet/tabel), Excel `.xlsx` multi-sheet, dan PowerPoint `.pptx` (slide + speaker notes).
- Auto-buka `.pdf`/`.docx`/`.xlsx`/`.pptx` di Study Suite + tombol Ask AI about this doc + 1-Klik Export Editor → `.docx` & Export Editor → `.pdf` (pure Rust valid OOXML & PDF 1.4).
- [x] 13. Academic & Writing Toolkit (Word/Page Counter, Sitasi & Template Nugas) (`crates/flux_viewers/src/study_suite.rs`, `crates/workspace/src/statusbar_items.rs`, `crates/workspace/src/v114_features.rs`)
- Live `words · ~pg · read` di status bar untuk `.md`/`.flux`/`.txt`/`.docx`/`.pdf` + Citation Builder (APA 7, IEEE, MLA 9, Chicago) + 5 Template 1-Klik (Makalah, Laporan Praktikum, Proposal/Skripsi, Surat Resmi, CV).
- [x] 14. Multi-Document Local RAG ("Tanya 1 Folder Materi / Jurnal") (`crates/power_studios/src/rag_fts5.rs`, `crates/workspace/src/v114_features.rs`)
- `HybridRagIndex::index_study_folder()` + `search_study_folder_cited()` mengindeks folder PDF/DOCX/XLSX/PPTX/MD per halaman/slide/sheet & menghasilkan kutipan `[filename · Page/Slide/Sheet]` ke Composer.
- [x] 15. Web Article & YouTube Link Clipper ke Context AI / Catatan Markdown (`crates/flux_viewers/src/study_suite.rs`, `crates/workspace/src/v114_features.rs`)
- `clip_url_to_markdown()` menarik teks bersih artikel web/arXiv & transkrip YouTube (`yt-dlp` / HTTP fallback) langsung ke `clipped-note.md` + prompt ringkasan AI.
- [x] 16. Render Rumus Matematika (LaTeX `...`) & Diagram Mermaid di Preview + Export (`crates/flux_viewers/src/study_suite.rs`)
- `render_latex_math_pretty()` & `prettify_inline_math()` merender simbol LaTeX/pecahan/akar/pangkat ke Unicode matematis bersih di preview & export `.docx`/`.pdf`.
- [x] 17. Full Multi-Source MCP Discovery Scanner & Dynamic Filter Pills (`crates/acp_client/src/sync.rs`, `crates/workspace/src/settings_agents.rs`)
- `scan_discovered_mcp_servers()` diperluas ke 8 sumber (Claude Code, Codex CLI, Antigravity, OpenCode, OMP, Cursor, Hermes, Workspace — terverifikasi live mendeteksi 38 MCP server di 7 sumber!) + filter pill dinamis + form inline + Add MCP Server ke `.mcp.json`.
- [x] 18. Pindahkan & Upgrade Skills Explorer ke Tab `MCP & Skill` + Hapus Sisa Teks `claude.ai` (`crates/workspace/src/settings_agents.rs`)
- Skills Explorer interaktif dipindah ke tab MCP & Skill (search, filter sumber, klik langsung buka `SKILL.md` di editor, install `nakroth skill` — terverifikasi live mendeteksi 623 skills!) + teks `claude.ai` dibersihkan total.
- [x] 19. Perbesar & Rapikan Sidebar Menu Kiri Mode Kreator (`crates/workspace/src/creator_labs.rs`)
- Rail kiri Kreator diperbesar menjadi `260px`, tinggi tombol `36px`, ikon `16px`, teks `13px`, header grup `10.5px`, padding lapang.
- [x] 20. Polish UX Kartu `Koneksi per agen` (Auto-Close Settings & Clean Copy) (`crates/workspace/src/settings_agents.rs`)
- Tambah `this.settings_open = false` saat klik `Masuk via ...`, hapus sebutan `Gemini`, dan perjelas kontras tombol `+ Tambah koneksi API`.
### v1.2.0 — Nakroth Craft Engine (Native Pure-Rust `Study → Build → Check → Ready` — Completed & Verified Locally, C1–C5)

- [x] C1. Crate `crates/craft_engine` & Per-Project Craft Workspace (`crates/craft_engine/src/lib.rs`)
- Struktur project terisolasi (`craft.json`, `capture/`, `app/`, `checks/`, `evidence/`, `inbox/`), state machine Study → Build → Check → Ready, bounded refine loop, dan `CommandApprovalDecision` (`AllowOnce`, `AlwaysAllowInProject`, `Deny`).
- [x] C2. Mode Simple Craft UI & Command Approval Cards (`crates/workspace/src/v114_features.rs`, `crates/workspace/src/statusbar_items.rs`, `crates/workspace/src/lib.rs`)
- Layar Nakroth Craft ("What do you want to make?") dengan selector target (`Website / Desktop App / Game / Existing Folder`), toggle Clean Room vs Deep, 4-step progress bar, Similarity Score, kartu Command Approval, dan tombol ke Advanced Workbench.
- [x] C3. Website Capture & 3-Viewport Visual/Layout Diff Engine (`Study` & `Check`) (`crates/craft_engine/src/web_capture.rs`)
- Capture 3 viewport (`1440x900`, `768x1024`, `390x844`) dengan deteksi otomatis headless Chrome/Edge + ekstraktor warna/font/heading Clean Room + pure-Rust pixel/region similarity scorer & auto-refine prompt generator.
- [x] C4. Structured Evidence Ledger (Paged) & Dual-Surface CLI + MCP Server (`nakroth-cli mcp`) (`crates/craft_engine/src/evidence.rs`, `crates/craft_engine/src/mcp_server.rs`, `crates/cli_shim/src/main.rs`)
- `EvidenceLedger` ber-confidence/coverage/paging + JSON-RPC 2.0 stdio MCP Server (`nakroth-cli mcp`) & CLI (`nakroth-cli commands`, `nakroth-cli doctor`, `nakroth-cli rebuild`) terverifikasi live (7 tools + Chrome & Ghidra terdeteksi).
- [x] C5. Deep Inspection Engine (App, Mobile & Game Craft) (`crates/craft_engine/src/deep_inspect.rs`)
- Inspektor pure-Rust untuk Electron `.asar`, Java `.jar`/`.apk`, `.NET` CLR, PE/ELF/Mach-O (entropy, sections, strings), SQLite, direktori game Unity/Unreal/Godot, plus deteksi & builder perintah Ghidra headless (`analyzeHeadless`).
- *Verifikasi lokal penuh: `79/79` release unit tests PASS (8 crates), `0` workspace warnings, `nakroth.exe --smoke-boot` (`NAKROTH_SMOKE_BOOT_OK RAM: 2.7 MB`), `target\debug` bersih, `phrases_id.json` & `phrases_zh.json` 503 frasa sinkron.*

## v1.1.13 — Source Control and extension checks

- [x] Workspace-scoped Git status, untracked file entries, staged/working snapshot diffs, scoped stash, and outside-staged commit guard: `cargo test --release -j 2 -p git_ui --offline` passed 9/9.
- [x] Installed Git Graph 1.30.0 integration test activated the extension, opened a webview, and requested repository data. `vsix_ext` suite passed 17/17. The rendered graph and every extension category still need manual runtime validation.
- [x] Windows release build and `--smoke-boot` passed for 1.1.13; a desktop test window opened successfully. Detailed Source Control interaction remains unverified.

## v1.1.13 — Floating update dialog (implementation; runtime verification pending)

> Update Center now opens as a floating dialog and requests complete release notes for the tag named by `latest.json`. Code paths are in place; UI and network runtime checks remain open.

- [ ] Topbar update indicator, update toast, and Settings → About should open the dialog over the current editor; check all three entries and closing behavior in the final desktop build.
- [x] Release notes lookup targets one latest tag and no longer truncates the response to five lines (`updater.rs`); this is a source-level implementation check, not a live GitHub response check.
- [ ] Verify short and long release notes scrolling and `Install & Restart`, `Check for updates`, and `GitHub Releases` actions in the UI.
- [ ] Verify the current-version state without showing historical entries.

## BYOK Tool-Calling Audit (Catatan Masalah Terbuka, Belum Diperbaiki)

> Audit statis. Jalur native Anthropic/Gemini/Responses dan Fleet BYOK untuk worktree mengiklankan schema tool dan meneruskan hasil ke model dalam loop terbatas. Anthropic JSON non-stream mempertahankan blok tool, dan Gemini menggabungkan beberapa functionResponse dalam satu pesan. Fleet tanpa worktree tetap memakai jawaban satu request tanpa tool. Seluruh jalur masih memakai curl; tidak ada compile atau tes provider runtime.

- [ ] B1. Anthropic, Gemini, dan OpenAI Responses kini mengirim schema native dari daftar tool OpenAI-compatible dan memproses balasan tool melalui `run_local_tool` dalam loop terbatas. Anthropic mempertahankan blok thinking/signature saat tool continuation; perlu uji provider nyata untuk payload, multi-call, dan cancel.
- [ ] B2. Executor native OpenAI-compatible digunakan kembali pada Anthropic/Gemini/Responses dengan keluaran tool maksimal 4.000 karakter dan gambar maksimal 2 MB; belum ada uji runtime lintas format.
- [ ] B3. Fleet worker BYOK di worktree mengirim schema native OpenAI-compatible, Anthropic, Gemini, dan Responses; menjalankan read/list/grep/edit/write melalui helper dengan pemeriksaan path. Loop dikonfigurasi hingga 8 request/8 call per respons, tetapi batas `step == 7` mengakhiri eksekusi tool sebelum putaran terakhir. Cancel menahan call berikutnya tetapi request curl aktif bisa menunggu 180 detik. Perlu uji provider, batas loop, cancel, dan patch edit nyata.
- [ ] B4. Seluruh request BYOK bergantung pada `curl.exe`/`curl` di PATH; bila curl tidak ada langsung muncul `BYOK curl error`. Workspace belum memiliki dependensi HTTP Rust untuk fallback; perlu implementasi transport yang teruji sebelum klaim selesai.
- [ ] B5. Tag `<tool_call>` masih menjadi fallback teks pasca-respons dan tidak melanjutkan model dalam turn yang sama. Native tool loop sekarang tersedia untuk Anthropic/Gemini/Responses tetapi perlu uji runtime.
## Context Window Meter Audit (Catatan Masalah Terbuka, Belum Diperbaiki)

> Audit v1.1.12 (2026-12-12): default unknown (`0`), inferensi model dibatasi pada ID yang eksplisit/dikenali, tabel kapasitas disatukan, dan metadata model dari katalog dapat disimpan. Release CI v1.1.12 berhasil build lintas platform; uji kapasitas provider nyata dan perilaku meter saat berpindah model masih terbuka.

- [x] W1. Default kapasitas meter dan node Fleet sekarang `0` (unknown), bukan `200_000`; UI menampilkan `/?` sampai kapasitas tersedia (`companion_bar.rs`, `fleet_core/src/lib.rs`). Diverifikasi dari source v1.1.12; uji provider nyata tetap dicatat di W2/W6.
- [ ] W2. Kapasitas bisa dibaca dari `contextWindow` / `context_window_max` / `context_window` pada usage, `modelUsage` model aktif, dan beberapa metadata model katalog. Bila provider tidak mengirim ukuran di semua jalur tersebut, kapasitas tetap unknown; perlu uji provider nyata termasuk OMP/OpenCode/BYOK.
- [x] W3. Inferensi luas dari nama model telah dibuang: hanya ID dengan `[1m]`/`[1000k]` atau keluarga Claude tertentu yang menghasilkan kapasitas, model lain `0` (unknown); kapasitas yang dilaporkan provider diutamakan. Tes `parses_claude_model_usage_real_context_window_and_infers_model_capacities` lulus pada v1.1.12.
- [x] W4. `chat_core::model_context_window` sekarang menggunakan `acp_client::infer_context_window_for_model`; tabel hardcoded kedua yang berbeda telah dihapus (`chat_core/src/lib.rs`).
- [x] W5. Koneksi API kini menyimpan `fetched_context_windows` dan `context_window_overrides` per model di samping daftar nama; metadata kapasitas katalog yang tersedia dapat dipakai dan disimpan (`settings_core/src/lib.rs`, `acp_client/src/sync.rs`, `workspace/src/lib.rs`). Tes `connection_context_is_scoped_and_backward_compatible` lulus. Provider yang tidak mengirim metadata tetap unknown; uji provider nyata di W2/W6.
- [ ] W6. Jalur BYOK kini membaca kapasitas dari usage provider, metadata katalog, atau override tersimpan, bukan otomatis mengirim tebakan nama model. Bila usage tidak memuat kapasitas, `context_window_for_usage` mengembalikan `0`; validasi meter dan prioritas saat berganti model/provider masih diperlukan.
- [ ] W7. Kapasitas kini juga dapat berasal dari metadata katalog dan override per koneksi, selain laporan langsung provider. Nilai override berasal dari pengguna; keakuratan metadata lintas provider, pergantian model, dan fallback unknown masih perlu diverifikasi di runtime.
## Context Payload Bloat Audit (Catatan Masalah Terbuka, Belum Diperbaiki)

> Audit v1.1.12 (2026-12-12): output `run_command` dibatasi 8.000 karakter, hasil tool berikutnya 4.000 karakter, dan screenshot maksimal 2 MB per gambar. Release CI sudah build lintas platform; budget total payload/multi-step dan provider runtime belum diverifikasi.

- [ ] T1. Setiap step BYOK OpenAI-format mengirim ulang SELURUH `messages` (history + hasil tool sebelumnya), loop tool hingga 12 step (`crates/workspace/src/lib.rs`) — output lama ikut terkirim berulang kali.
- [x] T2. Hasil gabungan stdout/stderr `run_command` sekarang dipotong menjadi 8.000 karakter sebelum masuk ke respons tool (`workspace/src/lib.rs`); role tool kemudian dibatasi 4.000 karakter. Pemakaian memori saat menangkap output dan budget total multi-step masih terbuka di T1/T3.
- [ ] T3. Respons tool teks kini dibatasi 4.000 karakter dan screenshot PNG maksimal 2 MB per gambar; gambar ditambahkan sebagai pesan user setelah tool selesai. Belum ada budget gabungan untuk semua hasil/gambar/step, dan gambar lama dapat ikut terkirim ulang pada request berikutnya. Perlu uji payload multi-step.
- [ ] T4. History BYOK dibatasi hanya 36 turn / 64.000 karakter dengan clip per pesan 8.000 karakter (`crates/workspace/src/lib.rs`).

## AI Message Send & Prompt Queue Audit (Catatan Masalah Terbuka, 11 Desember 2026)

> Implementasi awal ada pada queue payload/thread asal, routing stream BYOK, error event, dan watchdog. Release CI v1.1.12 telah build; reproduksi runtime lintas provider belum dilakukan, sehingga checklist ini tetap terbuka. Q1 semula salah karena pencarian hanya mencakup `workspace/src`.

- [ ] Q1. **Queue tertahan ketika thread asal tidak terbuka:** ticker di `crates/nakroth/src/main.rs` sudah memanggil `maybe_dispatch_queued_prompt`; klaim sebelumnya tentang tidak adanya callsite salah. Dispatcher kini menjaga prompt bila gagal terkirim dan menjalankan item hanya ketika thread asal aktif. UI menjelaskan syarat itu. Verifikasi transisi idle, kegagalan pengiriman, dan penghapusan thread belum dijalankan.
- [ ] Q2. **Queue global dan identitas asal:** `QueuedPrompt` menyimpan teks, lampiran, pool Chat/Editor, thread ID, dan project path, termasuk prompt mobile dan `/compact`. Dispatch hanya ke thread asal dalam project asal ketika aktif; UI queue dan tombol Clear hanya menampilkan/menghapus project aktif, dan penghapusan thread membuang queue milik project itu. Perubahan konfigurasi provider selama menunggu masih perlu divalidasi.
- [ ] Q3. **Draft dan lampiran:** queue menyimpan lampiran bersama teks, membersihkan composer setelah enqueue, dan dispatcher memulihkan draft/lampiran pengguna setelah mencoba send. Perlu uji runtime termasuk slash command dan Run Now.
- [ ] Q4. **Kesalahan stream:** jalur Claude, agy, protocol, BYOK, dan watchdog mengirim `AcpStreamEvent::Error` serta toast status. Sekarang Error membuat kartu kesalahan persisten di transcript; masih perlu uji runtime lintas provider.
- [ ] Q5. **Routing BYOK:** stream, usage, hasil tool, dan sinkronisasi sekarang memakai thread ID yang ditangkap saat send. Perlu uji pindah thread di tengah stream, terutama fallback tag tool dan notifikasi.
- [ ] Q6. **Watchdog 180 detik:** error sekarang ditargetkan ke thread worker. Masih perlu uji ketika menunggu tool/izin dan ketika worker benar-benar hang; timeout tidak boleh memutus kerja sah.
- [ ] Q7. **Target thread hilang:** `apply_event_to_target` kini mencatat dan membuang event untuk ID yang tidak ada. Perlu uji lifecycle hapus/pindah thread dan pastikan ID kosong tidak menjadi fallback berbahaya.

## Kartu edit tool dan diff di panel AI kanan (laporan pengguna, 11 Desember 2026)

- [ ] E1. Aktivitas edit AI dan pratinjau diff sebelumnya tidak muncul di panel AI kanan. Kartu edit sekarang dikecualikan dari pengelompokan otomatis dan dipetakan ke kategori edit; panel menampilkan patch sungguhan saat provider mengirimnya. Perlu uji visual dan provider tanpa patch.
- [ ] E2. Parser event CLI kini mengekstrak unified patch provider dan mengeluarkan kartu Codex `file_change`; BYOK local write/edit membuat patch terbatas dari isi sebelum/sesudah file. Kasus tanpa patch tetap tanpa diff. Jalur provider lain dan UI harus diuji sebelum ditandai selesai.

## `/compact` lintas provider (temuan baru, implementasi awal 11 Desember 2026)

- [ ] C1. Saat CLI terpasang, `send_ai_prompt` semula melewatkan `/compact` sebagai prompt biasa; hanya fallback tanpa CLI yang memanggil `compact_current_thread_real`. Sekarang perintah persis `/compact` ditangani sebelum pembuatan pesan user untuk semua provider, dan shortcut saat turn aktif masuk queue. Perlu validasi runtime untuk Claude, agy, protocol, BYOK, dan Fleet.
- [ ] C2. Pemadatan lokal merangkum blok lama, menyimpan blok terbaru, melepaskan sesi eksternal/worker, dan mengirim ringkasan handoff bersama permintaan berikutnya ketika sesi CLI baru dimulai. Ringkasan saat ini bersifat ekstraktif (baris awal), sehingga ketelitian konteks perlu diuji sebelum dinyatakan setara dengan pemadatan native provider.
- [ ] C3. Auto compact kini menunggu kapasitas context yang diketahui (`max_tokens > 0`). Queue `/compact` dianggap selesai meskipun jumlah blok berkurang setelah pemadatan. Masih perlu uji threshold dan queue berulang.

**Rencana verifikasi saat perbaikan diizinkan:** jalankan dua prompt berurutan saat AI masih bekerja; kirim queue dari Chat lalu berpindah ke Editor/thread lain; ketik draft dan pasang lampiran ketika queue menunggu; uji error stream, perpindahan thread BYOK, serta timeout/izin pada provider CLI. Pastikan setiap prompt tepat satu kali ke thread asal, draft/lampiran tidak berpindah, error bukan jawaban AI, dan queue lanjut atau memberi alasan jelas bila gagal.

## Terminal input and scroll (11 Desember 2026)

> Perubahan terminal sudah ikut build release CI v1.1.12, tetapi pemeriksaan TUI interaktif primary/split/Fleet belum dilakukan. Klaim Ctrl+Shift+huruf di bawah perlu perbaikan implementasi.

- [ ] Caps Lock: Windows ASCII terminal input now checks the OS toggle state when GPUI supplies a matching one-character key; composed and non-US characters retain GPUI's text. Verify with Caps Lock on/off and Shift in primary, split, and Fleet terminals.
- [ ] Ctrl+Shift: shortcut pencarian/copy dan pemilihan PTY Fleet sudah diubah, tetapi encoder Kitty saat ini hanya membedakan modified Enter; Ctrl+Shift+huruf masih jatuh ke control byte Ctrl biasa (`pty_terminal.rs`). Implementasi dan uji interaktif TUI/copy-paste masih diperlukan.
- [ ] Wheel: primary/split PTY scrollback and alternate-screen SGR mouse reporting use bounded wheel delta instead of a fixed 4-line step. Verify touchpad and mouse on primary and alternate screens.

## Static changes pending runtime checks

- [ ] BYOK local write/edit tool output now includes a bounded unified patch based on actual pre/post file contents, or no diff when contents cannot safely be compared. Patch parser and edit cards have static parse checks only.
- [ ] Responses mengekstrak `output[].content[]` dan Gemini membaca `usageMetadata`; tool loop native Anthropic/Gemini/Responses telah dipasang secara statis. Anthropic JSON non-stream, multi-tool Gemini, dan Fleet HTTP worktree tool loop telah diperbaiki statis; kompatibilitas provider serta visualisasi edit Fleet tetap terbuka.
- [ ] `/compact` keeps up to 360 characters of each recent event and carries forward the prior compacted summary; short threads still skip destructive compaction. Provider/runtime checks remain open.
- [x] `.github/workflows/static-review.yml` triggers on branch pushes and checks committed patch whitespace without compilation. Push `698d3da` completed successfully in GitHub Actions (run 48704055631); push `6a9e59a` also succeeded (run 48705235635).
