use crate::{NakrothRootWindow, OpenDocumentKind, WorkspaceMode};
use gpui::{div, prelude::*, px, svg, Context, Div, MouseButton, Rgba};
use std::path::{Path, PathBuf};
use ui::{h_flex, v_flex};

/// Files at or above 5 MB automatically activate Large File Guard (Tree-sitter & minimap paused).
pub const LARGE_FILE_GUARD_BYTES: usize = 5 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassSurfaceKind {
    Sidebar,
    Content,
    Composer,
}

/// Embedded Interactive Web Preview Split Pane state (Item #17).
#[derive(Debug, Clone)]
pub struct WebPreviewSplitState {
    pub open: bool,
    pub url: String,
    pub dom_picker_active: bool,
    pub picked_selector: Option<String>,
    pub status_line: String,
    pub html_preview_lines: Vec<String>,
}

impl Default for WebPreviewSplitState {
    fn default() -> Self {
        Self {
            open: false,
            url: String::new(),
            dom_picker_active: false,
            picked_selector: None,
            status_line: "Idle · Click Reload to fetch live DOM snapshot".to_string(),
            html_preview_lines: Vec::new(),
        }
    }
}

/// Returns true when the OS CapsLock toggle state is currently active (Windows `VK_CAPITAL`).
pub fn is_caps_lock_active() -> bool {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        extern "system" {
            fn GetKeyState(nVirtKey: i32) -> i16;
        }
        const VK_CAPITAL: i32 = 0x14;
        unsafe { (GetKeyState(VK_CAPITAL) & 1) != 0 }
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Applies CapsLock × Shift casing rules to ASCII alphabetic keystrokes (GPUI 0.2.2 on Windows
/// does not fold `VK_CAPITAL` into `Keystroke::key_char`). Non-letters (digits, symbols) are untouched.
pub fn apply_caps_lock_to_str(raw: &str, shift: bool, caps_lock_on: bool) -> String {
    if !caps_lock_on || raw.len() != 1 {
        return raw.to_string();
    }
    let Some(ch) = raw.chars().next() else {
        return raw.to_string();
    };
    if !ch.is_ascii_alphabetic() {
        return raw.to_string();
    }
    if shift {
        ch.to_ascii_lowercase().to_string()
    } else {
        ch.to_ascii_uppercase().to_string()
    }
}

/// Resolves a printable keystroke across Editor, Composer, Search, Palette, and Interactive PTY,
/// including Spacebar (`key == "space"`) and live Windows CapsLock state.
pub fn resolve_typed_char(key: &str, key_char: Option<&str>, shift: bool) -> Option<String> {
    if key == "space" {
        return Some(" ".to_string());
    }
    if matches!(
        key,
        "control" | "shift" | "alt" | "platform" | "meta" | "capslock" | "numlock" | "scrolllock"
    ) {
        return None;
    }
    let raw = key_char.filter(|s| !s.is_empty() && !s.chars().any(|c| c.is_control()))?;
    Some(apply_caps_lock_to_str(raw, shift, is_caps_lock_active()))
}

/// Enumerates exact registered OS font family names once via Win32 `EnumFontFamiliesExW`
/// so we NEVER guess from `.ttf` filenames (e.g., `JetBrainsMonoNerdFont-Regular.ttf` registers
/// as `"JetBrainsMono NF"` / `"JetBrainsMono NFM"`, NOT `"JetBrains Mono"`).
#[cfg(target_os = "windows")]
fn installed_windows_font_families() -> &'static Vec<String> {
    static FAMILIES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    FAMILIES.get_or_init(|| {
        use std::ffi::c_void;
        #[repr(C)]
        struct LogFontW {
            lf_height: i32,
            lf_width: i32,
            lf_escapement: i32,
            lf_orientation: i32,
            lf_weight: i32,
            lf_italic: u8,
            lf_underline: u8,
            lf_strike_out: u8,
            lf_char_set: u8,
            lf_out_precision: u8,
            lf_clip_precision: u8,
            lf_quality: u8,
            lf_pitch_and_family: u8,
            lf_face_name: [u16; 32],
        }
        type EnumProc = unsafe extern "system" fn(*const LogFontW, *const c_void, u32, isize) -> i32;
        #[link(name = "user32")]
        extern "system" {
            fn GetDC(hwnd: *mut c_void) -> *mut c_void;
            fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
        }
        #[link(name = "gdi32")]
        extern "system" {
            fn EnumFontFamiliesExW(
                hdc: *mut c_void,
                lp_logfont: *const LogFontW,
                lp_proc: EnumProc,
                lparam: isize,
                dw_flags: u32,
            ) -> i32;
        }
        unsafe extern "system" fn callback(
            lf: *const LogFontW,
            _tm: *const c_void,
            _font_type: u32,
            lparam: isize,
        ) -> i32 {
            if !lf.is_null() && lparam != 0 {
                let vec_ref = &mut *(lparam as *mut Vec<String>);
                let raw = &(*lf).lf_face_name;
                let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
                if end > 0 {
                    let name = String::from_utf16_lossy(&raw[..end]);
                    if !name.starts_with('@') {
                        vec_ref.push(name);
                    }
                }
            }
            1
        }
        let mut out: Vec<String> = Vec::new();
        unsafe {
            let hdc = GetDC(std::ptr::null_mut());
            if !hdc.is_null() {
                let lf = LogFontW {
                    lf_height: 0,
                    lf_width: 0,
                    lf_escapement: 0,
                    lf_orientation: 0,
                    lf_weight: 0,
                    lf_italic: 0,
                    lf_underline: 0,
                    lf_strike_out: 0,
                    lf_char_set: 1, // DEFAULT_CHARSET
                    lf_out_precision: 0,
                    lf_clip_precision: 0,
                    lf_quality: 0,
                    lf_pitch_and_family: 0,
                    lf_face_name: [0u16; 32],
                };
                let lparam = (&mut out as *mut Vec<String>) as isize;
                EnumFontFamiliesExW(hdc, &lf, callback, lparam, 0);
                ReleaseDC(std::ptr::null_mut(), hdc);
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    })
}

pub(super) fn resolved_ui_font(configured: &str) -> String {
    #[cfg(target_os = "windows")]
    { windows_ui_font(configured, installed_windows_font_families()).to_string() }
    #[cfg(not(target_os = "windows"))]
    { configured.trim().to_string() }
}

#[cfg(any(target_os = "windows", test))]
fn windows_ui_font<'a>(configured: &str, families: &'a [String]) -> &'a str {
    [configured.trim(), "Segoe UI", "Arial"].into_iter()
        .find_map(|name| families.iter().find(|f| f.eq_ignore_ascii_case(name)))
        .map_or("Segoe UI", String::as_str)
}

/// Resolves the requested monospace family or an installed alternative on Windows.
pub fn resolved_mono_font(configured: &str) -> String {
    #[cfg(target_os = "windows")]
    { windows_mono_font(configured, installed_windows_font_families()) }
    #[cfg(not(target_os = "windows"))]
    {
        let trimmed = configured.trim();
        if trimmed.is_empty() { default_os_mono_font().to_string() } else { trimmed.to_string() }
    }
}

#[cfg(any(target_os = "windows", test))]
fn windows_mono_font(configured: &str, families: &[String]) -> String {
    let trimmed = configured.trim();
    let trimmed = if trimmed.is_empty() { "Consolas" } else { trimmed };
    {
        let find_exact = |name: &str| -> Option<String> {
            families
                .iter()
                .find(|f| f.eq_ignore_ascii_case(name))
                .cloned()
        };
        if let Some(exact) = find_exact(trimmed) {
            return exact;
        }
        // Smart alias resolution to exact registered DirectWrite Nerd Font / Monospace families
        let norm: String = trimmed
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let aliases: &[&str] = if norm.contains("jetbrains") {
            &[
                "JetBrains Mono",
                "JetBrainsMono NFM",
                "JetBrainsMono Nerd Font Mono",
                "JetBrainsMono NF",
                "JetBrainsMono Nerd Font",
                "JetBrainsMonoNL NFM",
                "JetBrainsMonoNL NF",
            ]
        } else if norm.contains("caskaydia") || norm.contains("cascadia") {
            &[
                "CaskaydiaCove NFM",
                "CaskaydiaCove Nerd Font Mono",
                "CaskaydiaCove NF",
                "CaskaydiaCove Nerd Font",
                "Cascadia Mono",
                "Cascadia Code",
            ]
        } else if norm.contains("fira") {
            &["Fira Code", "FiraCode NFM", "FiraCode Nerd Font Mono", "FiraCode NF"]
        } else if norm.contains("meslo") {
            &["MesloLGS NF", "MesloLGM NFM", "MesloLGS Nerd Font Mono", "MesloLGM NF"]
        } else {
            &[]
        };
        for cand in aliases {
            if let Some(exact) = find_exact(cand) {
                return exact;
            }
        }
        for fb in ["Cascadia Mono", "Cascadia Code", "Consolas", "Courier New", "JetBrains Mono",
                   "JetBrainsMono NFM", "JetBrainsMono NF", "CaskaydiaCove NFM", "CaskaydiaCove NF",
                   "Fira Code", "FiraCode NFM", "MesloLGS NF", "Source Code Pro"] {
            if let Some(exact) = find_exact(fb) {
                return exact;
            }
        }
        "Consolas".to_string()
    }
}

/// Returns up to 4 real installed monospace/Nerd Font family names on this machine for Settings quick picks.
pub fn installed_mono_font_choices() -> Vec<String> {
    #[cfg(target_os = "windows")]
    {
        let families = installed_windows_font_families();
        let preferred = [
            "Consolas",
            "Cascadia Mono",
            "Cascadia Code",
            "JetBrains Mono",
            "JetBrainsMono NFM",
            "JetBrainsMono NF",
            "CaskaydiaCove NFM",
            "CaskaydiaCove NF",
            "Fira Code",
            "FiraCode NFM",
            "MesloLGS NF",
        ];
        let mut picks: Vec<String> = Vec::new();
        for cand in preferred {
            if let Some(exact) = families.iter().find(|f| f.eq_ignore_ascii_case(cand)) {
                if !picks.iter().any(|p| p.eq_ignore_ascii_case(exact)) {
                    picks.push(exact.clone());
                }
                if picks.len() >= 4 {
                    break;
                }
            }
        }
        if picks.is_empty() {
            picks.push("Consolas".to_string());
        }
        picks
    }
    #[cfg(not(target_os = "windows"))]
    {
        vec![
            "JetBrains Mono".to_string(),
            "Fira Code".to_string(),
            "Menlo".to_string(),
            "DejaVu Sans Mono".to_string(),
        ]
    }
}

/// Font-accurate monospace cell advance ratio (`char_w / font_size`) shared between
/// ConPTY grid sizing (`compute_terminal_grid_size`) and GPUI terminal column rendering.
pub fn mono_font_char_ratio(resolved_font: &str) -> f32 {
    let lc = resolved_font.to_ascii_lowercase();
    if lc.contains("consolas") {
        0.550
    } else if lc.contains("cascadia") || lc.contains("caskaydia") {
        0.586
    } else {
        0.600
    }
}

#[cfg(not(target_os = "windows"))]
fn default_os_mono_font() -> &'static str {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else {
        "DejaVu Sans Mono"
    }
}

