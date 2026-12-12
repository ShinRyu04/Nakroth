//! v1.1.4 Pure-Rust Workspace Features (Clean, Zero-Clutter):
//! - Pro-Grade UTF-8 Cursor Text Input Engine with smooth 530ms blinking caret
//! - Win32 FFI `CF_DIB` Clipboard Image Paste (`Ctrl+V` -> temp PNG attachment)
//! - Per-Project Default Agent, Model & Effort Memory
//! - Token & Cost Breakdown + Auto-`/compact` Threshold Helper
//! - 1-Click Export Thread to Markdown (`.md`)

use acp_client::sync::EnvironmentDoctorReport;
use agent_panel::chat::{AgentThread, TranscriptBlock};
use settings_core::{NakrothSettings, ProjectAgentPref};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Consolidated state for v1.1.4 workspace features (MCP/Skills, Doctor, Caret, Token Popover).
pub struct V114State {
    // Cursor-based blinking multiline text editor state (AI Composer + Creator Prompt)
    pub composer_cursor: usize,
    pub creator_cursor: usize,
    pub caret_visible: bool,
    pub caret_last_activity_ms: u64,
    pub caret_last_toggle_ms: u64,
    // #9 Doctor diagnostics
    pub doctor_report: Option<EnvironmentDoctorReport>,
    // #17 Dynamic MCP source filter & inline Add MCP Server form
    pub mcp_source_filter: String, // "All" | "Enabled" | "<source>"
    pub add_mcp_open: bool,
    pub add_mcp_name: String,
    pub add_mcp_command: String,
    pub add_mcp_args: String,
    // #18 Dedicated 2-Column Skills Studio state
    pub skills_search_query: String,
    pub skills_source_filter: String, // "All" | "Enabled" | "Disabled" | "<source>"
    pub skills_letter_filter: String, // "" (All) or "A".."Z"
    pub skills_page: usize,
    pub skills_catalog_open: bool,
    pub selected_skill_key: String,
    pub selected_skill_preview_path: String,
    pub selected_skill_preview: String,
    pub create_skill_open: bool,
    pub create_skill_global: bool,
    pub create_skill_name: String,
    pub create_skill_desc: String,
    // Terminal UI & Customizer state
    pub terminal_shells_rail_override: Option<bool>,
    pub terminal_custom_font_draft: String,
    // Document / Markdown Preview state (cached + windowed + pro UI)
    pub doc_preview_page: usize,
    pub doc_preview_toc_open: bool,
    pub doc_preview_wide: bool,
    // Centered + Draggable zero-dim floating modals (Thread History & Release Ledger)
    pub thread_history_pos: Option<(f32, f32)>,
    pub thread_history_drag: Option<(f32, f32)>,
    pub thread_history_filter: String,
    pub update_modal_pos: Option<(f32, f32)>,
    pub update_modal_drag: Option<(f32, f32)>,
    pub update_expanded_release: Option<String>,
    // #10 Token/Cost breakdown popover
    pub token_popover_open: bool,
    pub auto_compacted_thread_ids: Vec<String>,
    // v1.1.5 Final Polish UI toggles
    pub lang_dropdown_open: bool,
    pub cu_tools_expanded: bool,
    pub creator_diff_open_id: Option<String>,
}

