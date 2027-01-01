use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const LATEST_MANIFEST_URL: &str =
    "https://github.com/ShinRyu04/Nakroth/releases/latest/download/latest.json";

pub const WHATS_NEW_FLUX: &str = r#"# What's New in Nakroth v1.1.17
> [!IMPORTANT]
> Terminal IME composition, terminal docked on the right, and extension-host children are now reaped with Nakroth through a Windows job object.

::: Terminal | IME | Terminal right | Leak-free hosts
- Text being composed with an IME (Japanese/Chinese/Korean) is drawn at the terminal cursor with an underline, then committed as one write to the PTY.
- Settings → Terminal → Position switches the terminal between Bottom and Right; drag the divider to resize.
- Extension-host `node` processes (and anything they spawn, like Python language servers) are tied to a kill-on-close job object so they cannot outlive Nakroth.
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub version: String,
    pub download_url: String,
    pub sha256_hex: String,
    pub notes_flux: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemotePlatformAsset {
    pub filename: String,
    pub url: String,
    pub sha256: String,
    pub size_mb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteLatestManifest {
    pub version: String,
    pub tag: String,
    pub release_url: String,
    #[serde(default)]
    pub checksums_url: String,
    pub platforms: HashMap<String, RemotePlatformAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseChangelogEntry {
    pub tag: String,
    pub published_at: String,
    pub summary: String,
    pub detail_lines: Vec<String>,
    pub is_installed: bool,
}

#[derive(Debug, Clone)]
pub struct AvailableUpdate {
    pub version: String,
    pub tag: String,
    pub release_url: String,
    pub asset: RemotePlatformAsset,
    pub changelog: Vec<ReleaseChangelogEntry>,
}

pub fn builtin_release_changelog(current_version: &str) -> Vec<ReleaseChangelogEntry> {
    let cur_norm = current_version.trim_start_matches('v');
    let rows = [
        (
            "v1.1.17",
            "2027-01-02",
            "Terminal IME preedit, terminal docked on the right, and child-process cleanup.",
            vec![
                "IME composition is shown underlined at the terminal cursor and committed as a single write to the PTY instead of disappearing until confirmation.",
                "Settings → Terminal → Position adds Bottom / Right placement; the divider is draggable and the width persists with the dock layout.",
                "Extension hosts are spawned through one shared helper and attached to a Windows kill-on-close job object, so node and its children (python, LSPs) cannot become orphans when Nakroth exits.",
            ],
        ),
        (
            "v1.1.16",
            "2026-12-31",
            "Lite build: bundled RSCode extension host removed, installer back to v1.1.14 size.",
            vec![
                "Removed the bundled VS Code extension host (vscode-host + builtin extensions) and its 1.25 GB of tracked build artifacts, cutting the installer from ~102 MB back to ~35 MB and the installed app from ~1.1 GB to ~75 MB.",
                "Extensions still install from `.vsix` and from the marketplace, and run on Nakroth's own on-demand Node host: themes, icon themes, language/grammar contributions, commands, status bar, output channels, quick pick, hover/completion/definition and basic webview panels work.",
                "Extensions that depend on the upstream host API (Copilot, Claude Code extension, full Pylance, upstream debugger/tasks/decoration providers, Git Graph webview) are not available in this Lite build; install v1.1.15 from Nakroth Ledger if you need them.",
                "Nakroth's native agent panel, BYOK providers, Fleet mode, terminal, editor, Source Control and the built-in Git graph are unchanged.",
            ],
        ),
        (
            "v1.1.15",
            "2026-12-30",
            "RSCode-parity Source Control, real extension logos on tabs, and extension host hardening.",
            vec![
                "Rebuilt Source Control in RSCode/VS Code style: Changes accordion, per-repo header with branch pill and stage-all/pull/push/refresh actions, one full-width commit input and primary button per repo, staged/working change trees with file icons, and an inline Graph section with commit lanes.",
                "Fixed multi-repo Git targeting so stage, commit, pull, push, stash, discard and diff review all operate on the selected repository instead of always the project root, with per-repo commit drafts and focused-repo keyboard routing.",
                "Restored the mhutchie.git-graph extension webview by forwarding git-graph.view to the extension host (falling back to the built-in graph only when it is not installed).",
                "Show each extension's real icon/logo on webview and extension detail editor tabs instead of a generic box icon.",
                "Fixed two-way binary webview data delivery, real rail icon colors via resvg, 33 ms panel polling, sticky .vsix install, and persisted exthost stderr/extension Output logs.",
                "Preserved declared enabledApiProposals in extension manifests (fixes ms-python.python terminalDataWriteEvent), added Installation/Marketplace/Resources detail cards, category badges on Marketplace list, and VS Code Marketplace/Open VSX paging with icon caching.",
                "Improved editor wrapped-row caret, selection syntax colors, Unicode input, terminal and extension support; preserved performance panels, minimap and docking UI work.",
            ],
        ),
        (
            "v1.1.14",
            "2026-12-17",
            "BYOK streaming & tool hardening, Codex 6.3-astra tool parity, DPAPI secret storage, and verified release installers.",
            vec![
                "Fixed BYOK OpenAI & Anthropic SSE `curl: (23)` write errors by draining stdout to EOF and sending auth headers via temporary `curl -K` config files (zero CLI/URL secret leaks).",
                "Hardened BYOK tool execution: strict canonical workspace containment, argument validation, 3x identical-call loop guard, Gemini thinking/Responses error parity, and removed unsafe prose `<tool_call>` execution.",
                "Wired previously unrouted provider variants (`CustomAcpCommand`, `NativeOllamaLocal`, `NativeOpenAi`, `NativeAnthropic`, `NativeGemini`, `NativeDeepSeek`).",
                "Fixed Codex `gpt-6.3-astra` event/tool parsing (`item.updated`, `mcp_tool_call`, `web_search`, `todo_list`, `function_call`, `turn.failed`), `--skip-git-repo-check`, and scoped tool cards per turn without fabricating success.",
                "Enforced `disabled_mcp_servers` across Claude, Codex, Protocol, and Custom ACP workers; fixed Fleet fail-closed routing, Copilot double subcommand, watchdog elapsed-turn guard, and permission delivery checks.",
                "Upgraded Windows `SecretBox` to real DPAPI v2 encryption (with v1 fallback), auth-gated `/api/qr.svg`, clamped remote relay terminal `cd`, and enforced SHA-256 + trusted URL verification across in-app updater and shell/PowerShell installers.",
            ],
        ),
        (
            "v1.1.13",
            "2026-12-12",
            "Source Control diffs, PR entry point, and collapsed thinking display.",
            vec![
                "Source Control lists every staged, working, and untracked file and groups them into collapsible folders.",
                "Staged diffs compare HEAD with the index; working diffs compare the index with disk. Git diffs are read-only.",
                "Git operations use the opened workspace; discarding a file requires confirmation, and New PR opens the GitHub pull request form.",
                "Diff + Graph opens the native graph and a file diff when changes exist. History inspects the selected commit; graph lanes show parent and merge connections.",
                "Extension WebViews open in a separate window instead of displaying raw HTML in an editor tab.",
                "The editor closes only the chosen tab, supports horizontal wheel and Shift+wheel scrolling through the right edge, and scrolls through the final line. The split button mirrors the active code tab.",
                "Thinking stays collapsed until opened manually. BYOK tool rounds stop resending older captured screenshots.",
                "Nakroth Ledger floats over the workspace with scrollable release history, expandable notes, and verified installers for earlier versions.",
            ],
        ),
        (
            "v1.1.12",
            "2026-12-12",
            "Provider-aware context limits for agent sessions and BYOK connections, Codex session fixes, and targeted terminal input fixes.",
            vec![
                "Context capacity uses active session and model metadata when available; BYOK limits remain scoped to the selected connection.",
                "Codex Astra 6, 6.1, and 6.2 request a 1M window unless the user configures another limit; live provider support still needs validation.",
                "Codex fallback prompts use stdin, and terminal Ctrl+Shift and Caps Lock paths received targeted corrections.",
            ],
        ),
        (
            "v1.1.11",
            "2026-12-11",
            "Update Center, project-scoped prompt queue and /compact handoff, edit tool activity, Fleet BYOK file tools, and terminal input fixes.",
            vec![
                "Update Center opens as an editor tab from the topbar, Settings, or update notification.",
                "Queued prompts retain their project, thread, and attachments; /compact carries a local summary into the next worker session.",
                "Native BYOK tool loops include Anthropic, Gemini, and Responses; Fleet file tools stay inside the task worktree.",
                "Caps Lock, Ctrl+Shift, and terminal wheel input have targeted fixes; runtime validation is still open.",
            ],
        ),
        (
            "v1.1.10",
            "",
            "Fleet task continuity, shared project todos, terminal rendering and input fixes, and edit previews.",
            vec![
                "Fleet follow-ups preserve recent task context and review the committed branch before integration.",
                "Project todo states persist in .nakroth/todos.md across refreshes.",
            ],
        ),
        (
            "v1.1.9",
            "",
            "CLI session continuity, terminal input improvements, right-side AI chat fixes, and inline diff review.",
            vec![
                "Threads retain CLI session continuity and active shortcut discovery.",
            ],
        ),
        (
            "v1.1.8",
            "2026-12-02",
            "AI Chat copy/drag-select, 12px typography, auto-fold long prompts, inline AI images & Computer Use thumbnails, flat compact Tool Calls, Composer auto-scroll, exact painted-bounds Terminal selection, OSC 52 & Ctrl+F navigation, Dev Mode, and AI crash/context meter fixes.",
            vec![
                "AI Chat Copy & Typography: cross-block drag-select (Ctrl+C / Esc) + 1-click Copy buttons on User & AI bubbles, 12px default font with 1.5x line-height, subtle left accent bar on UserBubble, auto-fold long User prompts, and clickable inline ![alt](path) images.",
                "Flat Tool Calls & Computer Use Thumbnails: flat 10.5-11px tool rows (removing heavy stacked boxes), 1-click Copy output button, and clickable 180x112 PNG screenshot thumbnails inside Computer Use tool cards.",
                "AI Composer Auto-Scroll: tracked ScrollHandle on #ai-composer-input-scroll automatically follows typing, Shift+Enter newlines, and multi-line pastes.",
                "Exact Terminal Selection & Search: painted bounds cell hit-testing, smooth pane-level cross-row drag, smart Ctrl+C & right-click copy, Shift+drag inside TUI apps, OSC 52 clipboard sync, Ctrl+F Enter/Shift+Enter + ▲/▼ match cycling, and full quit cleanup.",
            ],
        ),
        (
            "v1.1.7",
            "2026-12-01",
            "Zero-Freeze Claude Code worker runtime (off-UI-thread spawn/stdin/reaper + bounded event coalescing), real dynamic model Context Window (modelUsage.contextWindow), live VS Code Extension Host with SVG previews, Ghost Text (Tab + AI FIM), and 20+ language interactive ConPTY Run/Build.",
            vec![
                "Zero-Freeze Agent Runtime: off-UI-thread Claude Code spawn, dedicated async stdin writer thread, background child kill/reaper across Claude/Agy/Protocol workers, bounded 64-event drain with delta coalescing, async taskkill, and RefCell/0-byte SVG guards.",
                "Real Dynamic Context Window: parses authoritative `modelUsage.<model>.contextWindow` from Claude Code + model-aware capacity inference (1000k / 400k / 256k / 200k / 128k) with live updates on model switch.",
                "VS Code Extension Parity: live Completion/Hover/Inline/Definition/SignatureHelp/CodeActions/DocumentSymbol providers, decoded Font Awesome 64x64 SVG previews, floating caret-anchored IntelliSense, and Tab Ghost Text (+ AI FIM).",
                "20+ Language Runner & Clean Fleet: 1-click interactive ConPTY Run + Build problem matcher, restored v1.1.5 Fleet layout wired to v1.1.6 worktrees, and softened dark hairline borders across all modes.",
            ],
        ),
        (
            "v1.1.6",
            "2026-11-30",
            "Universal Computer Use for all AI agents, Git Worktree Fleet & Chat Mode overhaul, Live LSP/DAP/MCP, Shadow Checkpoints Rewind, Multi-Cursor/Split/Keymap, Git Branches/Stash, WSL/SSH PTY & Real Power Studios.",
            vec![
                "Computer Use Engine: real PNG capture with coordinate rescaling, 16 native BYOK vision tools, confirm_destructive & blocked_apps enforcement, human-override cursor guard, and global Shift+Esc kill switch.",
                "Fleet (Ctrl+2) & Chat (Ctrl+3): real Git worktrees, read-only Conflict Radar, Captain approval cards, independent per-task PTYs, all-CLI + BYOK Fleet workers, persisted Chat threads, Markdown Artifact Preview & Shadow Checkpoints Rewind.",
                "Live IDE & MCP Runtime: auto-start LSP, real DAP debugger with Call Stack & Variables, live BYOK/ACP MCP runtime + real `nakroth mcp-stdio`, Split Editor, Multi-Cursor, Keymap chords, 17 Command Palette commands, Vim Visual/macros & scrollable viewers.",
                "Git/Remote/Creator/Studios: Git Branches/Stash/Diff-aware AI Commit/Scrollable Graph, interactive WSL2/SSH PTY, Collab Room OT sync, Creator full-token AI Labs, and real live backends across all Power Studios.",
            ],
        ),
        (
            "v1.1.5",
            "2026-11-28",
            "Pro TUI Terminal (opencode/omp CSI 3J + Win32 font verification), Creator Versioning & 1-Click Rollback, 6 Languages (EN/ID/ZH/VI/TH/JA), Full-Width Markdown Preview & Native Window Drag.",
            vec![
                "Pro ConPTY/VT100 Terminal: Win32 EnumFontFamiliesExW monospace font resolution, CSI 3 J scrollback clear + live snap for omp, seamless 0.5px bleed bg quads + SGR 1006 wheel for opencode, real PowerShell 7 profile, and edge-to-edge custom wallpaper.",
                "Creator Mode Workflow & Theme/Icon Versioning: automatic snapshots (.nakroth/creator-versions.json) with inline Diff preview and 1-click Rollback in Vault, plus out-of-process Extension Host crash auto-recovery.",
                "6 Full Languages (English, Bahasa Indonesia, 中文, Tiếng Việt, ภาษาไทย, 日本語) with a compact Language Dropdown, decluttered Computer Use UI, and every statusbar & bottom-panel action activated.",
                "Flush-left full-width Markdown Preview with nested bold+code styling, smooth native OS window dragging, global sticky-drag protection for Thread History & Release Ledger, and universal ~/.agents/skills + Browse All catalog.",
            ],
        ),
        (
            "v1.1.4",
            "2026-11-27",
            "Persistent ACP/RPC Workers (OpenCode ACP, Pi RPC, Codex stdin), 31-Bug Hardening Pass & Clean Threads Sidebar.",
            vec![
                "Upgraded OpenCode to persistent opencode acp JSON-RPC 2.0 with background pre-warming, live model switching, and session/cancel abort.",
                "Fixed Pi CLI 30s startup stall with isolated ~/.pi/agent model discovery and fixed Codex empty reply with stdin piping + turn.failed reporting.",
                "Passed 31-bug workspace hardening audit, redesigned Threads sidebar with 3-level collapse, and cleaned session title injection stripping.",
            ],
        ),
        (
            "v1.1.3",
            "2026-11-25",
            "Fleet + Captain Orchestration, VS Code-Grade Terminal, Global Scroll Precision, OMP RPC Hardening & Unified nakroth-cli.",
            vec![
                "Fleet + Captain orchestration with live worktree diffs, parallel CLI worker runners, and decision logs.",
                "VS Code-Grade Terminal (character-level drag select, double-click word, right multi-tab shell sidebar, interactive scrollbar, SGR 1006 TUI mouse, Fix with AI) & viewport-exact scroll clamping across Code Editor, Explorer, and popups.",
                "OMP RPC hardening (~1.2s --no-extensions boot, ready handshake, inline Repair OMP Now banner), unified nakroth-cli (--mcp-coordinator/--daemon), Mobile SSE + NAT SSH port, Per-Folder Threads & Editor/SSH QoL.",
            ],
        ),
        (
            "v1.1.2",
            "2026-11-25",
            "Mobile 10-Screen OLED + Custom VPS Relay, Silent Pre-Warm Workers, Standalone Extensions/Usage Views, Pro VT100 Terminal, and Official Thread Brand Logos.",
            vec![
                "Embedded 10-Screen Zero-Red OLED Mobile PWA with zero API key entry on phone, live prompt execution, and Custom VPS Relay (SSH -R & custom HTTPS domain).",
                "Silent background pre-warm for Claude, OMP & Agy with idle auto-stop, OMP --no-title + ready handshake, and OMP Past Sessions sync.",
                "Pro VT100 Terminal: exact monospace cell metrics, Block/Bar/Underline cursors, dim/italic/underline ANSI, Bracketed Paste, and VT100/Kitty query auto-responder.",
                "Standalone full-page Extensions & Usage views outside Editor, colored brand logos in Threads, clamped Explorer scroll, and backdrop hairline fix.",
            ],
        ),
        (
            "v1.1.1",
            "2026-11-24",
            "Consolidated Complete Edition: Nakroth-grade VT100 terminal, real ISO QR mobile relay, Win32 CapsLock, smooth GPU canvas animations, and persistent CLI drivers.",
            vec![
                "Full-width monospace VT100 terminal with split PTY, CLI quick-launch bar, and scrollback.",
                "Unified 2-Pane Model Matrix with BYOK connections, Prompt Queue + Run Now steering, and stdio permission Allow/Deny.",
                "Zero-layout GPU canvas backdrop particles, lazy mascot atlas decoding, adaptive ticker, and Win32 CapsLock fix.",
                "Original Nakroth topbar Update pill, floating update notification, and in-app Release Ledger.",
            ],
        ),
        (
            "v1.1.0",
            "2026-11-23",
            "Full multi-CLI model discovery (OMP, OpenCode, Ollama, Agy), auto-updater manifest verifier, Hot Exit restore, and Linux/macOS runtime parity.",
            vec![
                "Parsed ~/.omp/agent, opencode.json, and live Ollama tags into grouped provider matrix.",
                "Added single-instance IPC file open (nk file:line:col, --diff) and graceful child process cleanup.",
            ],
        ),
        (
            "v1.0.1",
            "2026-11-20",
            "Persistent Antigravity (agy) & Claude stream-json workers, async native Win11 file dialogs, and 3-OS release bundles.",
            vec![
                "Non-blocking STA COM IFileOpenDialog eliminating RefCell re-entrancy crashes.",
                "Zero CMD flash via CREATE_NO_WINDOW and full 3-OS installers (.exe, .deb, .rpm, .AppImage, .dmg).",
            ],
        ),
    ];
    rows.into_iter()
        .map(|(tag, date, summary, details)| ReleaseChangelogEntry {
            is_installed: tag.trim_start_matches('v') == cur_norm,
            tag: tag.to_string(),
            published_at: date.to_string(),
            summary: summary.to_string(),
            detail_lines: details.into_iter().map(str::to_string).collect(),
        })
        .collect()
}

fn parse_release_history(body: &[u8], current_version: &str) -> Result<Vec<ReleaseChangelogEntry>> {
    let releases: Vec<serde_json::Value> = serde_json::from_slice(body)?;
    let mut entries = Vec::new();
    for item in releases {
        if item.get("draft").and_then(|v| v.as_bool()) == Some(true)
            || item.get("prerelease").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        let Some(tag) = item.get("tag_name").and_then(|v| v.as_str()) else { continue };
        if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) {
            continue;
        }
        let published_at = item.get("published_at").and_then(|v| v.as_str()).unwrap_or("")
            .chars().take(10).collect::<String>();
        let body = item.get("body").and_then(|v| v.as_str()).unwrap_or("");
        let mut lines: Vec<String> = body.lines().map(str::trim).map(str::to_owned).collect();
        let summary = lines.iter().position(|line| !line.is_empty())
            .map(|index| lines.remove(index))
            .unwrap_or_else(|| item.get("name").and_then(|v| v.as_str()).unwrap_or("Release update").to_string());
        entries.push(ReleaseChangelogEntry {
            is_installed: tag.trim_start_matches('v') == current_version.trim_start_matches('v'),
            tag: tag.to_string(), published_at, summary, detail_lines: lines,
        });
    }
    if !entries.iter().any(|entry| entry.is_installed) {
        if let Some(installed) = builtin_release_changelog(current_version)
            .into_iter().find(|entry| entry.is_installed) {
            let position = entries.iter()
                .position(|entry| !is_newer_version(current_version, &entry.tag))
                .unwrap_or(entries.len());
            entries.insert(position, installed);
        }
    }
    Ok(entries)
}

pub fn fetch_recent_release_changelog(current_version: &str, _latest_tag: &str) -> Vec<ReleaseChangelogEntry> {
    let fallback = || builtin_release_changelog(current_version);
    let mut cmd = crate::hidden_command(curl_bin());
    cmd.args(["-fsSL", "--max-time", "10", "-H", "User-Agent: Nakroth-Updater",
        "https://api.github.com/repos/ShinRyu04/Nakroth/releases?per_page=100"]);
    let Ok(out) = cmd.output() else { return fallback() };
    if !out.status.success() { return fallback(); }
    match parse_release_history(&out.stdout, current_version) {
        Ok(entries) if !entries.is_empty() => entries,
        _ => fallback(),
    }
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.trim()
            .trim_start_matches('v')
            .split('-')
            .next()
            .unwrap_or("")
            .split('.')
            .filter_map(|p| p.parse::<u32>().ok())
            .collect()
    };
    parse(candidate) > parse(current)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedInstallKind {
    WindowsInstaller,
    WindowsPortable,
    MacosApp,
    LinuxAppImage,
    LinuxDeb,
    LinuxRpm,
    LinuxArchive,
}

pub fn detect_install_kind_from_env(
    os: &str,
    exe_path: Option<&Path>,
    appimage_env: bool,
    dpkg_installed: bool,
    rpm_installed: bool,
) -> DetectedInstallKind {
    match os {
        "windows" => {
            if let Some(exe) = exe_path {
                let norm = exe.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
                let has_uninstaller = exe.parent().is_some_and(|dir| {
                    std::fs::read_dir(dir)
                        .ok()
                        .into_iter()
                        .flatten()
                        .flatten()
                        .any(|entry| {
                            entry
                                .file_name()
                                .to_string_lossy()
                                .to_ascii_lowercase()
                                .starts_with("unins")
                        })
                });
                if has_uninstaller
                    || norm.contains("\\program files\\")
                    || norm.contains("\\appdata\\local\\programs\\")
                {
                    return DetectedInstallKind::WindowsInstaller;
                }
            }
            DetectedInstallKind::WindowsPortable
        }
        "macos" => DetectedInstallKind::MacosApp,
        _ => {
            if appimage_env {
                DetectedInstallKind::LinuxAppImage
            } else if dpkg_installed {
                DetectedInstallKind::LinuxDeb
            } else if rpm_installed {
                DetectedInstallKind::LinuxRpm
            } else {
                DetectedInstallKind::LinuxAppImage
            }
        }
    }
}

pub fn platform_key_candidates_for_kind(kind: DetectedInstallKind) -> &'static [&'static str] {
    match kind {
        DetectedInstallKind::WindowsInstaller => &["windows_exe", "windows_installer", "windows_zip"],
        DetectedInstallKind::WindowsPortable => &["windows_zip", "windows_portable", "windows_exe"],
        DetectedInstallKind::MacosApp => &["macos_dmg", "macos_pkg"],
        DetectedInstallKind::LinuxAppImage => &["linux_appimage", "linux_deb", "linux_rpm"],
        DetectedInstallKind::LinuxDeb => &["linux_deb", "linux_appimage", "linux_rpm"],
        DetectedInstallKind::LinuxRpm => &["linux_rpm", "linux_appimage", "linux_deb"],
        DetectedInstallKind::LinuxArchive => &["linux_appimage", "linux_deb", "linux_rpm"],
    }
}

