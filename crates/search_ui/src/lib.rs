pub mod global_search;

use gpui::{div, prelude::*, px, Div, Rgba};
use keymap_core::KeymapRegistry;
use search::{fuzzy_filter_paths, parse_palette_query, PaletteMode};
use theme_core::NakrothTheme;
use ui::{h_flex, kbd_badge, v_flex};

#[derive(Debug, Clone)]
pub struct PaletteItem {
    pub title: String,
    pub subtitle: String,
    pub action_id: Option<String>,
    pub shortcut: Option<String>,
    pub target_line: Option<usize>,
    pub matched_indices: Vec<usize>,
}

pub struct CommandPaletteState {
    pub open: bool,
    pub raw_query: String,
    pub selected_index: usize,
    pub mru_files: Vec<String>,
    pub workspace_files: Vec<String>,
    pub active_symbols: Vec<(String, String, usize)>,
    /// Extra commands contributed by installed `.vsix` extensions: `(command_id, display_title)`.
    pub extra_commands: Vec<(String, String)>,
}

impl Default for CommandPaletteState {
    fn default() -> Self {
        Self {
            open: false,
            raw_query: String::new(),
            selected_index: 0,
            mru_files: Vec::new(),
            workspace_files: Vec::new(),
            active_symbols: Vec::new(),
            extra_commands: Vec::new(),
        }
    }
}

/// Extracts lightweight structural symbols (`fn`, `struct`, `enum`, `trait`, `impl`, `class`, `function`, `def`, `interface`) from a buffer.
pub fn extract_file_symbols(source: &str) -> Vec<(String, String, usize)> {
    let mut out = Vec::new();
    for (idx, raw_line) in source.lines().enumerate() {
        let tr = raw_line.trim();
        let line_no = idx + 1;
        let prefixes = [
            ("pub async fn ", "fn"),
            ("pub fn ", "fn"),
            ("async fn ", "fn"),
            ("fn ", "fn"),
            ("pub struct ", "struct"),
            ("struct ", "struct"),
            ("pub enum ", "enum"),
            ("enum ", "enum"),
            ("pub trait ", "trait"),
            ("trait ", "trait"),
            ("impl ", "impl"),
            ("export async function ", "function"),
            ("export function ", "function"),
            ("async function ", "function"),
            ("function ", "function"),
            ("export class ", "class"),
            ("class ", "class"),
            ("export interface ", "interface"),
            ("interface ", "interface"),
            ("async def ", "def"),
            ("def ", "def"),
        ];
        for (pref, kind) in prefixes {
            if let Some(rest) = tr.strip_prefix(pref) {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':' || *c == '<' || *c == '>')
                    .collect();
                if !name.is_empty() {
                    out.push((name, kind.to_string(), line_no));
                }
                break;
            }
        }
    }
    out
}

