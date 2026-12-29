//! Nakroth v1.1.3 Modular Engines:
//! - R7: OMP Windows NTFS Junction Auto-Repair (`EUNKNOWN -4094`)
//! - Fuzzy Symbol Jump (`Ctrl+Shift+O`) across Rust / TS / JS / Python / Go
//! - Inline Git Blame Ghost Text (`git blame -L`)
//! - Disk Conflict Guard (`Reload | Keep Mine | Diff`)
//! - Terminal Pro Phase 2 (OSC 0/2/7 parser, clickable `file:line:col` & URLs, scrollback search, drag selection)
//! - Composer `!cmd` Shell Runner & Smart `@terminal` / `@problems` / `@git` Context Expansion

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn hidden_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn open_url_external(url: &str) {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return;
    }
    #[cfg(windows)]
    {
        let _ = hidden_cmd("cmd").args(["/C", "start", "", trimmed]).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(trimmed).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(trimmed).spawn();
    }
}

// ============================================================================
// 1. R7 — OMP Windows NTFS Junction Auto-Repair (`EUNKNOWN -4094`)
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct OmpJunctionAudit {
    pub plugins_dir: PathBuf,
    pub broken_junctions: Vec<String>,
    pub preserved_packages: Vec<String>,
}

pub fn is_omp_eunknown_4094(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    (lower.contains("eunknown") && lower.contains("-4094"))
        || (lower.contains(".omp") && lower.contains("node_modules") && lower.contains("package.json"))
}

fn omp_plugins_root() -> PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".omp").join("plugins")
}

fn read_omp_declared_deps(plugins_root: &Path) -> HashSet<String> {
    let mut deps = HashSet::new();
    deps.insert("pi-provider-factory".to_string());
    let pkg_json = plugins_root.join("package.json");
    if let Ok(raw) = std::fs::read_to_string(&pkg_json) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            for key in ["dependencies", "optionalDependencies", "devDependencies"] {
                if let Some(obj) = v.get(key).and_then(|d| d.as_object()) {
                    for name in obj.keys() {
                        deps.insert(name.clone());
                    }
                }
            }
        }
    }
    deps
}

fn is_ntfs_reparse_point(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            // FILE_ATTRIBUTE_REPARSE_POINT = 0x0400
            return (meta.file_attributes() & 0x0400) != 0;
        }
        false
    }
    #[cfg(not(windows))]
    {
        std::fs::symlink_metadata(path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
    }
}

pub fn audit_omp_ntfs_junctions() -> OmpJunctionAudit {
    let plugins_root = omp_plugins_root();
    let nm = plugins_root.join("node_modules");
    let declared = read_omp_declared_deps(&plugins_root);
    let mut audit = OmpJunctionAudit {
        plugins_dir: nm.clone(),
        broken_junctions: Vec::new(),
        preserved_packages: Vec::new(),
    };
    let Ok(rd) = std::fs::read_dir(&nm) else {
        return audit;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if is_ntfs_reparse_point(&p) {
            if declared.contains(&name) {
                audit.preserved_packages.push(name);
            } else {
                audit.broken_junctions.push(name);
            }
        }
    }
    audit.broken_junctions.sort();
    audit
}

/// Safely repairs OMP's `~/.omp/plugins/node_modules/*` NTFS junctions causing Bun `EUNKNOWN (-4094)`.
/// Never touches packages declared in `~/.omp/plugins/package.json` or `pi-provider-factory`.
pub fn repair_omp_ntfs_junctions() -> Result<String, String> {
    let audit = audit_omp_ntfs_junctions();
    if audit.broken_junctions.is_empty() {
        return Ok("No problematic NTFS junctions found in ~/.omp/plugins/node_modules.".into());
    }
    let mut fixed = 0usize;
    let mut failed = Vec::new();
    for name in &audit.broken_junctions {
        let p = audit.plugins_dir.join(name);
        // Removing a junction removes ONLY the link entry, never the target folder!
        let removed = std::fs::remove_dir(&p)
            .or_else(|_| std::fs::remove_file(&p));
        match removed {
            Ok(()) => fixed += 1,
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    if failed.is_empty() {
        Ok(format!(
            "Repaired {fixed} NTFS junction(s) in ~/.omp/plugins/node_modules (preserved {} core package(s)). Restart OMP turn to apply.",
            audit.preserved_packages.len()
        ))
    } else {
        Err(format!(
            "Repaired {fixed}, failed {}: {}",
            failed.len(),
            failed.join("; ")
        ))
    }
}

// ============================================================================
// 2. Fuzzy Symbol Jump (`Ctrl+Shift+O`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct FileSymbolItem {
    pub name: String,
    pub kind: &'static str,
    pub line: usize, // 1-based
}

pub fn extract_file_symbols(path: &str, content: &str) -> Vec<FileSymbolItem> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut out = Vec::new();
    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with('#') || line.starts_with('*') {
            continue;
        }
        let parsed: Option<(&'static str, &str)> = match ext.as_str() {
            "rs" => parse_rust_symbol(line),
            "ts" | "tsx" | "js" | "jsx" | "mjs" => parse_js_ts_symbol(line),
            "py" => parse_py_symbol(line),
            "go" => parse_go_symbol(line),
            _ => parse_rust_symbol(line).or_else(|| parse_js_ts_symbol(line)),
        };
        if let Some((kind, name)) = parsed {
            if !name.is_empty() {
                out.push(FileSymbolItem {
                    name: name.to_string(),
                    kind,
                    line: line_no,
                });
            }
        }
    }
    out
}