/// Returns true if `path` is a common screenshot/image format for AI Vision drop.
pub fn is_image_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico"
    )
}

impl NakrothRootWindow {
    /// Per-Surface Window Material & Glass Tuner (Item #19):
    /// applies independent opacity tuned for Sidebar, Content Coat, and Composer/Popup.
    pub fn surface_bg_for(&self, surface: GlassSurfaceKind, base: Rgba) -> Rgba {
        let has_blur = self.settings.window_blur_mode != "off";
        let has_custom_bg = !self.custom_bg_frames.is_empty();
        if !has_blur && !has_custom_bg {
            return base;
        }
        let target_alpha = match surface {
            GlassSurfaceKind::Sidebar => self.settings.glass_sidebar_opacity,
            GlassSurfaceKind::Content => self.settings.glass_content_opacity,
            GlassSurfaceKind::Composer => self.settings.glass_composer_opacity,
        };
        Rgba {
            a: target_alpha.clamp(0.18, 0.98),
            ..base
        }
    }

    /// Handles files/screenshots dropped onto Nakroth from Windows Explorer / Finder / Linux file manager (Item #15).
    pub fn handle_external_file_drops(&mut self, paths: &[PathBuf]) {
        for p in paths {
            if !p.is_file() {
                continue;
            }
            if is_image_path(p) || self.mode == WorkspaceMode::Chat {
                let label = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("dropped-file")
                    .to_string();
                let att = agent_panel::chat::ContextAttachment {
                    label: label.clone(),
                    kind: if is_image_path(p) {
                        agent_panel::chat::ContextAttachmentKind::Image(p.clone())
                    } else {
                        agent_panel::chat::ContextAttachmentKind::File(p.clone(), None)
                    },
                };
                self.current_thread_mut().attachments.push(att);
                self.docks.right_visible = true;
                self.settings_status_toast = format!("Attached dropped file to AI: {label}");
            } else {
                self.open_path_in_editor(p.clone(), None);
            }
        }
    }