impl Default for V114State {
    fn default() -> Self {
        let now = now_millis();
        Self {
            composer_cursor: 0,
            creator_cursor: 0,
            caret_visible: true,
            caret_last_activity_ms: now,
            caret_last_toggle_ms: now,
            doctor_report: None,
            mcp_source_filter: "All".to_string(),
            add_mcp_open: false,
            add_mcp_name: String::new(),
            add_mcp_command: String::new(),
            add_mcp_args: String::new(),
            skills_search_query: String::new(),
            skills_source_filter: "All".to_string(),
            skills_letter_filter: String::new(),
            skills_page: 0,
            skills_catalog_open: false,
            selected_skill_key: String::new(),
            selected_skill_preview_path: String::new(),
            selected_skill_preview: String::new(),
            create_skill_open: false,
            create_skill_global: false,
            create_skill_name: String::new(),
            create_skill_desc: String::new(),
            terminal_shells_rail_override: None,
            terminal_custom_font_draft: String::new(),
            doc_preview_page: 0,
            doc_preview_toc_open: false,
            doc_preview_wide: false,
            thread_history_pos: None,
            thread_history_drag: None,
            thread_history_filter: "All".to_string(),
            update_modal_pos: None,
            update_modal_drag: None,
            update_expanded_release: None,
            token_popover_open: false,
            auto_compacted_thread_ids: Vec::new(),
            lang_dropdown_open: false,
            cu_tools_expanded: false,
            creator_diff_open_id: None,
        }
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl V114State {
    /// Resets the caret to solid visible immediately whenever the user types, moves, or clicks.
    pub fn touch_caret(&mut self) {
        let now = now_millis();
        self.caret_visible = true;
        self.caret_last_activity_ms = now;
        self.caret_last_toggle_ms = now;
    }

    /// Ticks smooth 530ms caret blink (solid for 500ms after activity). Returns `true` only when visual state flips.
    pub fn tick_caret_blink(&mut self) -> bool {
        let now = now_millis();
        if now.saturating_sub(self.caret_last_activity_ms) < 500 {
            if !self.caret_visible {
                self.caret_visible = true;
                self.caret_last_toggle_ms = now;
                return true;
            }
            return false;
        }
        if now.saturating_sub(self.caret_last_toggle_ms) >= 530 {
            self.caret_visible = !self.caret_visible;
            self.caret_last_toggle_ms = now;
            return true;
        }
        false
    }

    /// Loads and caches the text content of a `SKILL.md` file for the Skills preview pane.
    pub fn load_skill_preview(&mut self, full_path: &Path) {
        let key = full_path.to_string_lossy().to_string();
        if self.selected_skill_preview_path == key && !self.selected_skill_preview.is_empty() {
            return;
        }
        self.selected_skill_preview_path = key;
        self.selected_skill_preview = match fs::read_to_string(full_path) {
            Ok(raw) => raw.chars().take(16_000).collect(),
            Err(err) => format!("Unable to read SKILL.md: {err}"),
        };
    }
}

/// Creates a valid `SKILL.md` with YAML frontmatter in either project-local `.nakroth/skills/<slug>/SKILL.md`
/// or global `~/.agents/skills/<slug>/SKILL.md` (universal Agent Skills standard).
pub fn create_skill_with_scope(
    project_path: &Path,
    raw_name: &str,
    raw_desc: &str,
    global: bool,
) -> Result<PathBuf, String> {
    let slug: String = raw_name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    if slug.is_empty() {
        return Err("Skill name cannot be empty.".to_string());
    }
    let scope_label = if global { "global" } else { "project" };
    let desc = if raw_desc.trim().is_empty() {
        format!("Custom {scope_label} skill for {slug}")
    } else {
        raw_desc.trim().replace('\n', " ")
    };
    let base_dir = if global {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .ok_or_else(|| "Unable to resolve user home directory for ~/.agents/skills".to_string())?;
        home.join(".agents").join("skills")
    } else {
        project_path.join(".nakroth").join("skills")
    };
    let dir = base_dir.join(&slug);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create skill dir: {e}"))?;
    let file_path = dir.join("SKILL.md");
    let content = format!(
        "---\nname: {slug}\ndescription: {desc}\n---\n\n# {slug}\n\n## When to use\n- Use when working on tasks related to `{slug}`.\n\n## Instructions\n1. Inspect relevant files first.\n2. Apply focused, minimal changes.\n3. Verify with targeted build/test commands.\n"
    );
    fs::write(&file_path, content).map_err(|e| format!("Failed to write SKILL.md: {e}"))?;
    Ok(file_path)
}

/// Creates a valid project-local `.nakroth/skills/<slug>/SKILL.md` with YAML frontmatter.
pub fn create_project_skill(
    project_path: &Path,
    raw_name: &str,
    raw_desc: &str,
) -> Result<PathBuf, String> {
    create_skill_with_scope(project_path, raw_name, raw_desc, false)
}

/// Ensures `~/.agents/skills` exists and opens it in the OS file explorer.
pub fn open_global_agents_skills_folder() -> Result<PathBuf, String> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .ok_or_else(|| "Unable to resolve user home directory.".to_string())?;
    let dir = home.join(".agents").join("skills");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create ~/.agents/skills: {e}"))?;
    #[cfg(target_os = "windows")]
    {
        let _ = crate::hidden_command("explorer.exe").arg(&dir).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(&dir).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    }
    Ok(dir)
}

// =============================================================================
// Pro-Grade UTF-8 Cursor Text Input Engine (AI Composer + Creator Prompt)
// =============================================================================

pub fn clamp_char_boundary(s: &str, mut pos: usize) -> usize {
    pos = pos.min(s.len());
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

pub fn cursor_move_left(s: &str, pos: usize) -> usize {
    let p = clamp_char_boundary(s, pos);
    if p == 0 {
        return 0;
    }
    s[..p]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

pub fn cursor_move_right(s: &str, pos: usize) -> usize {
    let p = clamp_char_boundary(s, pos);
    if p >= s.len() {
        return s.len();
    }
    let ch_len = s[p..].chars().next().map(|c| c.len_utf8()).unwrap_or(0);
    (p + ch_len).min(s.len())
}

pub fn cursor_move_word_left(s: &str, pos: usize) -> usize {
    let mut p = clamp_char_boundary(s, pos);
    while p > 0 {
        let prev = cursor_move_left(s, p);
        let ch = s[prev..p].chars().next().unwrap_or(' ');
        if !ch.is_whitespace() {
            break;
        }
        p = prev;
    }
    while p > 0 {
        let prev = cursor_move_left(s, p);
        let ch = s[prev..p].chars().next().unwrap_or(' ');
        if ch.is_whitespace() {
            break;
        }
        p = prev;
    }
    p
}

pub fn cursor_move_word_right(s: &str, pos: usize) -> usize {
    let mut p = clamp_char_boundary(s, pos);
    while p < s.len() {
        let ch = s[p..].chars().next().unwrap_or(' ');
        if ch.is_whitespace() {
            break;
        }
        p = cursor_move_right(s, p);
    }
    while p < s.len() {
        let ch = s[p..].chars().next().unwrap_or(' ');
        if !ch.is_whitespace() {
            break;
        }
        p = cursor_move_right(s, p);
    }
    p
}

pub fn cursor_move_line_home(s: &str, pos: usize) -> usize {
    let p = clamp_char_boundary(s, pos);
    s[..p].rfind('\n').map(|i| i + 1).unwrap_or(0)
}

pub fn cursor_move_line_end(s: &str, pos: usize) -> usize {
    let p = clamp_char_boundary(s, pos);
    s[p..].find('\n').map(|off| p + off).unwrap_or(s.len())
}

pub fn cursor_move_line_up(s: &str, pos: usize) -> usize {
    let p = clamp_char_boundary(s, pos);
    let line_start = cursor_move_line_home(s, p);
    if line_start == 0 {
        return 0;
    }
    let col_chars = s[line_start..p].chars().count();
    let prev_line_end = line_start - 1;
    let prev_line_start = s[..prev_line_end].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let mut idx = prev_line_start;
    for (n, (off, _)) in s[prev_line_start..prev_line_end].char_indices().enumerate() {
        if n == col_chars {
            return prev_line_start + off;
        }
        idx = prev_line_start
            + off
            + s[prev_line_start + off..]
                .chars()
                .next()
                .map(|c| c.len_utf8())
                .unwrap_or(0);
    }
    idx.min(prev_line_end)
}

pub fn cursor_move_line_down(s: &str, pos: usize) -> usize {
    let p = clamp_char_boundary(s, pos);
    let line_start = cursor_move_line_home(s, p);
    let line_end = cursor_move_line_end(s, p);
    if line_end >= s.len() {
        return s.len();
    }
    let col_chars = s[line_start..p].chars().count();
    let next_start = line_end + 1;
    let next_end = cursor_move_line_end(s, next_start);
    let mut idx = next_start;
    for (n, (off, _)) in s[next_start..next_end].char_indices().enumerate() {
        if n == col_chars {
            return next_start + off;
        }
        idx = next_start
            + off
            + s[next_start + off..]
                .chars()
                .next()
                .map(|c| c.len_utf8())
                .unwrap_or(0);
    }
    idx.min(next_end)
}

pub fn cursor_insert_str(s: &mut String, pos: usize, text: &str) -> usize {
    let p = clamp_char_boundary(s, pos);
    s.insert_str(p, text);
    p + text.len()
}

pub fn cursor_backspace(s: &mut String, pos: usize) -> usize {
    let p = clamp_char_boundary(s, pos);
    if p == 0 {
        return 0;
    }
    let prev = cursor_move_left(s, p);
    s.drain(prev..p);
    prev
}

pub fn cursor_backspace_word(s: &mut String, pos: usize) -> usize {
    let p = clamp_char_boundary(s, pos);
    if p == 0 {
        return 0;
    }
    let prev = cursor_move_word_left(s, p);
    s.drain(prev..p);
    prev
}

pub fn cursor_delete_forward(s: &mut String, pos: usize) -> usize {
    let p = clamp_char_boundary(s, pos);
    if p >= s.len() {
        return s.len();
    }
    let next = cursor_move_right(s, p);
    s.drain(p..next);
    p
}

pub fn cursor_delete_word_forward(s: &mut String, pos: usize) -> usize {
    let p = clamp_char_boundary(s, pos);
    if p >= s.len() {
        return s.len();
    }
    let next = cursor_move_word_right(s, p);
    s.drain(p..next);
    p
}

/// Formats text with a blinking caret positioned accurately at `byte_pos` (zero jitter when off).
pub fn format_text_with_caret(
    text: &str,
    byte_pos: usize,
    focused: bool,
    caret_visible: bool,
    placeholder: &str,
) -> String {
    if !focused {
        return if text.is_empty() {
            placeholder.to_string()
        } else {
            text.to_string()
        };
    }
    let caret = if caret_visible { "│" } else { "\u{200A}" };
    if text.is_empty() {
        return caret.to_string();
    }
    let p = clamp_char_boundary(text, byte_pos);
    format!("{}{caret}{}", &text[..p], &text[p..])
}

// =============================================================================
// #7: Pure-Rust Win32 Clipboard Image Paste (`Ctrl+V` -> temp PNG file)
// =============================================================================

/// Reads an image from the OS clipboard (Windows `CF_DIB`) and saves it to a temporary PNG file.
pub fn save_clipboard_image_to_temp_png() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        win32_clipboard_dib_to_png()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn win32_clipboard_dib_to_png() -> Option<PathBuf> {
    use std::ffi::c_void;
    const CF_DIB: u32 = 8;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(hmem: *mut c_void) -> *const u8;
        fn GlobalUnlock(hmem: *mut c_void) -> i32;
        fn GlobalSize(hmem: *mut c_void) -> usize;
    }

    unsafe {
        if IsClipboardFormatAvailable(CF_DIB) == 0 {
            return None;
        }
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let result = (|| -> Option<PathBuf> {
            let handle = GetClipboardData(CF_DIB);
            if handle.is_null() {
                return None;
            }
            let total_size = GlobalSize(handle);
            if total_size < 40 {
                return None;
            }
            let ptr = GlobalLock(handle);
            if ptr.is_null() {
                return None;
            }
            let dib = std::slice::from_raw_parts(ptr, total_size).to_vec();
            GlobalUnlock(handle);

            let hdr_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]);
            let bpp = u16::from_le_bytes([dib[14], dib[15]]);
            let clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]);
            let palette_bytes = if bpp <= 8 {
                let n = if clr_used == 0 { 1u32 << bpp } else { clr_used };
                n * 4
            } else {
                clr_used * 4
            };
            let pixel_offset = 14u32.saturating_add(hdr_size).saturating_add(palette_bytes);
            let file_size = 14u32.saturating_add(dib.len() as u32);

            let mut bmp = Vec::with_capacity(14 + dib.len());
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&file_size.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&pixel_offset.to_le_bytes());
            bmp.extend_from_slice(&dib);