fn take_ident(s: &str) -> &str {
    s.trim_start()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or("")
}

fn parse_rust_symbol(line: &str) -> Option<(&'static str, &str)> {
    let l = line
        .trim_start_matches("pub(crate) ")
        .trim_start_matches("pub(super) ")
        .trim_start_matches("pub ")
        .trim_start_matches("async ")
        .trim_start_matches("unsafe ");
    if let Some(rest) = l.strip_prefix("fn ") {
        return Some(("fn", take_ident(rest)));
    }
    if let Some(rest) = l.strip_prefix("struct ") {
        return Some(("struct", take_ident(rest)));
    }
    if let Some(rest) = l.strip_prefix("enum ") {
        return Some(("enum", take_ident(rest)));
    }
    if let Some(rest) = l.strip_prefix("trait ") {
        return Some(("trait", take_ident(rest)));
    }
    if let Some(rest) = l.strip_prefix("mod ") {
        return Some(("mod", take_ident(rest)));
    }
    if let Some(rest) = l.strip_prefix("impl ") {
        let cleaned = rest.split('{').next().unwrap_or(rest).trim();
        if !cleaned.is_empty() {
            return Some(("impl", cleaned));
        }
    }
    None
}

fn parse_js_ts_symbol(line: &str) -> Option<(&'static str, &str)> {
    let l = line
        .trim_start_matches("export default ")
        .trim_start_matches("export ")
        .trim_start_matches("async ");
    if let Some(rest) = l.strip_prefix("function ") {
        return Some(("fn", take_ident(rest)));
    }
    if let Some(rest) = l.strip_prefix("class ") {
        return Some(("class", take_ident(rest)));
    }
    if let Some(rest) = l.strip_prefix("interface ") {
        return Some(("interface", take_ident(rest)));
    }
    if let Some(rest) = l.strip_prefix("type ") {
        return Some(("type", take_ident(rest)));
    }
    if let Some(rest) = l.strip_prefix("const ") {
        if rest.contains("=>") || rest.contains("function") {
            return Some(("fn", take_ident(rest)));
        }
    }
    None
}

fn parse_py_symbol(line: &str) -> Option<(&'static str, &str)> {
    let l = line.trim_start_matches("async ");
    if let Some(rest) = l.strip_prefix("def ") {
        return Some(("def", take_ident(rest)));
    }
    if let Some(rest) = l.strip_prefix("class ") {
        return Some(("class", take_ident(rest)));
    }
    None
}

fn parse_go_symbol(line: &str) -> Option<(&'static str, &str)> {
    if let Some(rest) = line.strip_prefix("func ") {
        let rest = if let Some(after_recv) = rest.strip_prefix('(') {
            after_recv.split_once(')').map(|(_, r)| r.trim()).unwrap_or(rest)
        } else {
            rest
        };
        return Some(("func", take_ident(rest)));
    }
    if let Some(rest) = line.strip_prefix("type ") {
        return Some(("type", take_ident(rest)));
    }
    None
}

// ============================================================================
// 3. Inline Git Blame Ghost Text
// ============================================================================