pub fn detect_current_install_kind() -> DetectedInstallKind {
    let exe = std::env::current_exe().ok();
    let appimage_env = std::env::var_os("APPIMAGE").is_some();
    let dpkg_installed = Path::new("/var/lib/dpkg/info/nakroth.list").is_file();
    let rpm_installed = if cfg!(target_os = "linux") && !dpkg_installed && !appimage_env {
        Path::new("/usr/bin/nakroth").is_file()
            && crate::hidden_command("rpm")
                .args(["-q", "nakroth"])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
    } else {
        false
    };
    detect_install_kind_from_env(
        std::env::consts::OS,
        exe.as_deref(),
        appimage_env,
        dpkg_installed,
        rpm_installed,
    )
}

pub fn current_platform_key() -> &'static str {
    platform_key_candidates_for_kind(detect_current_install_kind())[0]
}

pub fn resolve_platform_asset<'a>(
    platforms: &'a HashMap<String, RemotePlatformAsset>,
    candidates: &[&str],
) -> Option<&'a RemotePlatformAsset> {
    for key in candidates {
        if let Some(asset) = platforms.get(*key) {
            return Some(asset);
        }
    }
    let os_prefix = if cfg!(target_os = "windows") {
        "windows_"
    } else if cfg!(target_os = "macos") {
        "macos_"
    } else {
        "linux_"
    };
    platforms
        .iter()
        .find(|(k, _)| k.starts_with(os_prefix))
        .map(|(_, v)| v)
}