            let dyn_img = image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp).ok()?;
            let dir = std::env::temp_dir().join("nakroth-clipboard");
            let _ = fs::create_dir_all(&dir);
            let ts = now_millis();
            let out = dir.join(format!("screenshot_{ts}.png"));
            dyn_img.save(&out).ok()?;
            Some(out)
        })();
        CloseClipboard();
        result
    }
}

// =============================================================================
// #8: Per-Project Default Agent, Model & Effort Memory
// =============================================================================

pub fn normalized_project_key(root: &Path) -> String {
    root.display().to_string().replace('\\', "/").to_ascii_lowercase()
}

pub fn save_project_agent_pref(
    settings: &mut NakrothSettings,
    project_root: &Path,
    agent_key: &str,
    model_id: &str,
    effort: &str,
) {
    let key = normalized_project_key(project_root);
    settings.per_project_agent_prefs.insert(
        key,
        ProjectAgentPref {
            agent_key: agent_key.to_string(),
            model_id: model_id.to_string(),
            effort: effort.to_string(),
        },
    );
}

pub fn load_project_agent_pref(
    settings: &NakrothSettings,
    project_root: &Path,
) -> Option<ProjectAgentPref> {
    let key = normalized_project_key(project_root);
    settings.per_project_agent_prefs.get(&key).cloned()
}

// =============================================================================
// #10: Token / Cost Breakdown & Auto-`/compact` Trigger
// =============================================================================

#[derive(Debug, Clone)]
pub struct TokenCostBreakdown {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached_tokens: u64,
    pub context_used: u64,
    pub context_limit: u64,
    pub usage_pct: u8,
    pub est_cost_usd: f64,
    pub should_auto_compact: bool,
}

pub fn compute_token_cost_breakdown(
    thread: &AgentThread,
    auto_compact_enabled: bool,
    threshold_pct: u8,
) -> TokenCostBreakdown {
    let used = thread.meter.used_tokens;
    let limit = thread.meter.max_tokens.max(1);
    let mut asst_chars = 0u64;
    for blk in &thread.blocks {
        match blk {
            TranscriptBlock::AssistantMarkdown { text, .. }
            | TranscriptBlock::Thinking { text, .. } => {
                asst_chars += text.len() as u64;
            }
            _ => {}
        }
    }
    let out_est = (asst_chars / 4).min(used);
    let in_est = used.saturating_sub(out_est);
    let cached_est = (in_est as f64 * 0.35) as u64;
    let est_cost = ((in_est.saturating_sub(cached_est)) as f64 / 1_000_000.0) * 3.0
        + (cached_est as f64 / 1_000_000.0) * 0.30
        + (out_est as f64 / 1_000_000.0) * 15.0;
    let usage_pct = ((used as f64 / limit as f64) * 100.0).clamp(0.0, 100.0) as u8;
    let should_auto_compact = auto_compact_enabled
        && used > 0
        && usage_pct >= threshold_pct.clamp(50, 98);

    TokenCostBreakdown {
        input_tokens: in_est,
        output_tokens: out_est,
        cached_tokens: cached_est,
        context_used: used,
        context_limit: thread.meter.max_tokens,
        usage_pct,
        est_cost_usd: est_cost,
        should_auto_compact,
    }
}

// =============================================================================
// #11: 1-Click Export Thread to Markdown
// =============================================================================

pub fn export_thread_to_markdown(thread: &AgentThread, modified_files: &[String]) -> String {
    let mut md = format!(
        "# {}\n\n- **Project:** {}\n- **Model:** {}\n- **Context Used:** {} / {} tokens\n\n---\n\n",
        thread.title,
        thread.project_name,
        if thread.model_id.is_empty() {
            "Default"
        } else {
            &thread.model_id
        },
        thread.meter.used_tokens,
        thread.meter.max_tokens,
    );
    if !modified_files.is_empty() {
        md.push_str("## Modified Files\n");
        for f in modified_files {
            md.push_str(&format!("- `{f}`\n"));
        }
        md.push('\n');
    }
    md.push_str("## Conversation\n\n");
    for blk in &thread.blocks {
        match blk {
            TranscriptBlock::UserBubble { text, .. } => {
                md.push_str("### User\n\n");
                md.push_str(text);
                md.push_str("\n\n");
            }
            TranscriptBlock::AssistantMarkdown { text, .. } => {
                md.push_str("### Assistant\n\n");
                md.push_str(text);
                md.push_str("\n\n");
            }
            TranscriptBlock::ToolCard {
                tool_name, summary, ..
            } => {
                md.push_str(&format!("> **Tool `{tool_name}`** — {summary}\n\n"));
            }
            TranscriptBlock::Thinking {
                text, duration_ms, ..
            } => {
                if !text.trim().is_empty() {
                    let secs = duration_ms.unwrap_or(0) as f64 / 1000.0;
                    md.push_str(&format!(
                        "<details><summary>Thought ({secs:.1}s)</summary>\n\n{}\n\n</details>\n\n",
                        text.trim()
                    ));
                }
            }
            TranscriptBlock::CompactDivider {
                before_tokens,
                after_tokens,
            } => {
                md.push_str(&format!(
                    "> *Compacted context: {before_tokens} → {after_tokens} tokens*\n\n"
                ));
            }
            TranscriptBlock::PermissionRequest {
                tool_name,
                command_or_path,
                ..
            } => {
                md.push_str(&format!(
                    "> *Permission `{tool_name}`: `{command_or_path}`*\n\n"
                ));
            }
            TranscriptBlock::TodoProgress { .. } => {}
        }
    }
    md
}