pub fn fetch_git_blame_ghost(workspace_root: &Path, file_path: &Path, line_1based: usize) -> Option<String> {
    if line_1based == 0 || !file_path.is_file() {
        return None;
    }
    let range = format!("{line_1based},{line_1based}");
    let out = hidden_cmd("git")
        .current_dir(workspace_root)
        .args(["blame", "-L", &range, "--porcelain", "--"])
        .arg(file_path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut author = String::new();
    let mut summary = String::new();
    let mut epoch: i64 = 0;
    for l in text.lines() {
        if let Some(a) = l.strip_prefix("author ") {
            author = a.trim().to_string();
        } else if let Some(t) = l.strip_prefix("author-time ") {
            epoch = t.trim().parse::<i64>().unwrap_or(0);
        } else if let Some(s) = l.strip_prefix("summary ") {
            summary = s.trim().to_string();
        }
    }
    if author.is_empty() {
        return None;
    }
    if author == "Not Committed Yet" {
        return Some("You · Uncommitted changes".to_string());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let diff = (now - epoch).max(0);
    let age = if diff < 3600 {
        format!("{}m ago", (diff / 60).max(1))
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    };
    let short_sum: String = summary.chars().take(48).collect();
    Some(format!("{author} · {age} · {short_sum}"))
}

// ============================================================================
// 4. Disk Conflict Guard
// ============================================================================

#[derive(Debug, Clone)]
pub struct DiskConflictPrompt {
    pub path: PathBuf,
    pub revision: Option<[u8; 32]>,
}

impl DiskConflictPrompt {
    pub(super) fn approves(&self, path: &Path, revision: Option<[u8; 32]>) -> bool {
        self.path == path && self.revision == revision
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum DiskAction { Unchanged, Reload, Close, Conflict }

pub(super) fn disk_action(saved: Option<[u8; 32]>, current: Option<[u8; 32]>, dirty: bool) -> DiskAction {
    if saved == current { DiskAction::Unchanged }
    else if dirty { DiskAction::Conflict }
    else if current.is_none() { DiskAction::Close }
    else { DiskAction::Reload }
}

pub(super) fn watch_affects(path: &Path, event: &Path) -> bool {
    if event.as_os_str().is_empty() { return false; }
    if path.starts_with(event) { return true; }
    if path.is_absolute() != event.is_absolute() {
        let (Ok(path), Ok(event)) = (std::path::absolute(path), std::path::absolute(event)) else { return false };
        return watch_affects(&path, &event);
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let mut tab = path.components();
        return event.components().all(|part| tab.next().is_some_and(|p| {
            if let (Component::Prefix(a), Component::Prefix(b)) = (p, part) {
                if let (Prefix::Disk(x) | Prefix::VerbatimDisk(x), Prefix::Disk(y) | Prefix::VerbatimDisk(y)) = (a.kind(), b.kind()) {
                    return x.eq_ignore_ascii_case(&y);
                }
            }
            p.as_os_str().eq_ignore_ascii_case(part.as_os_str())
        }));
    }
    #[cfg(not(windows))]
    false
}

pub(super) fn read_disk(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// ============================================================================
// 5. Terminal Pro Phase 2 (OSC 0/2/7, Clickable Links, Search)
// ============================================================================

#[derive(Debug, Clone)]
pub enum TerminalLinkTarget {
    FileLineCol {
        path: String,
        line: usize,
        col: Option<usize>,
    },
    Url(String),
}

/// Scans a raw PTY byte chunk for OSC 0/2 (window title) and OSC 7 (current working directory).
pub fn parse_osc_title_and_cwd(chunk: &[u8]) -> (Option<String>, Option<String>) {
    let s = String::from_utf8_lossy(chunk);
    let mut title = None;
    let mut cwd = None;
    let bytes = s.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == 0x1b && bytes[i + 1] == b']' {
            let start = i + 2;
            let mut end = start;
            while end < bytes.len() {
                if bytes[end] == 0x07 {
                    break;
                }
                if bytes[end] == 0x1b && end + 1 < bytes.len() && bytes[end + 1] == b'\\' {
                    break;
                }
                end += 1;
            }
            if end < bytes.len() {
                let body = &s[start..end];
                if let Some((code, val)) = body.split_once(';') {
                    match code {
                        "0" | "2" => {
                            let clean = val.trim();
                            if !clean.is_empty() {
                                title = Some(clean.chars().take(48).collect());
                            }
                        }
                        "7" => {
                            // file://hostname/path -> /path (or C:/path on Windows)
                            let mut path_str = val.trim().to_string();
                            if let Some(rest) = path_str.strip_prefix("file://") {
                                if let Some((_, p)) = rest.split_once('/') {
                                    path_str = format!("/{p}");
                                }
                            }
                            #[cfg(windows)]
                            {
                                if path_str.starts_with('/')
                                    && path_str.len() >= 3
                                    && path_str.as_bytes()[2] == b':'
                                {
                                    path_str.remove(0);
                                }
                            }
                            let decoded = path_str.replace("%20", " ");
                            if !decoded.trim().is_empty() {
                                cwd = Some(decoded);
                            }
                        }
                        _ => {}
                    }
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    (title, cwd)
}

pub fn terminal_link_at(line: &str, byte: usize) -> Option<TerminalLinkTarget> {
    let rest = line.get(byte..)?;
    if rest.chars().next()?.is_whitespace() { return None; }
    let start = line[..byte].char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(i,c)| i + c.len_utf8());
    let end = byte + rest.find(char::is_whitespace).unwrap_or(rest.len());
    extract_terminal_row_link(&line[start..end])
}

/// Extracts the first clickable URL or `file:line[:col]` reference from a terminal row.
pub fn extract_terminal_row_link(row_text: &str) -> Option<TerminalLinkTarget> {
    for raw_tok in row_text.split_whitespace() {
        let tok = raw_tok.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | ',' | ';' | '"' | '\''));
        if tok.starts_with("https://") || tok.starts_with("http://") {
            return Some(TerminalLinkTarget::Url(tok.to_string()));
        }
        // Match `path/file.rs:42:10` or `src\main.rs:15`
        if let Some((path_part, rest)) = split_file_line_col(tok) {
            if let Some((line, col)) = rest {
                return Some(TerminalLinkTarget::FileLineCol {
                    path: path_part.to_string(),
                    line,
                    col,
                });
            }
        }
    }
    None
}

fn split_file_line_col(tok: &str) -> Option<(&str, Option<(usize, Option<usize>)>)> {
    // Handle Windows drive letter prefix like `D:\foo\bar.rs:10:5`
    let search_start = if tok.len() >= 2 && tok.as_bytes()[1] == b':' { 2 } else { 0 };
    let tail = &tok[search_start..];
    let first_colon = tail.find(':')?;
    let abs_colon = search_start + first_colon;
    let file_part = &tok[..abs_colon];
    if !file_part.contains('.') || file_part.len() < 3 {
        return None;
    }
    let after = &tok[abs_colon + 1..];
    let mut nums = after.split(':');
    let line = nums.next()?.parse::<usize>().ok()?;
    let col = nums.next().and_then(|c| c.parse::<usize>().ok());
    Some((file_part, Some((line, col))))
}

/// Returns 0-based row indices in `rows` that case-insensitively match `query`.
pub fn search_terminal_rows(rows: &[String], query: &str) -> Vec<usize> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    rows.iter()
        .enumerate()
        .filter(|(_, line)| line.to_ascii_lowercase().contains(&q))
        .map(|(i, _)| i)
        .collect()
}

// ============================================================================
// 6. Composer `!cmd` Shell Runner & Smart `@` Context Expansion
// ============================================================================

/// Executes a quick `!command` entered in the AI Composer and formats its output for the thread.
pub fn run_composer_bang_shell(cwd: &Path, command_line: &str) -> (bool, String) {
    let cmd_str = command_line.trim();
    if cmd_str.is_empty() {
        return (false, "Empty shell command after `!`.".to_string());
    }
    let mut proc = if cfg!(windows) {
        let mut c = hidden_cmd("powershell.exe");
        c.args(["-NoLogo", "-NoProfile", "-Command", cmd_str]);
        c
    } else {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
        let mut c = hidden_cmd(&shell);
        c.args(["-lc", cmd_str]);
        c
    };
    proc.current_dir(cwd);
    match proc.output() {
        Ok(out) => {
            let code = out.status.code().unwrap_or(-1);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let mut combined = String::new();
            if !stdout.trim().is_empty() {
                combined.push_str(stdout.trim_end());
            }
            if !stderr.trim().is_empty() {
                if !combined.is_empty() {
                    combined.push('\n');
                }
                combined.push_str(stderr.trim_end());
            }
            if combined.len() > 8000 {
                combined.truncate(combined.floor_char_boundary(8000));
                combined.push_str("\n... (truncated)");
            }
            let body = if combined.is_empty() {
                format!("`$ {cmd_str}` exited with code **{code}** (no output).")
            } else {
                format!("`$ {cmd_str}` (exit **{code}**):\n```\n{combined}\n```")
            };
            (out.status.success(), body)
        }
        Err(e) => (false, format!("Failed to run `$ {cmd_str}`: {e}")),
    }
}

/// Expands `@terminal`, `@problems`, and `@git` context mentions inside a composer prompt.
pub fn expand_smart_context_mentions(
    prompt: &str,
    terminal_tail: &str,
    problems_summary: &str,
    git_diff_summary: &str,
) -> String {
    let mut extra = Vec::new();
    if prompt.contains("@terminal") && !terminal_tail.trim().is_empty() {
        extra.push(format!(
            "<terminal_output>\n{}\n</terminal_output>",
            terminal_tail.trim()
        ));
    }
    if prompt.contains("@problems") && !problems_summary.trim().is_empty() {
        extra.push(format!(
            "<lsp_problems>\n{}\n</lsp_problems>",
            problems_summary.trim()
        ));
    }
    if prompt.contains("@git") && !git_diff_summary.trim().is_empty() {
        extra.push(format!(
            "<git_diff>\n{}\n</git_diff>",
            git_diff_summary.trim()
        ));
    }
    if extra.is_empty() {
        prompt.to_string()
    } else {
        format!("{}\n\n{}", extra.join("\n\n"), prompt)
    }
}

// ============================================================================
// 7. GPUI Overlays (Close Guard, Disk Conflict, Symbol Jump, Project Dashboard, SSH Host Key)
// ============================================================================

use crate::{NakrothRootWindow, OpenDocumentKind};
use gpui::{div, prelude::*, px, rgba, Context, Div, MouseButton};
use ui::{h_flex, v_flex};

pub fn render_review_note_modal(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let Some((file, line, _)) = &ws.review_note_target else { return div(); };
    div().absolute().inset_0().bg(rgba(0x00000099)).flex().items_center().justify_center().occlude()
        .child(v_flex().w(px(480.0)).p(px(18.0)).gap(px(12.0)).rounded(px(8.0))
            .bg(t.bg_popover).border_1().border_color(t.border_subtle)
            .child(div().text_size(px(13.0)).text_color(t.text_primary)
                .child(format!("{} · {}:{}", i18n::tr("Review note"), file.display(), line)))
            .child(div().min_h(px(100.0)).p(px(10.0)).bg(t.bg_elevated)
                .text_size(px(12.0)).text_color(t.text_secondary)
                .child(if ws.review_note_draft.is_empty() {
                    format!("{}│", i18n::tr("Type a note, Ctrl+Enter to add..."))
                } else { format!("{}│", ws.review_note_draft) }))
            .child(h_flex().gap(px(12.0))
                .child(div().cursor_pointer().text_color(t.text_muted)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.review_note_target = None;
                        this.review_note_draft.clear();
                        cx.notify();
                    })).child(i18n::tr("Cancel")))
                .child(div().cursor_pointer().text_color(t.accent_emerald)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.add_pending_review_note();
                        cx.notify();
                    })).child(i18n::tr("Add note")))))
}