fn curl_bin() -> &'static str {
    if cfg!(windows) {
        "curl.exe"
    } else {
        "curl"
    }
}

pub fn fetch_latest_manifest() -> Result<RemoteLatestManifest> {
    let mut cmd = crate::hidden_command(curl_bin());
    cmd.args(["-fsSL", "--max-time", "10", LATEST_MANIFEST_URL]);
    let out = cmd
        .output()
        .context("failed to execute curl while checking latest.json")?;
    if !out.status.success() {
        bail!(
            "update check HTTP failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let body = String::from_utf8_lossy(&out.stdout);
    let parsed: RemoteLatestManifest =
        serde_json::from_str(body.trim()).context("invalid latest.json manifest format")?;
    Ok(parsed)
}

pub fn check_for_available_update(current_version: &str) -> Result<Option<AvailableUpdate>> {
    let manifest = fetch_latest_manifest()?;
    if !is_newer_version(current_version, &manifest.version) {
        return Ok(None);
    }
    let candidates = platform_key_candidates_for_kind(detect_current_install_kind());
    let key = candidates[0];
    let asset = resolve_platform_asset(&manifest.platforms, candidates)
        .cloned()
        .ok_or_else(|| anyhow!("manifest v{} has no asset for `{key}`", manifest.version))?;
    validate_asset_checksum(&asset)?;
    let changelog = fetch_recent_release_changelog(current_version, &manifest.tag);
    Ok(Some(AvailableUpdate {
        version: manifest.version,
        tag: manifest.tag,
        release_url: manifest.release_url,
        asset,
        changelog,
    }))
}

pub fn fetch_release_by_tag(tag: &str, current_version: &str) -> Result<AvailableUpdate> {
    if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) {
        bail!("invalid release tag");
    }
    let url = format!("https://github.com/ShinRyu04/Nakroth/releases/download/{tag}/latest.json");
    let mut cmd = crate::hidden_command(curl_bin());
    cmd.args(["-fsSL", "--max-time", "12", &url]);
    let out = cmd.output().context("failed to fetch release manifest")?;
    if !out.status.success() { bail!("release {tag} has no install manifest"); }
    let manifest: RemoteLatestManifest = serde_json::from_slice(&out.stdout)
        .context("invalid release manifest")?;
    if manifest.tag != tag || manifest.version.trim_start_matches('v') != tag.trim_start_matches('v') {
        bail!("release manifest version does not match {tag}");
    }
    let candidates = platform_key_candidates_for_kind(detect_current_install_kind());
    let asset = resolve_platform_asset(&manifest.platforms, candidates)
        .cloned().ok_or_else(|| anyhow!("release {tag} has no compatible package"))?;
    validate_asset_checksum(&asset)?;
    Ok(AvailableUpdate { version: manifest.version, tag: manifest.tag,
        release_url: manifest.release_url, asset,
        changelog: fetch_recent_release_changelog(current_version, tag) })
}

const TRUSTED_RELEASE_URL_PREFIX: &str = "https://github.com/ShinRyu04/Nakroth/releases/download/";

fn validate_asset_checksum(asset: &RemotePlatformAsset) -> Result<()> {
    let hash = asset.sha256.trim();
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("release package {} has no valid SHA-256 checksum", asset.filename);
    }
    if Path::new(&asset.filename).file_name().and_then(|s| s.to_str()) != Some(asset.filename.as_str()) {
        bail!("unsafe release package filename");
    }
    let url = asset.url.trim();
    if !url.starts_with(TRUSTED_RELEASE_URL_PREFIX) || url.contains("..") {
        bail!("untrusted release download URL: {url}");
    }
    Ok(())
}