/// Built-in VS Code-style Omni-Command Palette actions (Fase 113: 125+ unified actions across all crates & Power Studios).
pub fn builtin_palette_commands() -> Vec<(&'static str, &'static str, Option<&'static str>)> {
    vec![
        // Preferences & Settings
        ("Preferences: Open Settings", "workspace::OpenSettings", Some("Ctrl+,")),
        ("Preferences: Color Theme Gallery", "workspace::OpenThemeSettings", None),
        ("Preferences: Keyboard Shortcuts", "workspace::OpenShortcutsSettings", None),
        ("Preferences: AI Agents & ACP", "workspace::OpenAgentsSettings", None),
        ("Preferences: Appearance & Lokheim Backdrop", "workspace::OpenThemeSettingsBackdrop", None),
        ("Preferences: Export .nakroth-profile Bundle", "studio.profile_export", None),
        ("Preferences: Open Interactive Onboarding & MANUAL.flux", "studio.onboarding", None),
        ("Preferences: Multi-Language i18n Matrix Studio", "studio.i18n_matrix", None),
        ("Preferences: Visual Theme Builder & WCAG Checker", "studio.theme_builder", None),
        // File & Project
        ("File: Open Folder...", "workspace::OpenFolder", Some("Ctrl+O")),
        ("File: New File", "workspace::NewFile", Some("Ctrl+N")),
        ("File: New Folder", "workspace::NewFolder", None),
        ("File: Save Active File", "workspace::SaveFile", Some("Ctrl+S")),
        ("File: Close Active Tab", "workspace::CloseActiveTab", Some("Ctrl+W")),
        ("File: Close Other Tabs", "workspace::CloseOtherTabs", None),
        ("File: Close Tabs to the Right", "workspace::CloseTabsToRight", None),
        ("File: Switch Project...", "workspace::ToggleProjectMenu", None),
        ("File: Quick Open Workspace File", "workspace::QuickOpenFile", Some("Ctrl+P")),
        ("File: Reveal Active File in OS Explorer", "workspace::RevealActiveFile", None),
        ("File: Copy Active File Path", "workspace::CopyActiveFilePath", None),
        // Editor & Navigation
        ("Editor: Toggle Line Comment", "editor::ToggleLineComment", Some("Ctrl+/")),
        ("Editor: Select All", "editor::SelectAll", Some("Ctrl+A")),
        ("Editor: Split Editor Right", "editor::SplitRight", Some("Ctrl+\\")),
        ("Editor: Toggle Markdown / Document Preview", "editor::TogglePreview", None),
        ("Editor: Toggle Word Wrap", "editor::ToggleWordWrap", Some("Alt+Z")),
        ("Editor: Toggle Minimap", "editor::ToggleMinimap", None),
        ("Editor: Toggle Line Numbers", "editor::ToggleLineNumbers", None),
        ("Editor: Find in File", "editor::Find", Some("Ctrl+F")),
        ("Editor: Go to Line...", "palette::", Some("Ctrl+G")),
        ("Editor: Go to Symbol in File...", "palette:@", Some("Ctrl+Shift+O")),
        ("Editor: Toggle Vim / Helix Modal Editing", "editor::ToggleVimMode", None),
        ("Editor: Analyze AST CodeLens & Cyclomatic Complexity", "studio.codelens", None),
        ("Editor: Cyclomatic Complexity Report", "studio.complexity", None),
        ("Editor: AST Structural Search & Replace (SSR)", "studio.ast_ssr", None),
        // View, Modes, Zoom & HUD
        ("View: Editor Mode", "workspace::ModeEditor", None),
        ("View: Fleet Mode (Multi-Agent DAG)", "workspace::ModeFleet", None),
        ("View: AI Chat Mode", "workspace::ModeChat", None),
        ("View: Creator Mode", "workspace::ModeCreator", None),
        ("View: Analytics & Token Usage", "workspace::OpenAnalytics", None),
        ("View: Toggle Left Sidebar", "workspace::ToggleLeftDock", Some("Ctrl+B")),
        ("View: Toggle Integrated Terminal", "workspace::ToggleBottomDock", Some("Ctrl+`")),
        ("View: Toggle Right AI Panel", "workspace::ToggleRightDock", Some("Ctrl+J")),
        ("View: Toggle Distraction-Free Zen Mode", "view::ToggleZenMode", Some("Ctrl+K Z")),
        ("View: Zoom In Global UI Scale", "view::ZoomIn", Some("Ctrl+=")),
        ("View: Zoom Out Global UI Scale", "view::ZoomOut", Some("Ctrl+-")),
        ("View: Reset Global UI Scale (100%)", "view::ZoomReset", Some("Ctrl+0")),
        ("View: Toggle 120FPS Frame-Time Sparkline HUD", "view::TogglePerfHud", None),
        ("View: Focus Explorer Sidebar", "view::FocusExplorer", None),
        ("View: Focus Source Control Sidebar", "view::FocusSourceControl", None),
        ("View: Focus Debug & Tests Sidebar", "view::FocusDebugTests", None),
        ("View: Focus Extensions (.vsix) Sidebar", "view::FocusExtensions", None),
        ("View: Focus Skills & MCP Sidebar", "view::FocusSkillsMcp", None),
        ("View: Focus Autonomous Todo Board", "view::FocusTodoBoard", None),
        ("View: Focus Inbox & Attention Center", "view::FocusInbox", None),
        ("View: Explorer Tree Mode", "view::ExplorerTree", None),
        ("View: Explorer Miller Columns Mode", "view::ExplorerColumns", None),
        ("View: Explorer Grid Mode", "view::ExplorerGrid", None),
        ("Window: Cycle Windows 11 Acrylic / Mica Blur", "workspace::CycleWindowBlur", None),
        // Search
        ("Search: Find in Files (Ripgrep)", "workspace::FocusGlobalSearch", Some("Ctrl+Shift+F")),
        ("Search: Local FTS5 Hybrid RAG Codebase Index", "studio.rag_fts5", None),
        ("Search: Reindex FTS5 Hybrid RAG Database", "studio.rag.reindex", None),
        // Git & Diff
        ("Git: Refresh Status & Worktrees", "workspace::RefreshWorkspace", None),
        ("Git: Open Visual Commit Graph", "git::OpenGraph", None),
        ("Git: Toggle Side-by-Side vs Unified Diff", "git::ToggleSideBySideDiff", None),
        ("Git: Visual Git Bisect Bug-Hunting Wizard", "studio.git_bisect", None),
        ("Git: GitHub / GitLab Pull Requests & CI Actions", "studio.github.prs", None),
        // Terminal & Ports
        ("Terminal: Focus Integrated Streaming Terminal", "terminal::Focus", None),
        ("Terminal: Clear Terminal Scrollback", "terminal::Clear", None),
        ("Terminal: Kill Running Shell Process (Ctrl+C)", "terminal::KillProcess", None),
        ("Terminal: Switch Shell Profile to PowerShell", "terminal::ProfilePowerShell", None),
        ("Terminal: Switch Shell Profile to CMD", "terminal::ProfileCmd", None),
        ("Terminal: Switch Shell Profile to Git Bash", "terminal::ProfileGitBash", None),
        ("Terminal: Show Listening Ports", "terminal::ShowPorts", None),
        ("Terminal: Show Problems Panel", "terminal::ShowProblems", None),
        ("Terminal: Show Output Channels", "terminal::ShowOutput", None),
        // AI, Memory, Arena & Mascot
        ("AI: New Agent Thread", "workspace::NewAiThread", None),
        ("AI: Paste Image from Clipboard", "workspace::PasteAiImage", Some("Ctrl+V")),
        ("AI: Stop Active Agent Turn", "workspace::StopAiAgent", Some("Esc")),
        ("AI: Compact Active Thread Context (/compact)", "ai::CompactThread", None),
        ("AI: Agent Memory Bank & /learn Rule Engine", "studio.memory_bank", None),
        ("AI: Record New /learn Preference Rule", "studio.memory.learn", None),
        ("AI: Multi-Model AI Arena (Parallel Race)", "studio.model_arena", None),
        ("AI: Start Arena Side-by-Side Diff Race", "studio.arena.race", None),
        ("AI: Prompt Library & Parameterized Templates", "studio.prompt_library", None),
        ("AI: Visual Redline Screen Annotation Builder", "studio.redline", None),
        ("AI: Scheduled Automation & Cron Runner", "studio.cron_runner", None),
        ("Mascot: Open Nakroth Gallery & 48-Line Voice Soundboard", "mascot::ToggleSoundboard", None),
        ("Mascot: Switch Skin to Dimension Breaker (Yuki Kaji JP)", "mascot::SkinDimensionBreaker", None),
        ("Mascot: Switch Skin to Default Executioner (AoV)", "mascot::SkinExecutioner", None),
        ("Mascot: Stop Playing Voice Audio", "mascot::StopVoice", None),
        // Backend, API, DB & DevOps Studios (Batch 2)
        ("Studio: HTTP / GraphQL & .http API Client", "studio.http_api", None),
        ("Studio: Import cURL into HTTP Studio", "studio.http.import_curl", None),
        ("Studio: GraphQL Query Runner", "studio.graphql", None),
        ("Studio: Multi-Engine Database & EXPLAIN Index Advisor", "studio.db_explain", None),
        ("Studio: Database Connections Registry", "studio.db.connections", None),
        ("Studio: SQL Query Plan Index Advisor", "studio.db.index_advisor", None),
        ("Studio: Docker Container & Image Cockpit", "studio.docker", None),
        ("Studio: Docker Containers List", "studio.docker.containers", None),
        ("Studio: Docker Images Explorer", "studio.docker.images", None),
        ("Studio: .env Vault Camouflage & Secret Leak Guard", "studio.env_vault", None),
        ("Studio: .env vs .env.example Diff Sync", "studio.env.diff", None),
        ("Studio: Pre-Commit Secret Leak Scanner", "studio.env.secret_scan", None),
        ("Studio: Port Forwarding & Public Dev Tunnels", "studio.port_tunnels", None),
        ("Studio: SSH Remote Port Bridge (-L/-R)", "studio.ssh.tunnel", None),
        ("Studio: Cloudflared / Ngrok Quick Dev Tunnel", "studio.dev_tunnel", None),
        // Security, CyberChef & Binary RE (Batch 2)
        ("Security: CyberChef Swiss-Army Knife", "studio.cyberchef", None),
        ("Security: JWT Header & Expiry Debugger", "studio.cyberchef.jwt", None),
        ("Security: Regex Capture Test Lab", "studio.cyberchef.regex", None),
        ("Security: JSON to Rust Struct Generator", "studio.cyberchef.json_rust", None),
        ("Security: Native Binary RE Suite (PE/ELF/WASM)", "studio.binary_re", None),
        ("Security: Shannon Entropy Packer Detector", "studio.binary.entropy", None),
        ("Security: Binary ASCII/UTF-16 Strings Extractor", "studio.binary.strings", None),
        ("Security: SAST Static Security Auditor & CVSS 3.1", "studio.sast_cvss", None),
        ("Security: Run Workspace SAST Vulnerability Scan", "studio.sast.scan", None),
        ("Security: CVSS 3.1 Base Score Calculator", "studio.cvss_calc", None),
        ("Security: Dependency & License Boundary Auditor", "studio.dep_audit", None),
        ("Security: Generate THIRD_PARTY_NOTICES", "studio.dep.notices", None),
        // Profiling, OpenAPI, ER, Cloud & Mobile (Batch 3)
        ("Perf: Coverage, Flamegraph & Benchmark Studio", "studio.perf_cov_bench", None),
        ("Perf: LCOV Test Coverage Heatmap", "studio.coverage.lcov", None),
        ("Perf: GPU Flamegraph CPU/Memory Profiler", "studio.flamegraph", None),
        ("Perf: Benchmark Regression Comparison", "studio.benchmarks", None),
        ("API: OpenAPI 3.1 Explorer & Live Loopback Mock Server", "studio.openapi_er", None),
        ("API: Start Local OpenAPI Mock Server", "studio.openapi.mock", None),
        ("Studio: Visual ER Diagram Architect (SQL/Prisma)", "studio.er_diagram", None),
        ("Cloud: GitHub / Kubernetes / Android ADB Cockpit", "studio.cloud_k8s_adb", None),
        ("Cloud: Kubernetes Pods & Manifest Security Auditor", "studio.k8s.pods", None),
        ("Mobile: Android ADB Devices & Logcat Cockpit", "studio.adb.devices", None),
        ("Mobile: Native APK ZIP & Manifest Inspector", "studio.apk.inspect", None),
        ("Remote-SSH: Connect to Host / Add VPS...", "workspace::OpenSshPicker", None),
        // Media, Data, Slides, Hygiene & Healing (Batch 4-5)
        ("Media: Shader, WAV Waveform & Font/SVG Studio", "studio.media_inspectors", None),
        ("Media: GPU Shader Playground (.hlsl/.wgsl/.glsl)", "studio.shader", None),
        ("Media: Native Audio WAV Waveform & Sprite Tester", "studio.audio_waveform", None),
        ("Media: Font Glyph Specimen & SVG Path Inspector", "studio.font_svg", None),
        ("Data: DataFrame 7-Type GPU Charts, ADR & Slides", "studio.data_adr_slides", None),
        ("Data: Interactive DataFrame 7-Chart Visualizer", "studio.dataframe_charts", None),
        ("Docs: Architecture Decision Records (ADR) Ledger", "studio.adr_ledger", None),
        ("Docs: Native GPU Slide Deck Presenter (.md/.flux)", "studio.slide_presenter", None),
        ("Tools: Live-Evaluating Scratchpad & Sticky Notes", "studio.scratchpad", None),
        ("Network: .HAR & .PCAP Traffic Waterfall Analyzer", "studio.har_pcap", None),
        ("Workspace: Disk Hygiene Analyzer & Worktree Reaper", "studio.disk_hygiene", None),
        ("Workspace: Staged Code Migration Topology Wizard", "studio.code_migration", None),
        ("Workspace: Pomodoro Focus Timer & Zen Suite", "studio.pomodoro", None),
        ("System: 120FPS HUD, Self-Healing & Circuit Breaker", "studio.hud_healing", None),
        ("System: Self-Healing Config Recovery Check", "studio.self_healing", None),
        ("System: Process Circuit Breaker Diagnostics", "studio.circuit_breaker", None),
    ]
}