pub fn render_shortcut_sheet(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let query = ws.shortcut_sheet_query.to_ascii_lowercase();
    let entries = ws.keymap.active_cheat_sheet_entries();
    let mut rows = v_flex().w_full().gap(px(3.0));
    let mut shown = 0;
    for (category, binding) in entries {
        if !query.is_empty()
            && !format!("{} {} {}", category, binding.description, binding.keystroke)
                .to_ascii_lowercase().contains(&query)
        {
            continue;
        }
        shown += 1;
        rows = rows.child(
            h_flex().w_full().justify_between().gap(px(12.0)).px(px(8.0)).py(px(5.0))
                .child(v_flex().gap(px(2.0))
                    .child(div().text_size(px(11.5)).text_color(t.text_primary).child(binding.description.clone()))
                    .child(div().text_size(px(10.0)).text_color(t.text_muted).child(category)))
                .child(div().text_size(px(11.0)).text_color(palette.primary).child(binding.keystroke.clone())),
        );
    }
    if shown == 0 {
        rows = rows.child(div().p(px(12.0)).text_color(t.text_muted).child(i18n::tr("No matching active shortcuts")));
    }
    div().absolute().inset_0().bg(rgba(0x00000099)).flex().items_center().justify_center().occlude()
        .child(v_flex().w(px(560.0)).p(px(18.0)).gap(px(10.0)).rounded(px(10.0))
            .bg(t.bg_popover).border_1().border_color(t.border_subtle)
            .child(h_flex().justify_between()
                .child(div().text_size(px(15.0)).text_color(t.text_primary).child(i18n::tr("Keyboard shortcuts")))
                .child(div().cursor_pointer().text_color(t.text_muted)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.shortcut_sheet_open = false;
                        this.shortcut_sheet_query.clear();
                        cx.notify();
                    })).child(format!("{} · Esc", i18n::tr("Close")))))
            .child(div().p(px(8.0)).rounded(px(5.0)).bg(t.bg_elevated)
                .text_color(t.text_secondary).text_size(px(11.0))
                .child(format!("{}: {}│", i18n::tr("Search active shortcuts"), ws.shortcut_sheet_query)))
            .child(div().id("shortcut-sheet-scroll").h(px(430.0)).overflow_y_scroll().child(rows)))
}