    /// Moves an open editor tab left or right (`delta = -1` or `+1`) for fast tab reordering (Item #15).
    pub fn reorder_open_tab(&mut self, from_idx: usize, to_idx: usize) {
        if from_idx >= self.open_tabs.len() || to_idx >= self.open_tabs.len() || from_idx == to_idx
        {
            return;
        }
        let tab = self.open_tabs.remove(from_idx);
        self.open_tabs.insert(to_idx, tab);
        if self.active_tab_idx == Some(from_idx) {
            self.active_tab_idx = Some(to_idx);
        } else if let Some(active) = self.active_tab_idx {
            if from_idx < active && to_idx >= active {
                self.active_tab_idx = Some(active - 1);
            } else if from_idx > active && to_idx <= active {
                self.active_tab_idx = Some(active + 1);
            }
        }
    }

    /// Opens or toggles the embedded interactive Web Preview split pane (Item #17).
    pub fn toggle_embedded_web_preview(&mut self, url: Option<String>, cx: &mut Context<Self>) {
        if let Some(u) = url {
            self.web_preview_split.url = u;
            self.web_preview_split.open = true;
            self.reload_embedded_web_preview(cx);
        } else {
            self.web_preview_split.open = !self.web_preview_split.open;
            if self.web_preview_split.open {
                self.reload_embedded_web_preview(cx);
            }
        }
    }