pub fn save_thread_markdown_export(
    project_root: &Path,
    thread: &AgentThread,
    modified_files: &[String],
) -> anyhow::Result<PathBuf> {
    let dir = project_root.join(".nakroth").join("exports");
    fs::create_dir_all(&dir)?;
    let slug: String = thread
        .title
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .take(40)
        .collect();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = dir.join(format!("thread-{}-{ts}.md", slug.trim_matches('-')));
    let md = export_thread_to_markdown(thread, modified_files);
    fs::write(&path, md)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::{
        compute_token_cost_breakdown, cursor_backspace, cursor_backspace_word,
        cursor_delete_forward, cursor_insert_str, cursor_move_left, cursor_move_line_down,
        cursor_move_line_end, cursor_move_line_home, cursor_move_line_up, cursor_move_right,
        cursor_move_word_left, export_thread_to_markdown, format_text_with_caret,
        load_project_agent_pref, save_project_agent_pref,
    };
    use agent_panel::chat::{AgentThread, TranscriptBlock};
    use settings_core::NakrothSettings;
    use std::path::Path;

    #[::core::prelude::v1::test]
    fn cursor_text_editor_handles_typo_fixing_multiline_and_utf8() {
        let mut s = "Halo duna".to_string();
        let mut pos = s.len();
        pos = cursor_move_left(&s, pos);
        pos = cursor_insert_str(&mut s, pos, "i");
        assert_eq!(s, "Halo dunia");
        assert_eq!(
            format_text_with_caret(&s, pos, true, true, ""),
            "Halo duni│a"
        );
        pos = cursor_move_right(&s, pos);
        pos = cursor_backspace_word(&mut s, pos);
        assert_eq!(s, "Halo ");
        pos = cursor_insert_str(&mut s, pos, "Nakroth\nBaris dua");
        assert_eq!(cursor_move_line_home(&s, pos), 13);
        let up = cursor_move_line_up(&s, pos);
        assert!(up < 13);
        let down = cursor_move_line_down(&s, up);
        assert!(down >= 13);
        let end = cursor_move_line_end(&s, 0);
        assert_eq!(&s[..end], "Halo Nakroth");
        let p0 = cursor_move_word_left(&s, 12);
        assert_eq!(p0, 5);
        let _ = cursor_delete_forward(&mut s, p0);
        assert!(s.starts_with("Halo akroth"));
        let _ = cursor_backspace(&mut s, p0);
        assert!(s.starts_with("Haloakroth"));
    }

    #[::core::prelude::v1::test]
    fn per_project_prefs_token_cost_and_markdown_export_work() {
        let mut settings = NakrothSettings::default();
        let root = Path::new(r"D:\Nakroth\App");
        save_project_agent_pref(&mut settings, root, "codex", "gpt-6.2-sol", "high");
        let loaded = load_project_agent_pref(&settings, root).expect("saved pref");
        assert_eq!(loaded.agent_key, "codex");
        assert_eq!(loaded.model_id, "gpt-6.2-sol");
        assert_eq!(loaded.effort, "high");

        let mut th = AgentThread::new("t1", "Release Check", "Nakroth");
        th.meter.used_tokens = 170_000;
        th.meter.max_tokens = 200_000;
        th.blocks.push(TranscriptBlock::UserBubble {
            id: "u1".into(),
            text: "Check build".into(),
            checkpoint_id: None,
        });
        th.blocks.push(TranscriptBlock::AssistantMarkdown {
            message_id: "a1".into(),
            text: "All green!".into(),
        });

        let br = compute_token_cost_breakdown(&th, true, 80);
        assert_eq!(br.usage_pct, 85);
        assert!(br.should_auto_compact);
        assert!(br.est_cost_usd > 0.0);

        let md = export_thread_to_markdown(&th, &["src/lib.rs".into()]);
        assert!(md.contains("# Release Check") && md.contains("All green!") && md.contains("src/lib.rs"));
    }

    #[::core::prelude::v1::test]
    fn parses_rich_markdown_inline_callouts_toc_and_tasks() {
        use super::{parse_markdown_document, InlineStyleKind, MdBlock, MdCalloutKind};
        let src = "# Title\n\nHello **bold** and `code` and [link](https://example.com) and ~~old~~.\n\n> [!WARNING]\n> Watch out!\n\n- [x] Done task\n- [ ] Open task\n\n## Details\n```rust\nfn main() {}\n```\n";
        let doc = parse_markdown_document(src);
        assert_eq!(doc.toc.len(), 2);
        assert_eq!(doc.toc[0].title, "Title");
        assert_eq!(doc.toc[1].title, "Details");
        assert_eq!(doc.tasks_done, 1);
        assert_eq!(doc.tasks_total, 2);
        assert!(doc.blocks.iter().any(|b| matches!(b, MdBlock::Callout { kind: MdCalloutKind::Warning, .. })));
        if let Some(MdBlock::Paragraph(p)) = doc.blocks.get(1) {
            assert!(p.plain.contains("bold") && p.plain.contains("code") && p.plain.contains("link"));
            assert!(p.spans.iter().any(|(_, k)| *k == InlineStyleKind::Bold));
            assert!(p.spans.iter().any(|(_, k)| *k == InlineStyleKind::Code));
            assert!(p.spans.iter().any(|(_, k)| *k == InlineStyleKind::Link));
            assert!(p.spans.iter().any(|(_, k)| *k == InlineStyleKind::Strikethrough));
        } else {
            panic!("expected paragraph with inline spans");
        }
    }
}

// =============================================================================
// High-Performance Cached Markdown AST + Inline Style Engine (Zero Frame Re-Parse)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineStyleKind {
    Bold,
    Italic,
    Code,
    Strikethrough,
    Link,
}

#[derive(Debug, Clone)]
pub struct ParsedInlineText {
    pub plain: String,
    pub spans: Vec<(std::ops::Range<usize>, InlineStyleKind)>,
    pub links: Vec<(std::ops::Range<usize>, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MdCalloutKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Debug, Clone)]
pub struct MdTocItem {
    pub level: u8,
    pub title: String,
    pub block_idx: usize,
}

#[derive(Debug, Clone)]
pub struct MdHtmlCard {
    pub title: ParsedInlineText,
    pub body: ParsedInlineText,
    pub image_src: Option<String>,
    pub image_alt: String,
}

#[derive(Debug, Clone)]
pub enum MdBlock {
    Heading { level: u8, text: ParsedInlineText },
    Paragraph(ParsedInlineText),
    Callout { kind: MdCalloutKind, body: ParsedInlineText },
    Blockquote(ParsedInlineText),
    TaskItem { checked: bool, text: ParsedInlineText },
    Bullet { indent: u8, text: ParsedInlineText },
    Numbered { num: String, text: ParsedInlineText },
    CodeBlock { lang: String, code: String, line_count: usize },
    Table { headers: Vec<String>, rows: Vec<Vec<String>> },
    HtmlCardGrid(Vec<MdHtmlCard>),
    Image { alt: String, src: String },
    HorizontalRule,
}

#[derive(Debug, Clone)]
pub struct ParsedMarkdownDoc {
    pub blocks: Vec<MdBlock>,
    pub toc: Vec<MdTocItem>,
    pub word_count: usize,
    pub total_lines: usize,
    pub tasks_done: usize,
    pub tasks_total: usize,
}

pub fn decode_html_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&middot;", "·")
}

fn strip_html_tag_keep_inner(s: &str, open_tag: &str, close_tag: &str, md_wrap: &str) -> String {
    let mut out = s.to_string();
    let lower_open = open_tag.to_ascii_lowercase();
    let lower_close = close_tag.to_ascii_lowercase();
    let mut safety = 0;
    while safety < 64 {
        safety += 1;
        let low = out.to_ascii_lowercase();
        let Some(pos) = low.find(&lower_open) else {
            break;
        };
        let Some(gt_rel) = low[pos..].find('>') else {
            break;
        };
        let content_start = pos + gt_rel + 1;
        let Some(end_rel) = low[content_start..].find(&lower_close) else {
            // Strip unmatched open tag
            out.replace_range(pos..content_start, "");
            continue;
        };
        let content_end = content_start + end_rel;
        let inner = out[content_start..content_end].to_string();
        let full_end = content_end + close_tag.len();
        let repl = if md_wrap.is_empty() {
            inner
        } else {
            format!("{md_wrap}{inner}{md_wrap}")
        };
        out.replace_range(pos..full_end, &repl);
    }
    out
}

fn strip_all_remaining_html_tags(s: &str) -> String {
    if !s.contains('<') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in s.chars() {
        if !in_tag && ch == '<' {
            in_tag = true;
            tag_buf.clear();
            tag_buf.push(ch);
        } else if in_tag {
            tag_buf.push(ch);
            if ch == '>' {
                in_tag = false;
                let low = tag_buf.to_ascii_lowercase();
                // Keep non-HTML angle expressions like `<ver>` or `<cmd>` or `<path>` intact!
                let is_known_html = [
                    "<a ", "</a>", "<div", "</div>", "<p ", "<p>", "</p>", "<span", "</span>",
                    "<br", "<hr", "<img", "<table", "</table>", "<tr", "</tr>", "<td", "</td>",
                    "<th", "</th>", "<thead", "</thead>", "<tbody", "</tbody>", "<h1", "</h1>",
                    "<h2", "</h2>", "<h3", "</h3>", "<h4", "</h4>", "<sub", "</sub>", "<sup",
                    "</sup>", "<center", "</center>", "<picture", "</picture>", "<source",
                    "<details", "</details>", "<summary", "</summary>", "<!--",
                ]
                .iter()
                .any(|p| low.starts_with(p));
                if !is_known_html {
                    out.push_str(&tag_buf);
                } else if low.starts_with("<br") {
                    out.push(' ');
                }
            }
        } else {
            out.push(ch);
        }
    }
    if in_tag {
        out.push_str(&tag_buf);
    }
    out
}

fn normalize_inline_html(raw: &str) -> String {
    if !raw.contains('<') && !raw.contains('&') {
        return raw.to_string();
    }
    let mut s = raw.to_string();
    s = strip_html_tag_keep_inner(&s, "<code", "</code>", "`");
    s = strip_html_tag_keep_inner(&s, "<kbd", "</kbd>", "`");
    s = strip_html_tag_keep_inner(&s, "<strong", "</strong>", "**");
    s = strip_html_tag_keep_inner(&s, "<b>", "</b>", "**");
    s = strip_html_tag_keep_inner(&s, "<em", "</em>", "*");
    s = strip_html_tag_keep_inner(&s, "<i>", "</i>", "*");
    s = strip_all_remaining_html_tags(&s);
    decode_html_entities(&s)
}