pub fn render_confirm_close_modal(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let dirty_count = ws.open_tabs.iter().filter(|tab| tab.is_dirty).count();
    let closing_tabs = !ws.pending_tab_close.is_empty();
    let description = if closing_tabs {
        let names: Vec<_> = ws.pending_tab_close.iter().filter_map(|(index, path)| {
            ws.open_tabs.get(*index).filter(|tab| tab.is_dirty && tab.path == *path).map(|tab| tab.title.as_str())
        }).collect();
        let preview = names.iter().copied().take(3).collect::<Vec<_>>().join(", ");
        format!("{} ({}): {preview}{}", i18n::tr("Unsaved tabs"), names.len(), if names.len() > 3 { "..." } else { "" })
    } else {
        format!("{}: {dirty_count}. {}", i18n::tr("Unsaved tabs"), i18n::tr("Closing also stops active AI turns and Fleet workers."))
    };
    div()
        .absolute()
        .inset_0()
        .bg(rgba(0x00000099))
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .child(
            v_flex()
                .w(px(420.0))
                .p(px(18.0))
                .gap(px(12.0))
                .rounded(px(10.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(palette.primary)
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(t.text_primary)
                        .child(i18n::tr(if closing_tabs { "Save changes before closing?" } else { "Close Nakroth?" })),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_secondary)
                        .child(description),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            div()
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.pending_tab_close.clear();
                                        this.confirm_close_modal_open = false;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Keep Open")),
                        )
                        .child(
                            div()
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .cursor_pointer()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, window, cx| {
                                        if !this.pending_tab_close.is_empty() {
                                            this.finish_tab_close(true);
                                            cx.notify();
                                            return;
                                        }
                                        let previous = this.active_tab_idx;
                                        for idx in 0..this.open_tabs.len() {
                                            if this.open_tabs[idx].is_dirty {
                                                this.active_tab_idx = Some(idx);
                                                this.save_active_tab();
                                            }
                                        }
                                        this.active_tab_idx = previous;
                                        if this.open_tabs.iter().any(|tab| tab.is_dirty) {
                                            if !this.disk_conflicts.is_empty() { this.confirm_close_modal_open = false; }
                                            cx.notify();
                                            return;
                                        }
                                        this.confirm_close_modal_open = false;
                                        this.on_clean_exit();
                                        window.remove_window();
                                    }),
                                )
                                .child(i18n::tr(if closing_tabs { "Save & Close" } else { "Save All & Close" })),
                        )
                        .child(
                            div()
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(if closing_tabs { t.bg_elevated } else { palette.primary })
                                .cursor_pointer()
                                .text_size(px(11.5))
                                .text_color(if closing_tabs { t.text_primary } else { t.text_on_accent })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, window, cx| {
                                        if !this.pending_tab_close.is_empty() {
                                            this.finish_tab_close(false);
                                            cx.notify();
                                            return;
                                        }
                                        this.confirm_close_modal_open = false;
                                        this.on_clean_exit();
                                        window.remove_window();
                                    }),
                                )
                                .child(i18n::tr(if closing_tabs { "Discard Changes" } else { "Stop & Close" })),
                        ),
                ),
        )
}