pub fn download_and_verify_update(update: &AvailableUpdate) -> Result<PathBuf> {
    validate_asset_checksum(&update.asset)?;
    let dest = std::env::temp_dir().join(&update.asset.filename);
    let tmp = std::env::temp_dir().join(format!("{}.part-{}", update.asset.filename, std::process::id()));
    let mut cmd = crate::hidden_command(curl_bin());
    cmd.args([
        "-fsSL",
        "--max-time",
        "180",
        "-o",
        &tmp.to_string_lossy(),
        &update.asset.url,
    ]);
    let out = cmd.output().context("failed to download update installer")?;
    if !out.status.success() || !tmp.is_file() {
        let _ = std::fs::remove_file(&tmp);
        bail!(
            "installer download failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let bytes = std::fs::read(&tmp).context("failed to read downloaded installer")?;
    let actual_sha = hex::encode(Sha256::digest(&bytes));
    let expected_sha = update.asset.sha256.trim().to_ascii_lowercase();
    if actual_sha != expected_sha {
        let _ = std::fs::remove_file(&tmp);
        bail!(
            "SHA-256 mismatch for {}: expected {}, got {}",
            update.asset.filename,
            expected_sha,
            actual_sha
        );
    }
    let _ = std::fs::remove_file(&dest);
    std::fs::rename(&tmp, &dest).context("failed to finalize verified update file")?;
    Ok(dest)
}

pub fn launch_verified_installer(path: &Path) -> Result<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    #[cfg(windows)]
    {
        if ext == "zip" {
            let extract_dir = path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(path.file_stem().and_then(|s| s.to_str()).unwrap_or("nakroth-update"));
            let ps_script = format!(
                "$src = '{}'; $dst = '{}'; $exe = '{}'; Expand-Archive -LiteralPath $src -DestinationPath $dst -Force; Start-Process explorer.exe -ArgumentList ('/select,\"' + $exe + '\"')",
                path.display().to_string().replace('\'', "''"),
                extract_dir.display().to_string().replace('\'', "''"),
                extract_dir.join("nakroth.exe").display().to_string().replace('\'', "''")
            );
            crate::hidden_command("powershell.exe")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_script])
                .spawn()
                .with_context(|| format!("failed to extract portable update {}", path.display()))?;
        } else {
            std::process::Command::new(path)
                .spawn()
                .with_context(|| format!("failed to launch {}", path.display()))?;
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = ext;
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .with_context(|| format!("failed to open {}", path.display()))?;
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if ext == "deb" || ext == "rpm" {
            if std::process::Command::new("xdg-open").arg(path).spawn().is_ok() {
                return Ok(());
            }
        } else {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = std::fs::set_permissions(path, perms);
            }
        }
        let target = path.parent().unwrap_or(path);
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .with_context(|| format!("failed to open {}", target.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_history_keeps_complete_notes_and_skips_drafts() {
        let raw = br#"[{"tag_name":"v1.2.0","body":"Summary\n\nFirst detail\nSecond detail","published_at":"2026-12-12T00:00:00Z"},{"tag_name":"v1.3.0","draft":true}]"#;
        let entries = parse_release_history(raw, "1.2.0").unwrap();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].is_installed);
        assert_eq!(entries[0].detail_lines.last().unwrap(), "Second detail");
    }

    #[test]
    fn release_history_includes_unpublished_installed_version() {
        let remote = br#"[{"tag_name":"v1.1.12","body":"Public release notes"}]"#;
        let entries = parse_release_history(remote, "1.1.13").unwrap();
        assert_eq!(entries.iter().map(|entry| entry.tag.as_str()).collect::<Vec<_>>(),
            vec!["v1.1.13", "v1.1.12"]);
        assert!(entries[0].is_installed);
        assert!(entries[0].detail_lines.iter().any(|line| line.contains("split button")));
        assert!(!entries[1].is_installed);
    }

    #[test]
    fn release_package_requires_valid_checksum_and_safe_filename() {
        let mut asset = RemotePlatformAsset {
            filename: "nakroth.zip".into(),
            url: "https://github.com/ShinRyu04/Nakroth/releases/download/v1.1.14/nakroth.zip".into(),
            sha256: String::new(),
            size_mb: 1.0,
        };
        assert!(validate_asset_checksum(&asset).is_err());
        asset.sha256 = "a".repeat(64);
        assert!(validate_asset_checksum(&asset).is_ok());
        asset.filename = "../nakroth.zip".into();
        assert!(validate_asset_checksum(&asset).is_err());
        asset.filename = "nakroth.zip".into();
        asset.url = "https://evil.example.com/nakroth.zip".into();
        assert!(validate_asset_checksum(&asset).is_err());
    }

    #[test]
    fn compares_semver_versions_correctly() {
        assert!(is_newer_version("1.0.1", "1.1.0"));
        assert!(is_newer_version("v1.1.0", "v1.1.1"));
        assert!(!is_newer_version("1.1.0", "1.1.0"));
        assert!(!is_newer_version("1.1.0", "1.0.9"));
    }

    #[test]
    fn detects_windows_and_linux_install_channels() {
        let pf = PathBuf::from(r"C:\Program Files\Nakroth\nakroth.exe");
        assert_eq!(
            detect_install_kind_from_env("windows", Some(&pf), false, false, false),
            DetectedInstallKind::WindowsInstaller
        );
        let portable = PathBuf::from(r"D:\Portable\Nakroth\nakroth.exe");
        assert_eq!(
            detect_install_kind_from_env("windows", Some(&portable), false, false, false),
            DetectedInstallKind::WindowsPortable
        );
        assert_eq!(
            detect_install_kind_from_env("linux", None, false, true, false),
            DetectedInstallKind::LinuxDeb
        );
        assert_eq!(
            detect_install_kind_from_env("linux", None, false, false, true),
            DetectedInstallKind::LinuxRpm
        );
        assert_eq!(
            detect_install_kind_from_env("linux", None, true, true, false),
            DetectedInstallKind::LinuxAppImage
        );
    }

    #[test]
    fn resolves_preferred_and_fallback_platform_assets() {
        let mut platforms = HashMap::new();
        platforms.insert(
            "windows_zip".to_string(),
            RemotePlatformAsset {
                filename: "Nakroth-Windows-x64-Portable.zip".to_string(),
                url: "https://example.com/portable.zip".to_string(),
                sha256: "abc".to_string(),
                size_mb: 45.0,
            },
        );
        let cands = platform_key_candidates_for_kind(DetectedInstallKind::WindowsPortable);
        let picked = resolve_platform_asset(&platforms, cands).expect("asset");
        assert_eq!(picked.filename, "Nakroth-Windows-x64-Portable.zip");

        let inst_cands = platform_key_candidates_for_kind(DetectedInstallKind::WindowsInstaller);
        let fallback = resolve_platform_asset(&platforms, inst_cands).expect("fallback");
        assert_eq!(fallback.filename, "Nakroth-Windows-x64-Portable.zip");
    }
}