fn extract_html_attr(tag: &str, attr: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let needle = format!("{attr}=\"");
    if let Some(pos) = low.find(&needle) {
        let start = pos + needle.len();
        if let Some(end) = tag[start..].find('"') {
            return Some(decode_html_entities(tag[start..start + end].trim()));
        }
    }
    let needle_sq = format!("{attr}='");
    if let Some(pos) = low.find(&needle_sq) {
        let start = pos + needle_sq.len();
        if let Some(end) = tag[start..].find('\'') {
            return Some(decode_html_entities(tag[start..start + end].trim()));
        }
    }
    None
}

fn parse_html_img_tag(raw: &str) -> Option<(String, String)> {
    let low = raw.to_ascii_lowercase();
    let img_pos = low.find("<img ")?;
    let end_rel = low[img_pos..].find('>')?;
    let tag = &raw[img_pos..=img_pos + end_rel];
    let src = extract_html_attr(tag, "src")?;
    if src.is_empty() {
        return None;
    }
    let alt = extract_html_attr(tag, "alt").unwrap_or_default();
    Some((alt, src))
}

fn extract_first_html_tag_inner(raw: &str, tag_name: &str) -> Option<(String, String)> {
    let low = raw.to_ascii_lowercase();
    let open = format!("<{tag_name}");
    let close = format!("</{tag_name}>");
    let pos = low.find(&open)?;
    let gt_rel = low[pos..].find('>')?;
    let start = pos + gt_rel + 1;
    let end_rel = low[start..].find(&close)?;
    let inner = raw[start..start + end_rel].trim().to_string();
    let mut without = String::with_capacity(raw.len());
    without.push_str(&raw[..pos]);
    without.push(' ');
    without.push_str(&raw[start + end_rel + close.len()..]);
    Some((inner, without))
}

fn parse_html_table_cards(table_html: &str) -> Vec<MdHtmlCard> {
    let mut cards = Vec::new();
    let mut cursor = 0usize;
    let low_full = table_html.to_ascii_lowercase();
    while let Some(rel_td) = low_full[cursor..].find("<td") {
        let td_start = cursor + rel_td;
        let Some(gt_rel) = low_full[td_start..].find('>') else {
            break;
        };
        let cell_start = td_start + gt_rel + 1;
        let Some(end_rel) = low_full[cell_start..].find("</td>") else {
            break;
        };
        let cell_html = &table_html[cell_start..cell_start + end_rel];
        cursor = cell_start + end_rel + 5;

        let img_opt = parse_html_img_tag(cell_html);
        let (title_raw, rest_html) = extract_first_html_tag_inner(cell_html, "h3")
            .or_else(|| extract_first_html_tag_inner(cell_html, "h4"))
            .or_else(|| extract_first_html_tag_inner(cell_html, "h2"))
            .unwrap_or_else(|| (String::new(), cell_html.to_string()));
        let title = parse_markdown_inline(&title_raw);
        let body = parse_markdown_inline(rest_html.trim());
        if !title.plain.is_empty() || !body.plain.is_empty() || img_opt.is_some() {
            cards.push(MdHtmlCard {
                title,
                body,
                image_src: img_opt.as_ref().map(|(_, s)| s.clone()),
                image_alt: img_opt.map(|(a, _)| a).unwrap_or_default(),
            });
        }
    }
    cards
}

fn percent_decode_basic(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses a `file://` link URL (with optional `#L<line>` or `#L<start>-L<end>` fragment)
/// into `(PathBuf, Option<usize>)`, handling Windows drive URIs and basic `%20` decoding.
pub fn parse_file_link_target(url: &str) -> Option<(std::path::PathBuf, Option<usize>)> {
    let trimmed = url.trim();
    let rest = if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("file://") {
        &trimmed[7..]
    } else {
        return None;
    };
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let (raw_path, fragment) = match rest.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (rest, None),
    };
    let mut decoded = percent_decode_basic(raw_path);
    let db = decoded.as_bytes();
    if db.len() >= 3 && db[0] == b'/' && db[1].is_ascii_alphabetic() && db[2] == b':' {
        decoded.remove(0);
    }
    if decoded.is_empty() {
        return None;
    }
    let line = fragment.and_then(|frag| {
        let f = frag.trim();
        let num_part = f.strip_prefix('L').or_else(|| f.strip_prefix('l')).unwrap_or(f);
        let digits: String = num_part.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            None
        } else {
            digits.parse::<usize>().ok()
        }
    });
    Some((std::path::PathBuf::from(decoded), line))
}

fn strip_wrapping_md_markers(mut s: &str) -> &str {
    loop {
        if let Some(inner) = s.strip_prefix("**").and_then(|x| x.strip_suffix("**")) {
            s = inner;
        } else if let Some(inner) = s.strip_prefix('*').and_then(|x| x.strip_suffix('*')) {
            s = inner;
        } else if let Some(inner) = s.strip_prefix('`').and_then(|x| x.strip_suffix('`')) {
            s = inner;
        } else {
            break;
        }
    }
    s
}

fn push_styled_with_nested_code(
    inner: &str,
    outer_style: InlineStyleKind,
    plain: &mut String,
    spans: &mut Vec<(std::ops::Range<usize>, InlineStyleKind)>,
) {
    let mut bi = 0usize;
    let ib = inner.as_bytes();
    while bi < ib.len() {
        if ib[bi] == b'`' {
            if let Some(c_end) = inner[bi + 1..].find('`') {
                let code_seg = &inner[bi + 1..bi + 1 + c_end];
                if !code_seg.is_empty() {
                    let s = plain.len();
                    plain.push_str(code_seg);
                    let e = plain.len();
                    spans.push((s..e, InlineStyleKind::Code));
                    bi += 2 + c_end;
                    continue;
                }
            }
        }
        let next_tick = inner[bi..].find('`').unwrap_or(inner.len() - bi);
        let seg_len = if next_tick == 0 {
            inner[bi..].chars().next().map(|c| c.len_utf8()).unwrap_or(1)
        } else {
            next_tick
        };
        let seg = &inner[bi..bi + seg_len];
        let s = plain.len();
        plain.push_str(seg);
        let e = plain.len();
        if s < e {
            spans.push((s..e, outer_style));
        }
        bi += seg_len;
    }
}

/// Parses Markdown inline syntax (`**bold**`, `__bold__`, `*italic*`, `` `code` ``,
/// `~~strike~~`, `[label](url)`) plus inline HTML (`<code>`, `<strong>`, entities)
/// into plain UTF-8 text + byte-boundary highlight spans for zero-bloat GPUI `StyledText`.
pub fn parse_markdown_inline(input: &str) -> ParsedInlineText {
    let normalized = normalize_inline_html(input);
    let input = normalized.as_str();
    let mut plain = String::with_capacity(input.len());
    let mut spans: Vec<(std::ops::Range<usize>, InlineStyleKind)> = Vec::new();
    let mut links: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        // 1. Inline code: `...`
        if bytes[i] == b'`' {
            if let Some(rel_end) = input[i + 1..].find('`') {
                let inner = &input[i + 1..i + 1 + rel_end];
                if !inner.is_empty() {
                    let start = plain.len();
                    plain.push_str(inner);
                    let end = plain.len();
                    spans.push((start..end, InlineStyleKind::Code));
                    i += 2 + rel_end;
                    continue;
                }
            }
        }
        // 2. Bold: **...** or __...__ (supports nested `inline code` cleanly!)
        if i + 1 < len && ((bytes[i] == b'*' && bytes[i + 1] == b'*') || (bytes[i] == b'_' && bytes[i + 1] == b'_')) {
            let delim = if bytes[i] == b'*' { "**" } else { "__" };
            if let Some(rel_end) = input[i + 2..].find(delim) {
                let inner = &input[i + 2..i + 2 + rel_end];
                if !inner.is_empty() {
                    push_styled_with_nested_code(inner, InlineStyleKind::Bold, &mut plain, &mut spans);
                    i += 4 + rel_end;
                    continue;
                }
            }
        }
        // 3. Strikethrough: ~~...~~
        if i + 1 < len && bytes[i] == b'~' && bytes[i + 1] == b'~' {
            if let Some(rel_end) = input[i + 2..].find("~~") {
                let inner = &input[i + 2..i + 2 + rel_end];
                if !inner.is_empty() {
                    let start = plain.len();
                    plain.push_str(inner);
                    let end = plain.len();
                    spans.push((start..end, InlineStyleKind::Strikethrough));
                    i += 4 + rel_end;
                    continue;
                }
            }
        }
        // 4. Link: [label](url)
        if bytes[i] == b'[' {
            if let Some(cb) = input[i + 1..].find("](") {
                let after_mid = i + 1 + cb + 2;
                if let Some(cp) = input[after_mid..].find(')') {
                    let raw_label = &input[i + 1..i + 1 + cb];
                    let label = strip_wrapping_md_markers(raw_label);
                    let url = &input[after_mid..after_mid + cp];
                    if !label.is_empty() {
                        let start = plain.len();
                        plain.push_str(label);
                        let end = plain.len();
                        spans.push((start..end, InlineStyleKind::Link));
                        links.push((start..end, url.to_string()));
                        i = after_mid + cp + 1;
                        continue;
                    }
                }
            }
        }
        // 5. Italic: *...* (supports nested `inline code` cleanly!)
        if bytes[i] == b'*' {
            if let Some(rel_end) = input[i + 1..].find('*') {
                let inner = &input[i + 1..i + 1 + rel_end];
                if !inner.is_empty() && !inner.starts_with(' ') && !inner.ends_with(' ') {
                    push_styled_with_nested_code(inner, InlineStyleKind::Italic, &mut plain, &mut spans);
                    i += 2 + rel_end;
                    continue;
                }
            }
        }
        // Regular UTF-8 char
        if let Some(ch) = input[i..].chars().next() {
            plain.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    ParsedInlineText { plain, spans, links }
}

fn is_md_table_sep(line: &str) -> bool {
    let tr = line.trim().trim_matches('|');
    if tr.is_empty() || !tr.contains('-') {
        return false;
    }
    tr.split('|').all(|cell| {
        let c = cell.trim();
        !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')
    })
}

fn split_md_table_row(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|c| parse_markdown_inline(c.trim()).plain)
        .collect()
}