pub fn render_disk_conflict_modal(
    ws: &NakrothRootWindow,
    prompt: &DiskConflictPrompt,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let path_reload = prompt.path.clone();
    let overwrite = prompt.clone();
    let cancel = prompt.path.clone();
    let deleted = prompt.revision.is_none();
    let name = prompt.path.strip_prefix(&ws.project_path).unwrap_or(&prompt.path).display();
    h_flex()
        .absolute()
        .left(px(12.0))
        .right(px(12.0))
        .top(px(46.0))
        .px(px(12.0))
        .py(px(8.0))
        .gap(px(10.0))
        .rounded(px(7.0))
        .bg(t.bg_popover)
        .border_1()
        .border_color(t.accent_secondary)
        .items_center()
        .occlude()
        .child(
            div()
                .text_size(px(11.5))
                .text_color(t.text_primary)
                .flex_1().min_w_0().overflow_hidden()
                .child(if deleted { format!("Deleted on disk: {name}") } else { format!("Changed on disk: {name}") }),
        )
        .when(!deleted, |el| el.child(
            div()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .bg(palette.primary)
                .cursor_pointer()
                .text_size(px(10.5))
                .text_color(t.text_on_accent)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        if let Some(idx) = this.open_tabs.iter().position(|tb| tb.path == path_reload) {
                            this.reconcile_disk(idx, true);
                        }
                        cx.notify();
                    }),
                )
                .child("Reload from Disk"),
        ))
        .child(
            div().px(px(8.0)).py(px(3.0)).rounded(px(4.0)).bg(t.bg_elevated)
                .cursor_pointer().text_size(px(10.5)).text_color(t.accent_danger)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                    if let Some(idx) = this.open_tabs.iter().position(|tb| tb.path == overwrite.path) {
                        this.save_tab_at(idx, true, Some(&overwrite));
                    }
                    cx.notify();
                }))
                .child(if deleted { "Recreate File" } else { "Overwrite Disk" }),
        )
        .child(
            div()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .text_size(px(10.5))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.disk_conflicts.retain(|p| p.path != cancel);
                        cx.notify();
                    }),
                )
                .child("Keep Editing"),
        )
}

pub(super) fn symbols_for_picker(ws:&NakrothRootWindow, tab:&crate::OpenTab, ed:&editor_view::EditorViewState) -> Vec<FileSymbolItem> {
    if ws.editor_ext_symbols.is_empty() {return extract_file_symbols(&tab.path.to_string_lossy(), &ed.buffer.rope.to_string());}
    ws.editor_ext_symbols.iter().map(|symbol| FileSymbolItem {
        name:symbol.name.clone(),line:symbol.line.saturating_add(1),
        kind:match symbol.kind.as_str(){"4"=>"class","5"=>"method","10"=>"interface","11"=>"fn","12"=>"var","22"=>"struct",_=>"symbol"},
    }).collect()
}

pub fn render_symbol_jump_modal(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let (file_name, symbols) = ws
        .active_tab_idx
        .and_then(|i| ws.open_tabs.get(i))
        .and_then(|tab| match &tab.kind {
            OpenDocumentKind::Code(ed) => Some((
                tab.title.clone(),
                symbols_for_picker(ws, tab, ed),
            )),
            _ => None,
        })
        .unwrap_or_else(|| ("No active code file".to_string(), Vec::new()));

    let q = ws.symbol_jump_query.trim().to_ascii_lowercase();
    let filtered: Vec<FileSymbolItem> = symbols
        .into_iter()
        .filter(|s| q.is_empty() || s.name.to_ascii_lowercase().contains(&q) || s.kind.contains(&q))
        .take(18)
        .collect();

    let mut list = v_flex().w_full().gap(px(3.0));
    if filtered.is_empty() {
        list = list.child(
            div()
                .p(px(10.0))
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child("No matching symbols in current file."),
        );
    } else {
        for (i, sym) in filtered.iter().enumerate() {
            let line_target = sym.line;
            let active = i == ws.symbol_jump_selected;
            list = list.child(
                h_flex()
                    .w_full()
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(px(5.0))
                    .justify_between()
                    .items_center()
                    .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_panel))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if let Some(path) = this
                                .active_tab_idx
                                .and_then(|idx| this.open_tabs.get(idx))
                                .map(|tb| tb.path.clone())
                            {
                                this.open_path_in_editor(path, Some(line_target));
                            }
                            this.symbol_jump_open = false;
                            this.symbol_jump_query.clear();
                            cx.notify();
                        }),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .px(px(5.0))
                                    .rounded(px(3.0))
                                    .bg(t.bg_panel)
                                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                    .text_size(px(9.5))
                                    .text_color(palette.primary)
                                    .child(sym.kind),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_primary)
                                    .child(sym.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child(format!(":{}", sym.line)),
                    ),
            );
        }
    }

    div()
        .absolute()
        .inset_0()
        .bg(rgba(0x00000077))
        .flex()
        .items_start()
        .justify_center()
        .pt(px(72.0))
        .occlude()
        .child(
            v_flex()
                .w(px(500.0))
                .p(px(12.0))
                .gap(px(8.0))
                .rounded(px(10.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(palette.primary)
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(format!("Go to Symbol — {file_name}")),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(t.text_muted)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.symbol_jump_open = false;
                                        cx.notify();
                                    }),
                                )
                                .child("×"),
                        ),
                )
                .child(
                    div()
                        .h(px(30.0))
                        .px(px(10.0))
                        .rounded(px(6.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .items_center()
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .child(if ws.symbol_jump_query.is_empty() {
                            "Filter symbols (fn, struct, class, def)...│".to_string()
                        } else {
                            format!("{}│", ws.symbol_jump_query)
                        }),
                )
                .child(list),
        )
}