impl CommandPaletteState {
    pub fn compute_items(&self, keymap: &KeymapRegistry) -> Vec<PaletteItem> {
        let parsed = parse_palette_query(&self.raw_query);
        match parsed.mode {
            PaletteMode::Commands => {
                let mut entries: Vec<(String, String, Option<String>)> = builtin_palette_commands()
                    .into_iter()
                    .map(|(t, a, sc)| (t.to_string(), a.to_string(), sc.map(|s| s.to_string())))
                    .collect();
                for b in keymap.all() {
                    if !entries.iter().any(|(_, a, _)| a == &b.action) {
                        entries.push((
                            b.description.clone(),
                            b.action.clone(),
                            Some(b.keystroke.clone()),
                        ));
                    }
                }
                for (cmd_id, title) in &self.extra_commands {
                    let act = format!("ext_cmd:{cmd_id}");
                    if !entries.iter().any(|(_, a, _)| a == &act) {
                        entries.push((title.clone(), act, None));
                    }
                }
                let labels: Vec<String> = entries
                    .iter()
                    .map(|(t, a, _)| format!("{t} ({a})"))
                    .collect();
                let matches = fuzzy_filter_paths(&parsed.pattern, &labels, 40);
                matches
                    .into_iter()
                    .map(|m| {
                        let (title, action, sc) = &entries[m.index];
                        PaletteItem {
                            title: title.clone(),
                            subtitle: action.clone(),
                            action_id: Some(action.clone()),
                            shortcut: sc.clone(),
                            target_line: None,
                            matched_indices: m.matched_indices,
                        }
                    })
                    .collect()
            }
            PaletteMode::Files => {
                if parsed.pattern.is_empty() && !self.mru_files.is_empty() {
                    return self
                        .mru_files
                        .iter()
                        .take(24)
                        .map(|f| PaletteItem {
                            title: f.clone(),
                            subtitle: "Recently opened".to_string(),
                            action_id: None,
                            shortcut: None,
                            target_line: parsed.target_line,
                            matched_indices: Vec::new(),
                        })
                        .collect();
                }
                let matches = fuzzy_filter_paths(&parsed.pattern, &self.workspace_files, 40);
                matches
                    .into_iter()
                    .map(|m| {
                        let full = &self.workspace_files[m.index];
                        let subtitle = if let Some(l) = parsed.target_line {
                            format!("Go to line {l}")
                        } else if let Some(idx) = full.rfind('/') {
                            full[..idx].to_string()
                        } else {
                            String::new()
                        };
                        PaletteItem {
                            title: full.clone(),
                            subtitle,
                            action_id: None,
                            shortcut: None,
                            target_line: parsed.target_line,
                            matched_indices: m.matched_indices,
                        }
                    })
                    .collect()
            }
            PaletteMode::FileSymbols | PaletteMode::WorkspaceSymbols => {
                let labels: Vec<String> = self
                    .active_symbols
                    .iter()
                    .map(|(n, k, _)| format!("{k} {n}"))
                    .collect();
                let matches = fuzzy_filter_paths(&parsed.pattern, &labels, 40);
                matches
                    .into_iter()
                    .map(|m| {
                        let (name, kind, line) = &self.active_symbols[m.index];
                        PaletteItem {
                            title: name.clone(),
                            subtitle: format!("{kind} · line {line}"),
                            action_id: Some(format!("goto_line:{line}")),
                            shortcut: Some(format!(":{line}")),
                            target_line: Some(*line),
                            matched_indices: m.matched_indices,
                        }
                    })
                    .collect()
            }
            PaletteMode::GoToLine => {
                let line_no = parsed
                    .pattern
                    .trim()
                    .parse::<usize>()
                    .unwrap_or(1)
                    .max(1);
                vec![PaletteItem {
                    title: format!("Go to line {line_no}"),
                    subtitle: "Jump cursor in active editor".into(),
                    action_id: Some(format!("goto_line:{line_no}")),
                    shortcut: Some("Enter".into()),
                    target_line: Some(line_no),
                    matched_indices: vec![],
                }]
            }
            PaletteMode::Help => vec![
                PaletteItem { title: ">  Command Palette".into(), subtitle: "Run any Nakroth command".into(), action_id: Some("palette:>".into()), shortcut: Some("Ctrl+Shift+P".into()), target_line: None, matched_indices: vec![] },
                PaletteItem { title: "@  Go to Symbol in File".into(), subtitle: "Jump to fn/struct/class in active file".into(), action_id: Some("palette:@".into()), shortcut: Some("Ctrl+Shift+O".into()), target_line: None, matched_indices: vec![] },
                PaletteItem { title: ":  Go to Line".into(), subtitle: "Jump to line number in active file".into(), action_id: Some("palette::".into()), shortcut: Some("Ctrl+G".into()), target_line: None, matched_indices: vec![] },
            ],
        }
    }