fn parse_md_numbered(line: &str) -> Option<(String, &str)> {
    let dot = line.find(". ")?;
    if dot == 0 || dot > 4 {
        return None;
    }
    let num = &line[..dot];
    if num.chars().all(|c| c.is_ascii_digit()) {
        Some((num.to_string(), &line[dot + 2..]))
    } else {
        None
    }
}

fn parse_md_image_line(trimmed: &str) -> Option<(String, String)> {
    let rest = trimmed.strip_prefix("![")?;
    let mid = rest.find("](")?;
    let alt = rest[..mid].trim().to_string();
    let tail = &rest[mid + 2..];
    let end = tail.find(')')?;
    let src = tail[..end].trim().trim_matches('"').to_string();
    if src.is_empty() {
        None
    } else {
        Some((alt, src))
    }
}

/// Parses an entire Markdown document once into cached blocks, TOC headings, and task counts.
pub fn parse_markdown_document(raw: &str) -> ParsedMarkdownDoc {
    let lines: Vec<&str> = raw.lines().collect();
    let total_lines = lines.len();
    let word_count = raw.split_whitespace().count();
    let mut blocks: Vec<MdBlock> = Vec::with_capacity((total_lines / 2).max(16));
    let mut toc: Vec<MdTocItem> = Vec::new();
    let mut tasks_done = 0usize;
    let mut tasks_total = 0usize;
    let mut para_buf: Vec<&str> = Vec::new();

    let flush_para = |buf: &mut Vec<&str>, out: &mut Vec<MdBlock>| {
        if buf.is_empty() {
            return;
        }
        let joined = buf.join(" ");
        buf.clear();
        let parsed = parse_markdown_inline(joined.trim());
        if !parsed.plain.is_empty() {
            out.push(MdBlock::Paragraph(parsed));
        }
    };

    let mut i = 0usize;
    while i < lines.len() {
        let raw_line = lines[i];
        let trimmed = raw_line.trim();

        // 1. Fenced code block
        if trimmed.starts_with("```") {
            flush_para(&mut para_buf, &mut blocks);
            let lang = trimmed.trim_start_matches('`').trim().to_string();
            let mut code_lines: Vec<&str> = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            let line_count = code_lines.len();
            blocks.push(MdBlock::CodeBlock {
                lang,
                code: code_lines.join("\n"),
                line_count,
            });
            continue;
        }

        // 2. Empty line
        if trimmed.is_empty() {
            flush_para(&mut para_buf, &mut blocks);
            i += 1;
            continue;
        }

        // 3. Horizontal rule
        if (trimmed.len() >= 3 && trimmed.chars().all(|c| c == '-' || c == ' '))
            || (trimmed.len() >= 3 && trimmed.chars().all(|c| c == '*' || c == ' '))
            || (trimmed.len() >= 3 && trimmed.chars().all(|c| c == '_' || c == ' '))
        {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(MdBlock::HorizontalRule);
            i += 1;
            continue;
        }

        // 4. Standalone Image (`![alt](src)`) or HTML `<img>` / `<a ...><img ...></a>`
        if let Some((alt, src)) = parse_md_image_line(trimmed) {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(MdBlock::Image { alt, src });
            i += 1;
            continue;
        }
        let low_trim = trimmed.to_ascii_lowercase();
        // 4b. GitHub HTML `<table>...</table>` showcase grid (e.g. README screenshots)
        if low_trim.starts_with("<table") {
            flush_para(&mut para_buf, &mut blocks);
            let mut html_buf = String::from(trimmed);
            i += 1;
            let mut scanned = 0usize;
            while i < lines.len() && !html_buf.to_ascii_lowercase().contains("</table>") && scanned < 160 {
                html_buf.push(' ');
                html_buf.push_str(lines[i].trim());
                i += 1;
                scanned += 1;
            }
            let cards = parse_html_table_cards(&html_buf);
            if !cards.is_empty() {
                blocks.push(MdBlock::HtmlCardGrid(cards));
            }
            continue;
        }
        // 4c. Standalone HTML wrapper / comment / image / heading lines
        if low_trim.starts_with("<!--") {
            flush_para(&mut para_buf, &mut blocks);
            while i < lines.len() && !lines[i].contains("-->") {
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            continue;
        }
        if low_trim.starts_with("<hr") {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(MdBlock::HorizontalRule);
            i += 1;
            continue;
        }
        if (low_trim.starts_with("<img ") || (low_trim.starts_with("<a ") && low_trim.contains("<img ")))
            && !low_trim.contains("<td")
        {
            if let Some((alt, src)) = parse_html_img_tag(trimmed) {
                flush_para(&mut para_buf, &mut blocks);
                blocks.push(MdBlock::Image { alt, src });
                i += 1;
                continue;
            }
        }
        if matches!(
            low_trim.as_str(),
            "<div align=\"center\">"
                | "<div align='center'>"
                | "<div>"
                | "</div>"
                | "<p align=\"center\">"
                | "<p align='center'>"
                | "<p>"
                | "</p>"
                | "<br>"
                | "<br/>"
                | "<br />"
                | "<center>"
                | "</center>"
        ) {
            flush_para(&mut para_buf, &mut blocks);
            i += 1;
            continue;
        }
        if let Some((lvl, tag_name)) = if low_trim.starts_with("<h1") {
            Some((1u8, "h1"))
        } else if low_trim.starts_with("<h2") {
            Some((2u8, "h2"))
        } else if low_trim.starts_with("<h3") {
            Some((3u8, "h3"))
        } else if low_trim.starts_with("<h4") {
            Some((4u8, "h4"))
        } else {
            None
        } {
            if let Some((inner_h, _)) = extract_first_html_tag_inner(trimmed, tag_name) {
                flush_para(&mut para_buf, &mut blocks);
                let parsed = parse_markdown_inline(&inner_h);
                if !parsed.plain.is_empty() {
                    let block_idx = blocks.len();
                    if lvl <= 3 {
                        toc.push(MdTocItem {
                            level: lvl,
                            title: parsed.plain.clone(),
                            block_idx,
                        });
                    }
                    blocks.push(MdBlock::Heading {
                        level: lvl,
                        text: parsed,
                    });
                }
                i += 1;
                continue;
            }
        }

        // 5. Table
        if trimmed.contains('|') && i + 1 < lines.len() && is_md_table_sep(lines[i + 1]) {
            flush_para(&mut para_buf, &mut blocks);
            let headers = split_md_table_row(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() {
                let rl = lines[i].trim();
                if rl.is_empty() || !rl.contains('|') {
                    break;
                }
                rows.push(split_md_table_row(rl));
                i += 1;
            }
            blocks.push(MdBlock::Table { headers, rows });
            continue;
        }

        // 6. Blockquote / GitHub Callout (`> [!NOTE]`, `> [!TIP]`, `> [!IMPORTANT]`, `> [!WARNING]`, `> [!CAUTION]`)
        if trimmed.starts_with('>') {
            flush_para(&mut para_buf, &mut blocks);
            let mut q_lines: Vec<String> = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('>') {
                q_lines.push(lines[i].trim().trim_start_matches('>').trim().to_string());
                i += 1;
            }
            let first = q_lines.first().map(|s| s.trim()).unwrap_or("");
            let callout_kind = match first.to_ascii_uppercase().as_str() {
                "[!NOTE]" => Some(MdCalloutKind::Note),
                "[!TIP]" => Some(MdCalloutKind::Tip),
                "[!IMPORTANT]" => Some(MdCalloutKind::Important),
                "[!WARNING]" => Some(MdCalloutKind::Warning),
                "[!CAUTION]" => Some(MdCalloutKind::Caution),
                _ => None,
            };
            if let Some(kind) = callout_kind {
                let body_str = q_lines.iter().skip(1).cloned().collect::<Vec<_>>().join(" ");
                blocks.push(MdBlock::Callout {
                    kind,
                    body: parse_markdown_inline(body_str.trim()),
                });
            } else {
                blocks.push(MdBlock::Blockquote(parse_markdown_inline(&q_lines.join(" "))));
            }
            continue;
        }

        // 7. Headings H1..H4
        if let Some((level, rest)) = trimmed
            .strip_prefix("#### ")
            .map(|r| (4u8, r))
            .or_else(|| trimmed.strip_prefix("### ").map(|r| (3u8, r)))
            .or_else(|| trimmed.strip_prefix("## ").map(|r| (2u8, r)))
            .or_else(|| trimmed.strip_prefix("# ").map(|r| (1u8, r)))
        {
            flush_para(&mut para_buf, &mut blocks);
            let parsed = parse_markdown_inline(rest);
            let block_idx = blocks.len();
            if level <= 3 {
                toc.push(MdTocItem {
                    level,
                    title: parsed.plain.clone(),
                    block_idx,
                });
            }
            blocks.push(MdBlock::Heading {
                level,
                text: parsed,
            });
            i += 1;
            continue;
        }

        // 8. Task list checkboxes
        if let Some(rest) = trimmed
            .strip_prefix("- [x] ")
            .or_else(|| trimmed.strip_prefix("- [X] "))
            .or_else(|| trimmed.strip_prefix("* [x] "))
            .or_else(|| trimmed.strip_prefix("* [X] "))
        {
            flush_para(&mut para_buf, &mut blocks);
            tasks_total += 1;
            tasks_done += 1;
            blocks.push(MdBlock::TaskItem {
                checked: true,
                text: parse_markdown_inline(rest),
            });
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("- [ ] ")
            .or_else(|| trimmed.strip_prefix("* [ ] "))
        {
            flush_para(&mut para_buf, &mut blocks);
            tasks_total += 1;
            blocks.push(MdBlock::TaskItem {
                checked: false,
                text: parse_markdown_inline(rest),
            });
            i += 1;
            continue;
        }

        // 9. Bullet list
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            flush_para(&mut para_buf, &mut blocks);
            let indent = ((raw_line.len() - raw_line.trim_start().len()) / 2).min(3) as u8;
            blocks.push(MdBlock::Bullet {
                indent,
                text: parse_markdown_inline(rest),
            });
            i += 1;
            continue;
        }

        // 10. Numbered list
        if let Some((num, rest)) = parse_md_numbered(trimmed) {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(MdBlock::Numbered {
                num,
                text: parse_markdown_inline(rest),
            });
            i += 1;
            continue;
        }

        para_buf.push(trimmed);
        i += 1;
    }
    flush_para(&mut para_buf, &mut blocks);

    ParsedMarkdownDoc {
        blocks,
        toc,
        word_count,
        total_lines,
        tasks_done,
        tasks_total,
    }
}

/// Persisted snapshot entry for every Creator Mode file/skill/rule/workflow/theme/icon modification.
/// Stored in `<project>/.nakroth/creator-versions.json` so every edit supports inline Diff & 1-click Rollback.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CreatorVersionRecord {
    pub id: String,
    pub version: u32,
    pub rel_path: String,
    pub label: String,
    pub created_epoch_secs: u64,
    pub existed_before: bool,
    pub previous_content: Option<String>,
    #[serde(default)]
    pub new_content_preview: String,
    pub new_size_bytes: usize,
    pub rolled_back: bool,
}

pub fn creator_versions_store_path(project_root: &std::path::Path) -> std::path::PathBuf {
    project_root.join(".nakroth").join("creator-versions.json")
}

pub fn load_creator_versions(project_root: &std::path::Path) -> Vec<CreatorVersionRecord> {
    let store = creator_versions_store_path(project_root);
    let Ok(raw) = std::fs::read_to_string(&store) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<CreatorVersionRecord>>(&raw).unwrap_or_default()
}

pub fn record_creator_version(
    project_root: &std::path::Path,
    rel_path: &str,
    label: &str,
    existed_before: bool,
    previous_content: Option<String>,
    new_content: &str,
) -> CreatorVersionRecord {
    let mut list = load_creator_versions(project_root);
    let norm_path = rel_path.replace('\\', "/");
    let next_ver = list
        .iter()
        .filter(|r| r.rel_path.eq_ignore_ascii_case(&norm_path))
        .map(|r| r.version)
        .max()
        .unwrap_or(0)
        + 1;
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let preview: String = new_content.chars().take(640).collect();
    let rec = CreatorVersionRecord {
        id: format!("cv-{now_secs}-{nanos}-v{next_ver}"),
        version: next_ver,
        rel_path: norm_path,
        label: label.to_string(),
        created_epoch_secs: now_secs,
        existed_before,
        previous_content,
        new_content_preview: preview,
        new_size_bytes: new_content.len(),
        rolled_back: false,
    };
    list.push(rec.clone());
    if list.len() > 60 {
        let drop_cnt = list.len() - 60;
        list.drain(0..drop_cnt);
    }
    let store = creator_versions_store_path(project_root);
    if let Some(parent) = store.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = std::fs::write(&store, json);
    }
    rec
}