pub fn render_project_dashboard_modal(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let groups = ws.grouped_project_threads();

    let mut rows = v_flex().w_full().gap(px(6.0));
    for (p_path, p_name, p_col, ths, _, is_cur) in groups {
        let p_pal = theme_core::ProjectColorPalette::from_kind(p_col);
        let pb = PathBuf::from(&p_path);
        let branch = if is_cur {
            ws.git_branch.clone()
        } else {
            hidden_cmd("git")
                .args(["rev-parse", "--abbrev-ref", "HEAD"])
                .current_dir(&pb)
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "main".to_string())
        };
        let attn = ths.iter().filter(|x| x.needs_attention()).count();
        let open_p = pb.clone();
        rows = rows.child(
            h_flex()
                .w_full()
                .p(px(10.0))
                .rounded(px(7.0))
                .bg(if is_cur { p_pal.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if is_cur { p_pal.primary } else { t.border_hairline })
                .justify_between()
                .items_center()
                .cursor_pointer()
                .hover(|s| s.border_color(p_pal.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.project_dashboard_open = false;
                        this.switch_workspace_root(open_p.clone());
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .items_center()
                        .child(div().w(px(8.0)).h(px(8.0)).rounded(px(4.0)).bg(p_pal.primary))
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(
                                    h_flex()
                                        .gap(px(8.0))
                                        .items_center()
                                        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(p_name))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .child(format!("⎇ {branch}")),
                                        ),
                                )
                                .child(div().text_size(px(10.0)).text_color(t.text_muted).child(p_path)),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(t.bg_panel)
                                .text_size(px(10.5))
                                .text_color(t.text_secondary)
                                .child(format!("{} threads", ths.len())),
                        )
                        .when(attn > 0, |d| {
                            d.child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(t.accent_secondary)
                                    .text_size(px(10.0))
                                    .text_color(t.bg_void)
                                    .child(format!("{attn} unread")),
                            )
                        }),
                ),
        );
    }

    div()
        .absolute()
        .inset_0()
        .bg(rgba(0x00000088))
        .flex()
        .items_start()
        .justify_center()
        .pt(px(68.0))
        .occlude()
        .child(
            v_flex()
                .w(px(580.0))
                .p(px(14.0))
                .gap(px(10.0))
                .rounded(px(10.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(palette.primary)
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(t.text_primary)
                                .child("Project Dashboard (Ctrl+O)"),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(t.text_muted)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.project_dashboard_open = false;
                                        cx.notify();
                                    }),
                                )
                                .child("×"),
                        ),
                )
                .child(rows),
        )
}

