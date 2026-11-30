use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const LATEST_MANIFEST_URL: &str =
    "https://github.com/ShinRyu04/Nakroth/releases/latest/download/latest.json";

pub const WHATS_NEW_FLUX: &str = r#"# What's New in Nakroth v1.1.6 (Full-Stack Fleet & Chat Overhaul, Universal Computer Use, Live LSP/DAP/MCP, Checkpoints Rewind & Real Power Studios)
> [!IMPORTANT]
> Welcome to **NAKROTH v1.1.6 — Judgment's Blade for AI Agents** (Native Rust GPUI).

::: Universal Computer Use | Git Worktree Fleet (`Ctrl+2`) & Chat (`Ctrl+3`) | Live LSP, DAP, MCP & Checkpoints | Real Power Studios & Pro Editor
- `[Universal Computer Use for ALL AI Agents]` Real PNG desktop/window screenshots with coordinate auto-rescaling, 16 native BYOK OpenAI vision tools, guarded `confirm_destructive` safety mode, foreground & matched-title `blocked_apps` enforcement, cursor human-override guard, global `Shift+Esc` / double-`Esc` kill switch, and multithreaded HTTP bridge
- `[Clean-Room Fleet (Ctrl+2) & Chat (Ctrl+3)]` Real Git worktrees, read-only Conflict Radar, Captain `<fleet_proposal>` approval cards, per-task independent PTYs, all-CLI + BYOK HTTP Fleet workers, persisted Chat sessions with rich Markdown Artifact Preview, collapsible Editor Threads, `Ctrl+F` match highlights, and Shadow Checkpoints with 1-click Rewind + Undo Rewind
- `[Live LSP, Real DAP Debugger & Live MCP Runtime]` Auto-start LSP + hover/sync, real DAP adapter discovery with live Call Stack & Variables, live BYOK `mcp_list_tools`/`mcp_call`, ACP `.mcp.json` forwarding, real `nakroth mcp-stdio` JSON-RPC server, and `SKILL.md` injection respecting `disabled_skills`
- `[Pro IDE & Real Power Studios]` Split Editor independent scrolling/minimap, atomic Multi-Cursor, custom Keymap chords, all 17 Command Palette commands, Git Branches/Stash/AI Diff Commit/Scrollable Graph, interactive WSL2/SSH PTY, Collab OT sync, live FPS statusbar, Output channel switcher, Vim Visual/word-back/macros, Creator Mode full-token AI Labs, and real backends across all Power Studios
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

pub fn fetch_recent_release_changelog(current_version: &str) -> Vec<ReleaseChangelogEntry> {
    let mut cmd = crate::hidden_command(curl_bin());
    cmd.args([
        "-fsSL",
        "--max-time",
        "6",
        "-H",
        "User-Agent: Nakroth-Updater",
        "https://api.github.com/repos/ShinRyu04/Nakroth/releases?per_page=8",
    ]);
    let Ok(out) = cmd.output() else {
        return builtin_release_changelog(current_version);
    };
    if !out.status.success() {
        return builtin_release_changelog(current_version);
    }
    let Ok(arr) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout) else {
        return builtin_release_changelog(current_version);
    };
    let cur_norm = current_version.trim_start_matches('v');
    let mut entries = Vec::new();
    for item in arr {
        let tag = item
            .get("tag_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if tag.is_empty() {
            continue;
        }
        let published_at = item
            .get("published_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .chars()
            .take(10)
            .collect::<String>();
        let body = item.get("body").and_then(|v| v.as_str()).unwrap_or("");
        let mut lines: Vec<String> = body
            .lines()
            .map(|l| l.trim().trim_start_matches(['-', '*', '#', ' ']).trim())
            .filter(|l| !l.is_empty() && !l.starts_with("http") && !l.starts_with('|'))
            .map(|l| l.replace("**", "").replace('`', ""))
            .collect();
        let summary = if !lines.is_empty() {
            lines.remove(0)
        } else {
            item.get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Release update")
                .to_string()
        };
        entries.push(ReleaseChangelogEntry {
            is_installed: tag.trim_start_matches('v') == cur_norm,
            tag,
            published_at,
            summary,
            detail_lines: lines.into_iter().take(5).collect(),
        });
    }
    if entries.is_empty() {
        builtin_release_changelog(current_version)
    } else {
        entries
    }
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.trim_start_matches('v')
            .split('.')
            .filter_map(|p| p.parse::<u32>().ok())
            .collect()
    };
    parse(candidate) > parse(current)
}

pub fn current_platform_key() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows_exe"
    } else if cfg!(target_os = "macos") {
        "macos_dmg"
    } else {
        "linux_appimage"
    }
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
    let key = current_platform_key();
    let asset = manifest
        .platforms
        .get(key)
        .cloned()
        .ok_or_else(|| anyhow!("manifest v{} has no asset for `{key}`", manifest.version))?;
    let changelog = fetch_recent_release_changelog(current_version);
    Ok(Some(AvailableUpdate {
        version: manifest.version,
        tag: manifest.tag,
        release_url: manifest.release_url,
        asset,
        changelog,
    }))
}

pub fn download_and_verify_update(update: &AvailableUpdate) -> Result<PathBuf> {
    let dest = std::env::temp_dir().join(&update.asset.filename);
    let tmp = dest.with_extension("part");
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
    if !expected_sha.is_empty() && actual_sha != expected_sha {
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
    #[cfg(windows)]
    {
        std::process::Command::new(path)
            .spawn()
            .with_context(|| format!("failed to launch {}", path.display()))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .with_context(|| format!("failed to open {}", path.display()))?;
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = std::fs::set_permissions(path, perms);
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
    fn compares_semver_versions_correctly() {
        assert!(is_newer_version("1.0.1", "1.1.0"));
        assert!(is_newer_version("v1.1.0", "v1.1.1"));
        assert!(!is_newer_version("1.1.0", "1.1.0"));
        assert!(!is_newer_version("1.1.0", "1.0.9"));
    }
}