/// Computes compact unified diff preview lines (`'-'` removed, `'+'` added) for Creator Vault UI.
pub fn compute_compact_diff_lines(before: Option<&str>, after: &str) -> Vec<(char, String)> {
    let mut out = Vec::new();
    let old_lines: Vec<&str> = before.unwrap_or("").lines().take(24).collect();
    let new_lines: Vec<&str> = after.lines().take(24).collect();
    for ol in &old_lines {
        if !new_lines.contains(ol) {
            out.push(('-', (*ol).to_string()));
            if out.len() >= 8 {
                break;
            }
        }
    }
    for nl in &new_lines {
        if !old_lines.contains(nl) {
            out.push(('+', (*nl).to_string()));
            if out.len() >= 16 {
                break;
            }
        }
    }
    if out.is_empty() {
        out.push((' ', "No textual delta in preview window".to_string()));
    }
    out
}

pub fn mark_creator_version_rolled_back(project_root: &std::path::Path, version_id: &str) -> Option<CreatorVersionRecord> {
    let mut list = load_creator_versions(project_root);
    let idx = list.iter().position(|r| r.id == version_id)?;
    list[idx].rolled_back = true;
    let rec = list[idx].clone();
    let store = creator_versions_store_path(project_root);
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = std::fs::write(&store, json);
    }
    Some(rec)
}