pub fn render_ssh_host_key_modal(
    ws: &NakrothRootWindow,
    prompt: &host::SshHostKeyPrompt,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let prompt_trust = prompt.clone();
    div()
        .absolute()
        .inset_0()
        .bg(rgba(0x00000099))
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .child(
            v_flex()
                .w(px(480.0))
                .p(px(18.0))
                .gap(px(10.0))
                .rounded(px(10.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(t.accent_secondary)
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(t.text_primary)
                        .child("Verify New SSH Host Key"),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "First connection to {}:{}. Verify the fingerprint before saving to ~/.ssh/known_hosts.",
                            prompt.host, prompt.port
                        )),
                )
                .child(
                    v_flex()
                        .w_full()
                        .p(px(10.0))
                        .gap(px(4.0))
                        .rounded(px(6.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(t.border_hairline)
                        .child(
                            div()
                                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(format!("Key type: {}", prompt.key_type)),
                        )
                        .child(
                            div()
                                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                .text_size(px(11.0))
                                .text_color(t.accent_secondary)
                                .child(prompt.fingerprint.clone()),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            div()
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.ssh_host_key_prompt = None;
                                        cx.notify();
                                    }),
                                )
                                .child("Cancel"),
                        )
                        .child(
                            div()
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(palette.primary)
                                .cursor_pointer()
                                .text_size(px(11.5))
                                .text_color(t.text_on_accent)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        match host::trust_ssh_host_key(&prompt_trust) {
                                            Ok(()) => {
                                                let target = format!("{}:{}", prompt_trust.host, prompt_trust.port);
                                                this.ssh_host_key_prompt = None;
                                                this.settings_status_toast = format!("Trusted host key for {target}");
                                                this.connect_ssh_target(&prompt_trust.host, cx);
                                            }
                                            Err(e) => {
                                                this.settings_status_toast = e;
                                                this.ssh_host_key_prompt = None;
                                            }
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child("Trust & Connect"),
                        ),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_hit_uses_only_the_clicked_link() {
        let text = "hello https://example.com/a src/main.rs:21:7";
        assert!(terminal_link_at(text, 0).is_none());
        assert!(terminal_link_at(text, 5).is_none());
        assert!(matches!(terminal_link_at(text, 8), Some(TerminalLinkTarget::Url(_))));
        assert!(matches!(terminal_link_at(text, text.len()-2), Some(TerminalLinkTarget::FileLineCol { line: 21, col: Some(7), .. })));
    }

    #[test]
    fn nk06_disk_guard_distinguishes_local_edits_and_external_rewrites() {
        let saved = Some([1; 32]);
        let external = Some([2; 32]);
        assert_eq!(disk_action(saved, saved, true), DiskAction::Unchanged);
        assert_eq!(disk_action(saved, external, true), DiskAction::Conflict);
        assert_eq!(disk_action(saved, external, false), DiskAction::Reload);
        assert_eq!(disk_action(None, external, true), DiskAction::Conflict);
        assert_eq!(disk_action(None, None, true), DiskAction::Unchanged);
    }

    #[test]
    fn nk07_deleted_tabs_only_close_when_clean() {
        assert_eq!(disk_action(Some([0; 32]), None, false), DiskAction::Close);
        assert_eq!(disk_action(Some([0; 32]), None, true), DiskAction::Conflict);
        assert!(watch_affects(Path::new("src/sub/a.rs"), Path::new("src")));
        assert!(!watch_affects(Path::new("src2/a.rs"), Path::new("src")));
        assert!(watch_affects(Path::new("src/a.rs"), Path::new("src/a.rs")));
    }

    #[test]
    fn nk06_relative_watch() {
        let absolute = std::env::current_dir().unwrap().join("src/a.rs");
        assert!(watch_affects(Path::new("src/a.rs"), &absolute));
        assert!(watch_affects(&absolute, Path::new("src")));
    }

    #[cfg(windows)]
    #[test]
    fn nk06_verbatim_watch() {
        assert!(watch_affects(Path::new(r"D:\project\a.rs"), Path::new(r"\\?\D:\project\a.rs")));
        assert!(watch_affects(Path::new(r"\\?\D:\Project\a.rs"), Path::new(r"d:\project")));
    }

    #[test]
    fn nk06_approval_only_covers_the_displayed_revision() {
        let prompt = DiskConflictPrompt { path: "a.rs".into(), revision: Some([7; 32]) };
        assert!(prompt.approves(Path::new("a.rs"), Some([7; 32])));
        assert!(!prompt.approves(Path::new("a.rs"), Some([8; 32])));
        assert!(!prompt.approves(Path::new("b.rs"), Some([7; 32])));
        assert!(!prompt.approves(Path::new("a.rs"), None));
    }

    #[test]
    fn extracts_symbols_across_rust_ts_python_go() {
        let rs = "pub async fn boot_app() {}\npub struct NakrothRoot {}\nimpl NakrothRoot {";
        let syms = extract_file_symbols("main.rs", rs);
        assert_eq!(syms.len(), 3);
        assert_eq!(syms[0].name, "boot_app");
        assert_eq!(syms[1].kind, "struct");

        let ts = "export function renderCard() {}\nexport class FleetGrid {}\nconst run = () => {};";
        let tsyms = extract_file_symbols("app.tsx", ts);
        assert_eq!(tsyms.len(), 3);
        assert_eq!(tsyms[1].name, "FleetGrid");

        let py = "class Engine:\n    pass\nasync def solve():\n    pass";
        let psyms = extract_file_symbols("engine.py", py);
        assert_eq!(psyms.len(), 2);
        assert_eq!(psyms[1].name, "solve");
    }

    #[test]
    fn parses_osc_title_cwd_and_terminal_links() {
        let bytes = b"\x1b]0;cargo build\x07\x1b]7;file://host/D:/Nakroth/App\x07";
        let (title, cwd) = parse_osc_title_and_cwd(bytes);
        assert_eq!(title.as_deref(), Some("cargo build"));
        assert!(cwd.unwrap_or_default().contains("Nakroth/App"));

        let link = extract_terminal_row_link("   --> crates/workspace/src/lib.rs:5187:12");
        match link {
            Some(TerminalLinkTarget::FileLineCol { path, line, col }) => {
                assert_eq!(path, "crates/workspace/src/lib.rs");
                assert_eq!(line, 5187);
                assert_eq!(col, Some(12));
            }
            _ => panic!("expected file:line:col link"),
        }

        let url = extract_terminal_row_link("Listening on https://example.com/app)");
        match url {
            Some(TerminalLinkTarget::Url(u)) => assert_eq!(u, "https://example.com/app"),
            _ => panic!("expected url link"),
        }
    }

    #[test]
    fn expands_smart_context_mentions_and_detects_omp_4094() {
        let out = expand_smart_context_mentions(
            "Fix @terminal and @problems",
            "error[E0599]: missing method",
            "lib.rs:42: unused var",
            "",
        );
        assert!(out.contains("<terminal_output>"));
        assert!(out.contains("<lsp_problems>"));
        assert!(!out.contains("<git_diff>"));
        assert!(is_omp_eunknown_4094("EUNKNOWN (-4094): open C:\\Users\\x\\.omp\\plugins\\node_modules\\foo\\package.json"));
    }
}