    /// Fetches the live HTML snapshot from `web_preview_split.url` asynchronously for DOM preview & selector picking.
    pub fn reload_embedded_web_preview(&mut self, cx: &mut Context<Self>) {
        let url = self.web_preview_split.url.clone();
        let expected_url = url.clone();
        self.web_preview_split.html_preview_lines.clear();
        self.web_preview_split.status_line = format!("Loading {url}...");
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let fetched = bg
                .spawn(async move {
                    let bin = if cfg!(windows) { "curl.exe" } else { "curl" };
                    let out = crate::hidden_command(bin)
                        .args(["-fsSL", "--max-time", "4", &url])
                        .output();
                    match out {
                        Ok(o) if o.status.success() => {
                            let body = String::from_utf8_lossy(&o.stdout);
                            let lines: Vec<String> = body
                                .lines()
                                .take(500)
                                .map(|l| l.chars().take(500).collect())
                                .collect();
                            Ok((body.len(), lines))
                        }
                        Ok(o) => Err(format!(
                            "HTTP error: {}",
                            String::from_utf8_lossy(&o.stderr).trim()
                        )),
                        Err(e) => Err(format!("Fetch failed: {e}")),
                    }
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                if ws.web_preview_split.url != expected_url { return; }
                match fetched {
                    Ok((bytes, lines)) => {
                        ws.web_preview_split.status_line =
                            format!("200 OK · {bytes} bytes · HTML source available");
                        ws.web_preview_split.html_preview_lines = lines;
                    }
                    Err(err) => {
                        ws.web_preview_split.status_line = err;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Starts or stops live WinRT / Whisper microphone dictation into AI Composer (Item #18).
    pub fn toggle_live_voice_dictation(&mut self, cx: &mut Context<Self>) {
        if self.voice_waveform.listening {
            self.voice_waveform.listening = false;
            self.voice_waveform.interim_transcript.clear();
            self.settings_status_toast = "Voice dictation stopped".into();
            return;
        }
        self.voice_waveform.listening = true;
        self.voice_waveform.interim_transcript = "Listening on microphone...".into();
        let locale = self.voice_waveform.locale;
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = bg
                .spawn(async move { crate::voice_and_awake::capture_single_voice_utterance(locale) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.voice_waveform.listening = false;
                match result {
                    Ok(transcript) if !transcript.trim().is_empty() => {
                        ws.voice_waveform.commit_hypothesis(&transcript);
                        let draft = &mut ws.current_thread_mut().draft_input;
                        if !draft.is_empty() && !draft.ends_with(' ') {
                            draft.push(' ');
                        }
                        draft.push_str(transcript.trim());
                        ws.docks.right_visible = true;
                        ws.settings_status_toast = format!("Voice transcribed: {}", transcript.trim());
                    }
                    Ok(_) => {
                        ws.voice_waveform.interim_transcript.clear();
                        ws.settings_status_toast = "No speech detected (mic timeout)".into();
                    }
                    Err(err) => {
                        ws.voice_waveform.interim_transcript.clear();
                        ws.settings_status_toast = format!("Voice STT: {err}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Dispatch the oldest queued prompt for the visible originating thread when idle.
    pub fn maybe_dispatch_queued_prompt(&mut self, cx: &mut Context<Self>) -> bool {
        if self.current_run().mascot_agent_running || self.current_run().prompt_queue.is_empty() || !self.current_run().pending_permissions.is_empty() {
            return false;
        }
        let in_chat = self.is_chat_pool_active();
        let thread_id = self.current_thread().id.clone();
        let Some(idx) = self.current_run().prompt_queue.iter().position(|p| p.automatic && p.in_chat == in_chat && p.thread_id == thread_id && p.project_path == self.project_path) else {
            return false;
        };
        self.dispatch_queued_prompt(idx, cx)
    }

    fn dispatch_queued_prompt(&mut self, idx: usize, cx: &mut Context<Self>) -> bool {
        let Some(next) = self.current_run().prompt_queue.get(idx).cloned() else {
            return false;
        };
        if next.in_chat != self.is_chat_pool_active() || next.thread_id != self.current_thread().id || next.project_path != self.project_path {
            self.settings_status_toast = "Select the queued prompt's original thread to run it".into();
            return false;
        }
        let cursor = self.v114.composer_cursor;
        let previous_draft = std::mem::replace(&mut self.current_thread_mut().draft_input, next.text);
        let previous_attachments = std::mem::replace(&mut self.current_thread_mut().attachments, next.attachments);
        let old_blocks = self.current_thread().blocks.len();
        let is_compact = self.current_thread().draft_input.trim() == "/compact";
        self.send_ai_prompt(cx);
        let sent = is_compact || self.current_thread().blocks.len() > old_blocks;
        self.v114.composer_cursor = cursor.min(previous_draft.len());
        self.current_thread_mut().draft_input = previous_draft;
        self.current_thread_mut().attachments = previous_attachments;
        if sent {
            self.current_run_mut().prompt_queue.remove(idx);
        } else {
            self.settings_status_toast = "Queued prompt not sent; it remains in the queue".into();
        }
        sent
    }

    /// Mid-turn steering: interrupts the current AI turn and runs a prompt from this thread.
    pub fn steer_queued_prompt_now(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(chosen) = self.current_run().prompt_queue.get(idx) else {
            return;
        };
        if chosen.in_chat != self.is_chat_pool_active() || chosen.thread_id != self.current_thread().id || chosen.project_path != self.project_path {
            self.settings_status_toast = "Select the queued prompt's original thread to run it".into();
            return;
        }
        if self.current_run().mascot_agent_running { self.stop_active_ai_turn(); }
        self.dispatch_queued_prompt(idx, cx);
    }

    /// Starts or stops a Multi-User Live OT Collab Room server (Item #20).
    pub fn toggle_live_collab_room(&mut self) {
        if let Some(srv) = self.collab_room_server.take() {
            srv.stop();
            self.settings_status_toast = "Stopped Multi-User OT Collab Room".into();
            return;
        }
        let initial_doc = self
            .active_tab_idx
            .and_then(|i| self.open_tabs.get(i))
            .and_then(|t| match &t.kind {
                OpenDocumentKind::Code(ed) => Some(ed.buffer.rope.to_string()),
                _ => None,
            })
            .unwrap_or_default();
        let room_id = format!("nakroth-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        match collab_relay::room::CollabRoomServer::start(room_id, initial_doc, 0) {
            Ok(srv) => {
                let url = srv.join_url();
                self.settings_status_toast = format!("Live OT Collab Room active: {url}");
                self.collab_room_server = Some(srv);
            }
            Err(e) => {
                self.settings_status_toast = format!("Collab Room bind error: {e}");
            }
        }
    }
}

/// Renders the embedded Live Web Preview + DOM Design Picker split pane (Item #17).
pub fn render_embedded_web_preview_pane(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let st = &ws.web_preview_split;
    let open_url = st.url.clone();

    let mut body = v_flex()
        .id("web-preview-source-scroll")
        .flex_1()
        .min_h_0()
        .p(px(10.0))
        .gap(px(4.0))
        .overflow_y_scroll();

    if st.html_preview_lines.is_empty() {
        body = body.child(
            div()
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .child(i18n::tr("Open an HTML file for Web Preview. Use ↗ to open the page in your browser.")),
        );
    } else {
        for (i, line) in st.html_preview_lines.iter().enumerate() {
            let trimmed = line.trim().to_string();
            let pick_line = trimmed.clone();
            let picker_on = st.dom_picker_active;
            body = body.child(
                h_flex()
                    .w_full()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if picker_on {
                                let chip = format!("@dom:L{} `{}`", i + 1, pick_line.chars().take(64).collect::<String>());
                                this.web_preview_split.picked_selector = Some(chip.clone());
                                let draft = &mut this.current_thread_mut().draft_input;
                                if !draft.is_empty() && !draft.ends_with(' ') {
                                    draft.push(' ');
                                }
                                draft.push_str(&chip);
                                this.docks.right_visible = true;
                                cx.notify();
                            }
                        }),
                    )
                    .child(
                        div()
                            .w(px(28.0))
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(format!("{}", i + 1)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .font_family(crate::resolved_mono_font(&ws.settings.editor_font_family))
                            .text_size(px(11.0))
                            .text_color(if picker_on { palette.primary } else { t.text_secondary })
                            .child(trimmed),
                    ),
            );
        }
    }

    v_flex()
        .w(px(420.0))
        .h_full()
        .border_l_1()
        .border_color(t.border_hairline)
        .bg(ws.surface_bg_for(GlassSurfaceKind::Content, t.bg_panel))
        .child(
            h_flex()
                .h(px(34.0))
                .w_full()
                .px(px(10.0))
                .gap(px(6.0))
                .items_center()
                .border_b_1()
                .border_color(t.border_hairline)
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(palette.primary)
                        .child(i18n::tr("HTML Source")),
                )
                .child(
                    div()
                        .flex_1()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(t.bg_editor)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .font_family(crate::resolved_mono_font(&ws.settings.editor_font_family))
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .child(st.url.clone()),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(if st.dom_picker_active { palette.primary } else { t.bg_elevated })
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(if st.dom_picker_active { t.text_on_accent } else { t.text_primary })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.web_preview_split.dom_picker_active =
                                    !this.web_preview_split.dom_picker_active;
                                cx.notify();
                            }),
                        )
                        .child("DOM Pick"),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.reload_embedded_web_preview(cx);
                                cx.notify();
                            }),
                        )
                        .child("Reload"),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, _cx| {
                                this.open_external_url(&open_url);
                            }),
                        )
                        .child("↗"),
                )
                .child(
                    h_flex()
                        .size(px(20.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.web_preview_split.open = false;
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/x.svg").size(px(11.0)).text_color(t.text_muted)),
                ),
        )
        .child(
            div()
                .px(px(10.0))
                .py(px(4.0))
                .border_b_1()
                .border_color(t.border_hairline)
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(st.status_line.clone()),
        )
        .child(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nk13_font_fallback_uses_registered_names() {
        let families = ["Cascadia Mono".to_string(), "Segoe UI".to_string(), "Inter".to_string()];
        for missing in ["", "  ", "Missing Font"] {
            assert_eq!(windows_ui_font(missing, &families), "Segoe UI");
            assert_eq!(windows_mono_font(missing, &families), "Cascadia Mono");
        }
        assert_eq!(windows_ui_font("  inter ", &families), "Inter");
        assert_eq!(windows_ui_font("System UI", &families), "Segoe UI");
        assert_eq!(windows_mono_font("  cascadia mono ", &families), "Cascadia Mono");
        assert_eq!(windows_mono_font("JetBrains Mono", &["JetBrainsMono NFM".into()]), "JetBrainsMono NFM");
        assert_eq!(windows_mono_font("Missing", &["JetBrains Mono".into()]), "JetBrains Mono");
    }

    #[test]
    fn large_file_guard_and_image_drop_detection_work() {
        assert_eq!(LARGE_FILE_GUARD_BYTES, 5 * 1024 * 1024);
        assert!(is_image_path(Path::new("screenshot.PNG")));
        let resolved_jb = resolved_mono_font("JetBrains Mono");
        assert!(!resolved_jb.is_empty());
        let resolved_fake = resolved_mono_font("NonExistentFakeFontXYZ123");
        #[cfg(target_os = "windows")]
        {
            let fams = installed_windows_font_families();
            assert!(
                fams.iter().any(|f| f.eq_ignore_ascii_case(&resolved_jb)),
                "resolved_mono_font('JetBrains Mono') returned `{resolved_jb}` which is NOT an exact DirectWrite family!"
            );
            assert!(
                fams.iter().any(|f| f.eq_ignore_ascii_case(&resolved_fake)),
                "fallback font `{resolved_fake}` must be a real registered Windows monospace family!"
            );
            assert!(!installed_mono_font_choices().is_empty());
        }
        assert!(mono_font_char_ratio(&resolved_jb) >= 0.50);
        assert!(is_image_path(Path::new("banner.webp")));
        assert!(!is_image_path(Path::new("main.rs")));

        // CapsLock x Shift truth table + non-alpha preservation
        assert_eq!(apply_caps_lock_to_str("a", false, false), "a");
        assert_eq!(apply_caps_lock_to_str("A", true, false), "A");
        assert_eq!(apply_caps_lock_to_str("a", false, true), "A");
        assert_eq!(apply_caps_lock_to_str("A", true, true), "a");
        assert_eq!(apply_caps_lock_to_str("!", true, true), "!");
        assert_eq!(apply_caps_lock_to_str("5", false, true), "5");
    }
}