    pub fn render_modal(&self, theme: &NakrothTheme, keymap: &KeymapRegistry) -> Div {
        let items = self.compute_items(keymap);
        let mut list = v_flex().w_full().max_h(px(360.0)).overflow_hidden();

        for (i, item) in items.iter().take(12).enumerate() {
            let selected = i == self.selected_index;
            let row_bg = if selected {
                Rgba { a: 0.16, ..theme.accent_button }
            } else {
                theme.bg_elevated
            };
            let mut row = h_flex()
                .w_full()
                .h(px(28.0))
                .px(px(10.0))
                .justify_between()
                .bg(row_bg)
                .border_1()
                .border_color(if selected {
                    theme.accent_primary
                } else {
                    theme.bg_elevated
                })
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(div().text_size(px(12.5)).text_color(theme.text_primary).child(item.title.clone()))
                        .child(div().text_size(px(11.0)).text_color(theme.text_muted).child(item.subtitle.clone())),
                );
            if let Some(sc) = &item.shortcut {
                row = row.child(kbd_badge(sc.clone(), theme));
            }
            list = list.child(row);
        }

        v_flex()
            .w(px(620.0))
            .rounded(px(8.0))
            .bg(theme.bg_elevated)
            .border_1()
            .border_color(theme.border_subtle)
            .border_1()
            .border_color(theme.accent_primary)
            .child(
                h_flex()
                    .h(px(38.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme.border_hairline)
                    .text_size(px(13.0))
                    .text_color(theme.text_primary)
                    .child(if self.raw_query.is_empty() {
                        "Search files by name (prefix > for commands, @ symbols, : line)".to_string()
                    } else {
                        self.raw_query.clone()
                    }),
            )
            .child(list)
    }
}