pub fn rollback_creator_version(
    project_root: &std::path::Path,
    version_id: &str,
) -> Result<(String, std::path::PathBuf), String> {
    let mut list = load_creator_versions(project_root);
    let Some(idx) = list.iter().position(|r| r.id == version_id) else {
        return Err("Snapshot version not found".to_string());
    };
    let rec = list[idx].clone();
    let dest = project_root.join(&rec.rel_path);
    let summary = if rec.existed_before {
        let prev = rec.previous_content.unwrap_or_default();
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&dest, &prev).map_err(|e| format!("Rollback write failed: {e}"))?;
        format!(
            "Rolled back `{}` from v{} to previous state ({} B)",
            rec.rel_path,
            rec.version,
            prev.len()
        )
    } else {
        if dest.exists() {
            std::fs::remove_file(&dest).map_err(|e| format!("Rollback remove failed: {e}"))?;
        }
        format!(
            "Rolled back v{} — removed newly created `{}`",
            rec.version, rec.rel_path
        )
    };
    list[idx].rolled_back = true;
    let store = creator_versions_store_path(project_root);
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = std::fs::write(&store, json);
    }
    Ok((summary, dest))
}

#[cfg(test)]
mod creator_versioning_tests {
    use super::*;

    #[test]
    fn records_versions_and_rolls_back_created_and_modified_artifacts() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("nakroth-cv-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();

        let rel = ".nakroth/skills/auditor.md";
        let full = dir.join(rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        let v1 = record_creator_version(&dir, rel, "Skill Forge", false, None, "version 1!");
        std::fs::write(&full, "version 1!").unwrap();
        assert_eq!(v1.version, 1);

        let prev = std::fs::read_to_string(&full).ok();
        let v2 = record_creator_version(&dir, rel, "Skill Forge", true, prev.clone(), "version 2!");
        std::fs::write(&full, "version 2!").unwrap();
        assert_eq!(v2.version, 2);

        let diff = compute_compact_diff_lines(prev.as_deref(), &v2.new_content_preview);
        assert!(diff.iter().any(|(k, s)| *k == '-' && s.contains("version 1!")));
        assert!(diff.iter().any(|(k, s)| *k == '+' && s.contains("version 2!")));

        let (msg2, _) = rollback_creator_version(&dir, &v2.id).unwrap();
        assert!(msg2.contains("Rolled back"));
        assert_eq!(std::fs::read_to_string(&full).unwrap(), "version 1!");

        let (msg1, _) = rollback_creator_version(&dir, &v1.id).unwrap();
        assert!(msg1.contains("removed newly created"));
        assert!(!full.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_github_html_tables_entities_and_nested_bold_code() {
        let md = r#"
# Title

- **Always use `--release -j 2`:** Run `cargo test` &amp; build.

<table><tr><td width="50%"><h3>1. Editor Mode (<code>Ctrl+1</code>)</h3><p>120 FPS &amp; LSP</p><a href="docs/screenshots/editor.png"><img src="docs/screenshots/editor.png" alt="Editor" width="100%"/></a></td><td width="50%"><h3>2. Fleet Mode</h3><p>Multi-Agent Lanes</p></td></tr></table>
"#;
        let doc = parse_markdown_document(md);
        let bullet = doc.blocks.iter().find_map(|b| match b {
            MdBlock::Bullet { text, .. } => Some(text),
            _ => None,
        }).unwrap();
        assert!(!bullet.plain.contains('`'), "nested backticks must be stripped: {}", bullet.plain);
        assert!(bullet.plain.contains("--release -j 2"));
        assert!(bullet.plain.contains("cargo test & build"));

        let cards = doc.blocks.iter().find_map(|b| match b {
            MdBlock::HtmlCardGrid(c) => Some(c),
            _ => None,
        }).unwrap();
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].title.plain, "1. Editor Mode (Ctrl+1)");
        assert!(cards[0].body.plain.contains("120 FPS & LSP"));
        assert_eq!(cards[0].image_src.as_deref(), Some("docs/screenshots/editor.png"));
        assert_eq!(cards[1].title.plain, "2. Fleet Mode");
    }
}

#[cfg(test)]
mod markdown_inline_tests {
    use super::*;
    use std::path::PathBuf;

    fn assert_spans_valid(parsed: &ParsedInlineText) {
        let mut prev_end = 0usize;
        for (range, _) in &parsed.spans {
            assert!(range.start < range.end, "empty/inverted span: {range:?}");
            assert!(range.start >= prev_end, "overlapping or out-of-order span: {range:?} after {prev_end}");
            assert!(range.end <= parsed.plain.len(), "span out of bounds: {range:?} > {}", parsed.plain.len());
            assert!(parsed.plain.is_char_boundary(range.start), "start not char boundary: {}", range.start);
            assert!(parsed.plain.is_char_boundary(range.end), "end not char boundary: {}", range.end);
            prev_end = range.end;
        }
        for (range, _) in &parsed.links {
            assert!(range.start < range.end);
            assert!(range.end <= parsed.plain.len());
            assert!(parsed.plain.is_char_boundary(range.start));
            assert!(parsed.plain.is_char_boundary(range.end));
        }
    }

    #[test]
    fn parses_bold_code_and_strikethrough() {
        let parsed = parse_markdown_inline("**bold** __alt__ `code` ~~gone~~");
        assert_eq!(parsed.plain, "bold alt code gone");
        assert_spans_valid(&parsed);
        assert!(parsed.links.is_empty());
        assert_eq!(
            parsed.spans,
            vec![
                (0..4, InlineStyleKind::Bold),
                (5..8, InlineStyleKind::Bold),
                (9..13, InlineStyleKind::Code),
                (14..18, InlineStyleKind::Strikethrough),
            ]
        );
    }

    #[test]
    fn parses_italic_with_nested_code_without_raw_markers() {
        let parsed = parse_markdown_inline("*(Catatan positif: `src/ui.ts:624-633` selesai)*");
        assert_eq!(parsed.plain, "(Catatan positif: src/ui.ts:624-633 selesai)");
        assert!(!parsed.plain.contains('*'));
        assert!(!parsed.plain.contains('`'));
        assert_spans_valid(&parsed);
        assert_eq!(
            parsed.spans,
            vec![
                (0..18, InlineStyleKind::Italic),
                (18..35, InlineStyleKind::Code),
                (35..44, InlineStyleKind::Italic),
            ]
        );
        assert_eq!(&parsed.plain[18..35], "src/ui.ts:624-633");
    }

    #[test]
    fn parses_links_and_strips_wrapping_markers() {
        let parsed = parse_markdown_inline(
            "See [memory.ts](file:///D:/Abel/src/memory.ts#L25) and [`foo.rs`](file:///home/user/foo.rs#L10) and [*bar*](https://example.com)",
        );
        assert_eq!(parsed.plain, "See memory.ts and foo.rs and bar");
        assert_spans_valid(&parsed);
        assert_eq!(
            parsed.links,
            vec![
                (4..13, "file:///D:/Abel/src/memory.ts#L25".to_string()),
                (18..24, "file:///home/user/foo.rs#L10".to_string()),
                (29..32, "https://example.com".to_string()),
            ]
        );
        assert_eq!(
            parsed.spans,
            vec![
                (4..13, InlineStyleKind::Link),
                (18..24, InlineStyleKind::Link),
                (29..32, InlineStyleKind::Link),
            ]
        );
    }

    #[test]
    fn parses_file_link_targets_with_windows_unix_ranges_and_percent_encoding() {
        assert_eq!(
            parse_file_link_target("file:///D:/path/to/file.ts#L25"),
            Some((PathBuf::from("D:/path/to/file.ts"), Some(25)))
        );
        assert_eq!(
            parse_file_link_target("file:///D:/path/to/file.ts#L25-L40"),
            Some((PathBuf::from("D:/path/to/file.ts"), Some(25)))
        );
        assert_eq!(
            parse_file_link_target("file:///home/user/file.rs#L10"),
            Some((PathBuf::from("/home/user/file.rs"), Some(10)))
        );
        assert_eq!(
            parse_file_link_target("file:///D:/My%20Docs/space%20file.md"),
            Some((PathBuf::from("D:/My Docs/space file.md"), None))
        );
        assert_eq!(parse_file_link_target("https://example.com#L10"), None);
        assert_eq!(parse_file_link_target("file://"), None);
    }
}
