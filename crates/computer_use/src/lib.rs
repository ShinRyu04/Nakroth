//! Nakroth Native Pure-Rust Computer Use Controller (14 Win32 FFI Tools, zero Python/Node deps).
//!
//! Strictly protected by explicit User Consent + Instant `Esc` Emergency Stop +
//! Granular 7-Permission Matrix + Safety Mode + Blocked Apps Guard + Live Audit Log.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// Global runtime consent mirror so background BYOK/MCP agent threads check the live user toggle safely.
static GLOBAL_COMPUTER_USE_CONSENT: AtomicBool = AtomicBool::new(false);
static TOTAL_CU_ACTIONS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimePolicy {
    pub safety_mode: String, // "full_auto" | "confirm_destructive" | "read_only"
    pub perm_screen_capture: bool,
    pub perm_mouse: bool,
    pub perm_keyboard: bool,
    pub perm_windows: bool,
    pub perm_launcher: bool,
    pub perm_clipboard: bool,
    pub perm_processes: bool,
    pub mouse_speed_ms: u32,
    pub capture_max_width: u32,
    pub capture_max_height: u32,
    pub action_cooldown_ms: u32,
    pub human_override_guard: bool,
    pub blocked_apps: Vec<String>,
}

impl Default for RuntimePolicy {
    fn default() -> Self {
        Self {
            safety_mode: "full_auto".to_string(),
            perm_screen_capture: true,
            perm_mouse: true,
            perm_keyboard: true,
            perm_windows: true,
            perm_launcher: true,
            perm_clipboard: true,
            perm_processes: true,
            mouse_speed_ms: 140,
            capture_max_width: 1280,
            capture_max_height: 800,
            action_cooldown_ms: 0,
            human_override_guard: true,
            blocked_apps: vec![
                "1Password".into(),
                "Bitwarden".into(),
                "KeePass".into(),
                "Task Manager".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub seq: usize,
    pub tool: String,
    pub detail: String,
    pub ok: bool,
}

static RUNTIME_POLICY: OnceLock<Mutex<RuntimePolicy>> = OnceLock::new();
static AUDIT_LOG: OnceLock<Mutex<Vec<AuditLogEntry>>> = OnceLock::new();
/// Stores `(capture_w, capture_h, screen_w, screen_h)` of the most recent desktop capture
/// so click/drag coordinates read from downscaled screenshots auto-rescale to native screen pixels.
static LAST_CAPTURE_SCALE: OnceLock<Mutex<(u32, u32, u32, u32)>> = OnceLock::new();
static GLOBAL_ESC_WATCHER_STARTED: AtomicBool = AtomicBool::new(false);

fn capture_scale_lock() -> &'static Mutex<(u32, u32, u32, u32)> {
    LAST_CAPTURE_SCALE.get_or_init(|| Mutex::new((0, 0, 0, 0)))
}

pub fn set_last_capture_scale(cap_w: u32, cap_h: u32, screen_w: u32, screen_h: u32) {
    if let Ok(mut g) = capture_scale_lock().lock() {
        *g = (cap_w, cap_h, screen_w, screen_h);
    }
}

pub fn get_last_capture_scale() -> (u32, u32, u32, u32) {
    capture_scale_lock().lock().map(|g| *g).unwrap_or((0, 0, 0, 0))
}

/// Maps coordinates observed on the latest downscaled desktop screenshot back to native screen pixels.
/// If no downscaling occurred or coordinates already exceed capture bounds, preserves them as-is.
pub fn map_capture_to_screen(x: i32, y: i32) -> (i32, i32) {
    let (cw, ch, sw, sh) = get_last_capture_scale();
    if cw == 0 || ch == 0 || sw == 0 || sh == 0 || (cw == sw && ch == sh) {
        return (x, y);
    }
    if x >= 0 && y >= 0 && (x as u32) <= cw && (y as u32) <= ch {
        let sx = ((x as f64) * (sw as f64) / (cw as f64)).round() as i32;
        let sy = ((y as f64) * (sh as f64) / (ch as f64)).round() as i32;
        (sx.clamp(0, sw as i32 - 1), sy.clamp(0, sh as i32 - 1))
    } else {
        (x, y)
    }
}

/// Starts a lightweight OS-level emergency kill switch watcher on Windows that checks
/// `Shift+Esc` (or rapid double-Esc) globally even when another application has focus.
fn ensure_global_kill_watcher() {
    #[cfg(windows)]
    {
        if GLOBAL_ESC_WATCHER_STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::spawn(|| {
            let mut esc_was_down = false;
            let mut last_esc_tap: Option<std::time::Instant> = None;
            loop {
                if !is_global_computer_use_allowed() {
                    esc_was_down = false;
                    last_esc_tap = None;
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    continue;
                }
                let esc_down = win32_impl::is_vk_down(0x1B);
                let shift_down = win32_impl::is_vk_down(0x10);
                if esc_down && !esc_was_down {
                    let now = std::time::Instant::now();
                    let double_tap = last_esc_tap
                        .map(|t| now.duration_since(t) <= std::time::Duration::from_millis(400))
                        .unwrap_or(false);
                    if shift_down || double_tap {
                        GLOBAL_COMPUTER_USE_CONSENT.store(false, Ordering::SeqCst);
                        record_audit(
                            "kill_switch",
                            "GLOBAL KILL SWITCH triggered (Shift+Esc / double-Esc) — Computer Use halted",
                            false,
                        );
                        last_esc_tap = None;
                    } else {
                        last_esc_tap = Some(now);
                    }
                }
                esc_was_down = esc_down;
                std::thread::sleep(std::time::Duration::from_millis(35));
            }
        });
    }
}

fn policy_lock() -> &'static Mutex<RuntimePolicy> {
    RUNTIME_POLICY.get_or_init(|| Mutex::new(RuntimePolicy::default()))
}

fn audit_lock() -> &'static Mutex<Vec<AuditLogEntry>> {
    AUDIT_LOG.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn get_runtime_policy() -> RuntimePolicy {
    policy_lock().lock().map(|g| g.clone()).unwrap_or_default()
}

pub fn set_runtime_policy(p: RuntimePolicy) {
    if let Ok(mut g) = policy_lock().lock() {
        *g = p;
    }
}

pub fn record_audit(tool: &str, detail: &str, ok: bool) {
    let seq = TOTAL_CU_ACTIONS.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut log) = audit_lock().lock() {
        log.push(AuditLogEntry {
            seq,
            tool: tool.to_string(),
            detail: detail.chars().take(120).collect(),
            ok,
        });
        if log.len() > 40 {
            let ex = log.len() - 40;
            log.drain(..ex);
        }
    }
}

pub fn get_audit_log() -> Vec<AuditLogEntry> {
    audit_lock().lock().map(|g| g.clone()).unwrap_or_default()
}

pub fn clear_audit_log() {
    if let Ok(mut g) = audit_lock().lock() {
        g.clear();
    }
}

pub fn total_actions_count() -> usize {
    TOTAL_CU_ACTIONS.load(Ordering::SeqCst)
}

pub fn is_global_computer_use_allowed() -> bool {
    GLOBAL_COMPUTER_USE_CONSENT.load(Ordering::SeqCst)
}

pub fn set_global_computer_use_allowed(allowed: bool) {
    GLOBAL_COMPUTER_USE_CONSENT.store(allowed, Ordering::SeqCst);
    if allowed {
        ensure_global_kill_watcher();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureLimits {
    pub max_width: u32,
    pub max_height: u32,
}

impl Default for CaptureLimits {
    fn default() -> Self {
        Self {
            max_width: 1280,
            max_height: 800,
        }
    }
}

impl CaptureLimits {
    pub fn clamp_dimensions(&self, w: u32, h: u32) -> (u32, u32) {
        if w <= self.max_width && h <= self.max_height {
            return (w, h);
        }
        let sx = self.max_width as f64 / w.max(1) as f64;
        let sy = self.max_height as f64 / h.max(1) as f64;
        let scale = sx.min(sy);
        (
            ((w as f64 * scale).round() as u32).max(1),
            ((h as f64 * scale).round() as u32).max(1),
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiAutomationNode {
    pub role: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopWindowInfo {
    pub hwnd: isize,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenAndCursorInfo {
    pub screen_width: u32,
    pub screen_height: u32,
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub foreground_title: String,
}

/// Generates smooth cubic ease-in-out cursor glide waypoints between `(x0, y0)` and `(x1, y1)`.
pub fn generate_cursor_glide_path(
    from: (f32, f32),
    to: (f32, f32),
    steps: usize,
) -> Vec<(i32, i32)> {
    let n = steps.max(2);
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let ease = if t < 0.5 {
            4.0 * t * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
        };
        let x = from.0 + (to.0 - from.0) * ease;
        let y = from.1 + (to.1 - from.1) * ease;
        pts.push((x.round() as i32, y.round() as i32));
    }
    pts
}

#[derive(Debug, Clone, Default)]
pub struct ComputerUseController {
    pub user_consented: bool,
    pub paused_by_human_input: bool,
    pub limits: CaptureLimits,
}

impl ComputerUseController {
    pub fn grant_consent(&mut self) {
        self.user_consented = true;
        self.paused_by_human_input = false;
        set_global_computer_use_allowed(true);
    }

    pub fn revoke_consent(&mut self) {
        self.user_consented = false;
        self.paused_by_human_input = true;
        set_global_computer_use_allowed(false);
    }

    pub fn on_human_override_or_esc(&mut self) {
        self.paused_by_human_input = true;
        set_global_computer_use_allowed(false);
    }

    pub fn ensure_allowed(&self) -> Result<()> {
        if !self.user_consented {
            bail!("Computer Use blocked: explicit user consent required");
        }
        if self.paused_by_human_input {
            bail!("Computer Use paused: human mouse/Esc override detected");
        }
        Ok(())
    }

    pub fn plan_click(&self, from: (f32, f32), target: (f32, f32)) -> Result<Vec<(i32, i32)>> {
        self.ensure_allowed()?;
        Ok(generate_cursor_glide_path(from, target, 16))
    }
}

#[derive(Debug, Clone, Copy)]
pub enum CuActionClass {
    ScreenCapture,
    Mouse,
    Keyboard,
    WindowRead,
    WindowMutate,
    Launcher,
    ClipboardRead,
    ClipboardWrite,
    Processes,
}

fn check_blocked_app_title(p: &RuntimePolicy, tool_name: &str, text: &str) -> Result<()> {
    let low = text.to_ascii_lowercase();
    if low.is_empty() {
        return Ok(());
    }
    for blk in &p.blocked_apps {
        let bl = blk.trim().to_ascii_lowercase();
        if !bl.is_empty() && low.contains(&bl) {
            record_audit(tool_name, &format!("BLOCKED app guard: `{blk}`"), false);
            bail!("Blocked: Computer Use Protected App Guard matched `{blk}` on `{text}`");
        }
    }
    Ok(())
}

fn is_destructive_action(tool_name: &str, target_hint: Option<&str>) -> bool {
    match tool_name {
        "computer_launch" | "computer_clipboard_write" => true,
        "computer_manage_window" => target_hint
            .map(|h| h.to_ascii_lowercase().contains("close"))
            .unwrap_or(false),
        "computer_key" => {
            let low = target_hint.unwrap_or("").to_ascii_lowercase();
            low.contains("alt+f4")
                || low.contains("ctrl+w")
                || low.contains("ctrl+q")
                || low.contains("del")
                || low.contains("delete")
        }
        _ => false,
    }
}

fn check_policy(class: CuActionClass, tool_name: &str, target_hint: Option<&str>) -> Result<RuntimePolicy> {
    if !is_global_computer_use_allowed() {
        record_audit(tool_name, "BLOCKED: Master CU toggle is OFF", false);
        bail!("Blocked: Computer Use is OFF. Enable 'Computer Use' in Settings > Computer Use or click the Status Bar CU badge (Shift+Esc / double-Esc stops immediately).");
    }
    let p = get_runtime_policy();
    let is_write = matches!(
        class,
        CuActionClass::Mouse
            | CuActionClass::Keyboard
            | CuActionClass::WindowMutate
            | CuActionClass::Launcher
            | CuActionClass::ClipboardWrite
    );
    if is_write && p.safety_mode.eq_ignore_ascii_case("read_only") {
        record_audit(tool_name, "BLOCKED: Safety Mode is Read-Only", false);
        bail!("Blocked: Computer Use Safety Mode is Read-Only (inspection only). Switch to Guarded or Full Auto in Settings > Computer Use.");
    }
    if p.safety_mode.eq_ignore_ascii_case("confirm_destructive")
        && is_destructive_action(tool_name, target_hint)
    {
        record_audit(tool_name, "BLOCKED: Guarded mode blocked destructive action", false);
        bail!("Blocked: Guarded Safety Mode blocked destructive action `{tool_name}` ({}). Switch to Full Auto in Settings > Computer Use to allow.", target_hint.unwrap_or(""));
    }
    let allowed = match class {
        CuActionClass::ScreenCapture => p.perm_screen_capture,
        CuActionClass::Mouse => p.perm_mouse,
        CuActionClass::Keyboard => p.perm_keyboard,
        CuActionClass::WindowRead | CuActionClass::WindowMutate => p.perm_windows,
        CuActionClass::Launcher => p.perm_launcher,
        CuActionClass::ClipboardRead | CuActionClass::ClipboardWrite => p.perm_clipboard,
        CuActionClass::Processes => p.perm_processes,
    };
    if !allowed {
        record_audit(tool_name, "BLOCKED: Permission disabled in Settings", false);
        bail!("Blocked: Permission for `{tool_name}` is disabled in Settings > Computer Use.");
    }
    if let Some(hint) = target_hint {
        check_blocked_app_title(&p, tool_name, hint)?;
    }
    // Always protect foreground window against blocked_apps for all direct desktop actions
    if matches!(
        class,
        CuActionClass::ScreenCapture
            | CuActionClass::Mouse
            | CuActionClass::Keyboard
            | CuActionClass::ClipboardRead
            | CuActionClass::ClipboardWrite
    ) {
        let fg = get_cursor_and_screen_info_raw().foreground_title;
        check_blocked_app_title(&p, tool_name, &fg)?;
    }
    if p.action_cooldown_ms > 0 && is_write {
        std::thread::sleep(std::time::Duration::from_millis(p.action_cooldown_ms as u64));
    }
    Ok(p)
}

pub fn ensure_global_consent() -> Result<()> {
    if !is_global_computer_use_allowed() {
        bail!("Computer Use is OFF. Enable 'Computer Use' in Settings > Computer Use or click the Status Bar badge.");
    }
    Ok(())
}

// 1. Launch app / URL / file
pub fn launch_desktop_target(target: &str) -> Result<String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        bail!("launch target cannot be empty");
    }
    let _p = check_policy(CuActionClass::Launcher, "computer_launch", Some(trimmed))?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", trimmed])
            .creation_flags(0x0800_0000)
            .spawn()?;
        record_audit("computer_launch", trimmed, true);
        Ok(format!("Launched `{trimmed}` on Windows desktop."))
    }
    #[cfg(not(windows))]
    {
        let prog = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        std::process::Command::new(prog).arg(trimmed).spawn()?;
        record_audit("computer_launch", trimmed, true);
        Ok(format!("Launched `{trimmed}`."))
    }
}

// 2. List visible windows
pub fn list_desktop_windows() -> Result<Vec<DesktopWindowInfo>> {
    let _p = check_policy(CuActionClass::WindowRead, "computer_windows", None)?;
    let res = list_desktop_windows_raw()?;
    record_audit("computer_windows", &format!("{} window(s)", res.len()), true);
    Ok(res)
}

/// Direct helper for the Settings › Computer Use interactive Live Test Bench.
pub fn list_desktop_windows_raw() -> Result<Vec<DesktopWindowInfo>> {
    #[cfg(windows)]
    {
        win32_impl::enum_windows()
    }
    #[cfg(not(windows))]
    {
        unix_impl::enum_windows()
    }
}

// 3. Focus window by title
pub fn focus_window_by_title(title_substr: &str) -> Result<String> {
    let p = check_policy(CuActionClass::WindowMutate, "computer_focus", Some(title_substr))?;
    let q = title_substr.trim().to_ascii_lowercase();
    let wins = list_desktop_windows_raw()?;
    if let Some(w) = wins.into_iter().find(|w| w.title.to_ascii_lowercase().contains(&q)) {
        // Re-check actual matched window title so partial substrings ("1pass") cannot bypass blocked_apps!
        check_blocked_app_title(&p, "computer_focus", &w.title)?;
        #[cfg(windows)]
        win32_impl::focus_hwnd(w.hwnd);
        #[cfg(not(windows))]
        unix_impl::focus_window(w.hwnd, &w.title)?;
        record_audit("computer_focus", &w.title, true);
        Ok(format!("Focused window `{}`", w.title))
    } else {
        record_audit("computer_focus", &format!("Not found: {title_substr}"), false);
        bail!("Error: No visible desktop window matching `{title_substr}`")
    }
}

// 4. Manage window (minimize / maximize / restore / close / move_resize)
pub fn manage_window(
    title_substr: &str,
    action: &str,
    rect_opt: Option<(i32, i32, i32, i32)>,
) -> Result<String> {
    let hint = format!("{title_substr}|{action}");
    let p = check_policy(CuActionClass::WindowMutate, "computer_manage_window", Some(&hint))?;
    let q = title_substr.trim().to_ascii_lowercase();
    let wins = list_desktop_windows_raw()?;
    let Some(w) = wins.into_iter().find(|w| w.title.to_ascii_lowercase().contains(&q)) else {
        bail!("Error: No visible desktop window matching `{title_substr}`");
    };
    check_blocked_app_title(&p, "computer_manage_window", &w.title)?;
    #[cfg(windows)]
    win32_impl::manage_hwnd(w.hwnd, action, rect_opt)?;
    #[cfg(not(windows))]
    unix_impl::manage_window(w.hwnd, &w.title, action, rect_opt)?;
    let msg = format!("{action} on `{}`", w.title);
    record_audit("computer_manage_window", &msg, true);
    Ok(msg)
}

// 5. Capture full desktop screenshot
pub fn capture_desktop_screenshot(out_path: &Path) -> Result<(u32, u32, String)> {
    let p = check_policy(CuActionClass::ScreenCapture, "computer_screenshot", None)?;
    let limits = CaptureLimits {
        max_width: p.capture_max_width.max(320),
        max_height: p.capture_max_height.max(200),
    };
    let res = capture_desktop_screenshot_with_limits(out_path, limits)?;
    record_audit("computer_screenshot", &format!("{}x{}", res.0, res.1), true);
    Ok(res)
}

/// Direct helper for the Settings › Computer Use interactive Live Test Bench.
pub fn capture_desktop_screenshot_with_limits(
    out_path: &Path,
    limits: CaptureLimits,
) -> Result<(u32, u32, String)> {
    #[cfg(windows)]
    {
        win32_impl::capture_desktop(out_path, limits)
    }
    #[cfg(not(windows))]
    {
        unix_impl::capture_desktop(out_path, limits)
    }
}

// 6. Capture specific window screenshot
pub fn capture_window_screenshot(title_substr: &str, out_path: &Path) -> Result<(u32, u32, String)> {
    let p = check_policy(CuActionClass::ScreenCapture, "computer_window_screenshot", Some(title_substr))?;
    let q = title_substr.trim().to_ascii_lowercase();
    let wins = list_desktop_windows_raw()?;
    let Some(w) = wins.into_iter().find(|w| w.title.to_ascii_lowercase().contains(&q)) else {
        bail!("Error: No visible desktop window matching `{title_substr}`");
    };
    check_blocked_app_title(&p, "computer_window_screenshot", &w.title)?;
    let limits = CaptureLimits {
        max_width: p.capture_max_width.max(320),
        max_height: p.capture_max_height.max(200),
    };
    #[cfg(windows)]
    {
        let res = win32_impl::capture_window(w.hwnd, out_path, limits)?;
        record_audit("computer_window_screenshot", &format!("{} ({}x{})", w.title, res.0, res.1), true);
        Ok(res)
    }
    #[cfg(not(windows))]
    {
        let res = unix_impl::capture_window(w.hwnd, out_path, limits)?;
        record_audit("computer_window_screenshot", &format!("{} ({}x{})", w.title, res.0, res.1), true);
        Ok(res)
    }
}

// 7. Click desktop (auto-rescales coordinates from latest downscaled desktop capture!)
pub fn click_desktop(x: i32, y: i32, button: &str) -> Result<String> {
    let p = check_policy(CuActionClass::Mouse, "computer_click", None)?;
    let (sx, sy) = map_capture_to_screen(x, y);
    #[cfg(windows)]
    win32_impl::glide_and_click(sx, sy, button, p.mouse_speed_ms, p.human_override_guard)?;
    #[cfg(not(windows))]
    {
        let _ = (p.mouse_speed_ms, p.human_override_guard);
        unix_impl::click(sx, sy, button)?;
    }
    let msg = if (sx, sy) != (x, y) {
        format!("Clicked ({sx}, {sy}) [scaled from ({x}, {y})] with `{button}` button.")
    } else {
        format!("Clicked ({sx}, {sy}) with `{button}` button.")
    };
    record_audit("computer_click", &msg, true);
    Ok(msg)
}

// 8. Drag desktop (x1, y1) -> (x2, y2) (auto-rescales from latest capture)
pub fn drag_desktop(x1: i32, y1: i32, x2: i32, y2: i32) -> Result<String> {
    let p = check_policy(CuActionClass::Mouse, "computer_drag", None)?;
    let (sx1, sy1) = map_capture_to_screen(x1, y1);
    let (sx2, sy2) = map_capture_to_screen(x2, y2);
    #[cfg(windows)]
    win32_impl::glide_and_drag(sx1, sy1, sx2, sy2, p.mouse_speed_ms, p.human_override_guard)?;
    #[cfg(not(windows))]
    {
        let _ = (p.mouse_speed_ms, p.human_override_guard);
        unix_impl::drag(sx1, sy1, sx2, sy2)?;
    }
    let msg = format!("Dragged ({sx1},{sy1}) -> ({sx2},{sy2}).");
    record_audit("computer_drag", &msg, true);
    Ok(msg)
}

// 9. Type Unicode text
pub fn type_desktop_text(text: &str) -> Result<String> {
    let _p = check_policy(CuActionClass::Keyboard, "computer_type", None)?;
    #[cfg(windows)]
    win32_impl::send_unicode_text(text)?;
    #[cfg(not(windows))]
    unix_impl::type_text(text)?;
    let msg = format!("Typed {} char(s).", text.chars().count());
    record_audit("computer_type", &msg, true);
    Ok(msg)
}

// 10. Press key combo (passes combo to policy so Guarded mode can block destructive hotkeys!)
pub fn press_desktop_key(combo: &str) -> Result<String> {
    let _p = check_policy(CuActionClass::Keyboard, "computer_key", Some(combo))?;
    #[cfg(windows)]
    win32_impl::send_key_combo(combo)?;
    #[cfg(not(windows))]
    unix_impl::press_key(combo)?;
    let msg = format!("Pressed key combo `{combo}`.");
    record_audit("computer_key", combo, true);
    Ok(msg)
}

// 11. Scroll mouse wheel
pub fn scroll_desktop(delta_notches: i32) -> Result<String> {
    let _p = check_policy(CuActionClass::Mouse, "computer_scroll", None)?;
    #[cfg(windows)]
    win32_impl::scroll_wheel(delta_notches);
    #[cfg(not(windows))]
    unix_impl::scroll_wheel(delta_notches)?;
    let msg = format!("Scrolled {delta_notches} notch(es).");
    record_audit("computer_scroll", &msg, true);
    Ok(msg)
}

// 12. Clipboard Read (Win32 CF_UNICODETEXT / macOS pbpaste / Linux xclip|wl-paste)
pub fn clipboard_read() -> Result<String> {
    let _p = check_policy(CuActionClass::ClipboardRead, "computer_clipboard_read", None)?;
    let txt = clipboard_read_raw()?;
    record_audit("computer_clipboard_read", &format!("{} char(s)", txt.chars().count()), true);
    Ok(txt)
}

pub fn clipboard_read_raw() -> Result<String> {
    #[cfg(windows)]
    {
        win32_impl::read_clipboard_text()
    }
    #[cfg(not(windows))]
    {
        unix_impl::read_clipboard_text()
    }
}

// 13. Clipboard Write (Win32 CF_UNICODETEXT / macOS pbcopy / Linux xclip|wl-copy)
pub fn clipboard_write(text: &str) -> Result<String> {
    let _p = check_policy(CuActionClass::ClipboardWrite, "computer_clipboard_write", None)?;
    clipboard_write_raw(text)?;
    let msg = format!("Wrote {} char(s) to OS clipboard.", text.chars().count());
    record_audit("computer_clipboard_write", &msg, true);
    Ok(msg)
}

/// Raw OS clipboard write for IDE/VSIX host use (bypasses Computer Use consent gate).
pub fn clipboard_write_raw(text: &str) -> Result<()> {
    #[cfg(windows)]
    {
        win32_impl::write_clipboard_text(text)
    }
    #[cfg(not(windows))]
    {
        unix_impl::write_clipboard_text(text)
    }
}

// 14. Screen + Cursor + Foreground info & Running Processes
pub fn get_cursor_and_screen_info() -> Result<ScreenAndCursorInfo> {
    let _p = check_policy(CuActionClass::WindowRead, "computer_screen_info", None)?;
    let info = get_cursor_and_screen_info_raw();
    record_audit(
        "computer_screen_info",
        &format!("{}x{} cursor=({},{})", info.screen_width, info.screen_height, info.cursor_x, info.cursor_y),
        true,
    );
    Ok(info)
}

pub fn get_cursor_and_screen_info_raw() -> ScreenAndCursorInfo {
    #[cfg(windows)]
    {
        win32_impl::screen_and_cursor_info()
    }
    #[cfg(not(windows))]
    {
        unix_impl::screen_and_cursor_info()
    }
}

pub fn list_processes() -> Result<Vec<String>> {
    let _p = check_policy(CuActionClass::Processes, "computer_processes", None)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .creation_flags(0x0800_0000)
            .output()?;
        let txt = String::from_utf8_lossy(&out.stdout);
        let mut procs: Vec<String> = txt
            .lines()
            .filter_map(|l| l.split(',').next().map(|s| s.trim_matches('"').to_string()))
            .filter(|s| !s.is_empty())
            .collect();
        procs.sort();
        procs.dedup();
        record_audit("computer_processes", &format!("{} unique process(es)", procs.len()), true);
        Ok(procs)
    }
    #[cfg(not(windows))]
    {
        let procs = unix_impl::list_processes()?;
        record_audit("computer_processes", &format!("{} unique process(es)", procs.len()), true);
        Ok(procs)
    }
}

pub fn wait_ms(ms: u64) -> Result<String> {
    ensure_global_consent()?;
    let clamped = ms.min(10_000);
    std::thread::sleep(std::time::Duration::from_millis(clamped));
    record_audit("computer_wait", &format!("{clamped}ms"), true);
    Ok(format!("Waited {clamped}ms."))
}

/// Coerces either a raw string or a JSON object/number `args` payload into the canonical
/// string format expected by `dispatch_tool_call` so LLMs passing structured JSON objects work seamlessly.
pub fn normalize_tool_args_json(tool: &str, args_val: Option<&serde_json::Value>) -> String {
    let Some(v) = args_val else {
        return String::new();
    };
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    if let Some(n) = v.as_i64() {
        return n.to_string();
    }
    if let Some(f) = v.as_f64() {
        return (f.round() as i64).to_string();
    }
    let Some(obj) = v.as_object() else {
        return String::new();
    };
    let get_str = |keys: &[&str]| -> String {
        for k in keys {
            if let Some(val) = obj.get(*k) {
                if let Some(s) = val.as_str() {
                    return s.to_string();
                }
                if let Some(n) = val.as_i64() {
                    return n.to_string();
                }
                if let Some(f) = val.as_f64() {
                    return (f.round() as i64).to_string();
                }
            }
        }
        String::new()
    };
    match tool.trim() {
        "computer_click" => {
            let x = get_str(&["x"]);
            let y = get_str(&["y"]);
            let btn = get_str(&["button", "btn"]);
            if x.is_empty() || y.is_empty() {
                String::new()
            } else if btn.is_empty() {
                format!("{x},{y},left")
            } else {
                format!("{x},{y},{btn}")
            }
        }
        "computer_drag" => {
            let x1 = get_str(&["x1", "from_x"]);
            let y1 = get_str(&["y1", "from_y"]);
            let x2 = get_str(&["x2", "to_x"]);
            let y2 = get_str(&["y2", "to_y"]);
            if x1.is_empty() || y1.is_empty() || x2.is_empty() || y2.is_empty() {
                String::new()
            } else {
                format!("{x1},{y1},{x2},{y2}")
            }
        }
        "computer_manage_window" => {
            let title = get_str(&["title", "window"]);
            let action = get_str(&["action"]);
            let x = get_str(&["x"]);
            let y = get_str(&["y"]);
            let w = get_str(&["w", "width"]);
            let h = get_str(&["h", "height"]);
            if !x.is_empty() && !y.is_empty() && !w.is_empty() && !h.is_empty() {
                format!("{title}|{action}|{x}|{y}|{w}|{h}")
            } else {
                format!("{title}|{action}")
            }
        }
        "computer_type" | "computer_clipboard_write" => get_str(&["text", "content", "value", "args"]),
        "computer_key" => get_str(&["combo", "key", "keys", "args"]),
        "computer_scroll" => get_str(&["delta", "notches", "amount", "args"]),
        "computer_wait" => get_str(&["ms", "millis", "duration", "args"]),
        "computer_launch" => get_str(&["target", "app", "url", "command", "args"]),
        "computer_focus" | "computer_window_screenshot" => get_str(&["title", "window", "target", "args"]),
        _ => get_str(&["args", "text", "value"]),
    }
}

fn encode_base64_simple(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Result of dispatching a Computer Use tool, optionally carrying a captured PNG path for vision loops.
pub struct ToolDispatchResult {
    pub output: String,
    pub image_path: Option<std::path::PathBuf>,
}

/// Universal Dispatcher used by BOTH BYOK tools and the Localhost HTTP Bridge for ALL CLI Agents
/// (Claude, OMP, Pi, Codex, OpenCode, Antigravity, Gemini, Cursor, BYOK)!
pub fn dispatch_tool_call_rich(tool: &str, body: &str, capture_dir: &Path) -> Result<ToolDispatchResult> {
    let body = body.trim();
    match tool.trim() {
        "computer_screenshot" => {
            let dest = capture_dir.join("desktop-latest.png");
            let (w, h, p) = capture_desktop_screenshot(&dest)?;
            let (_, _, sw, sh) = get_last_capture_scale();
            Ok(ToolDispatchResult {
                output: format!(
                    "Captured desktop PNG screenshot ({w}x{h}; native screen {sw}x{sh} — click/drag coordinates auto-scale) saved to {p}"
                ),
                image_path: Some(dest),
            })
        }
        "computer_window_screenshot" => {
            let dest = capture_dir.join("window-latest.png");
            let (w, h, p) = capture_window_screenshot(body, &dest)?;
            Ok(ToolDispatchResult {
                output: format!("Captured window `{body}` PNG ({w}x{h}) saved to {p}"),
                image_path: Some(dest),
            })
        }
        "computer_launch" => Ok(ToolDispatchResult {
            output: launch_desktop_target(body)?,
            image_path: None,
        }),
        "computer_windows" => {
            let out = list_desktop_windows()?
                .into_iter()
                .take(30)
                .map(|w| format!("[{}] {}", w.hwnd, w.title))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(ToolDispatchResult { output: out, image_path: None })
        }
        "computer_focus" => Ok(ToolDispatchResult {
            output: focus_window_by_title(body)?,
            image_path: None,
        }),
        "computer_manage_window" => {
            let parts: Vec<&str> = body.split('|').map(str::trim).collect();
            let title = parts.first().copied().unwrap_or("");
            if title.is_empty() {
                bail!("Error: computer_manage_window requires `title|action[|x|y|w|h]`");
            }
            let act = parts.get(1).copied().unwrap_or("restore");
            let rect = if parts.len() >= 6 {
                Some((
                    parts[2].parse().unwrap_or(0),
                    parts[3].parse().unwrap_or(0),
                    parts[4].parse().unwrap_or(900),
                    parts[5].parse().unwrap_or(650),
                ))
            } else {
                None
            };
            Ok(ToolDispatchResult {
                output: manage_window(title, act, rect)?,
                image_path: None,
            })
        }
        "computer_click" => {
            let parts: Vec<&str> = body
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .collect();
            let Some(x) = parts.first().and_then(|s| s.parse::<i32>().ok()) else {
                bail!("Error: computer_click requires valid integer coordinates `x,y[,left|right|double|middle]` (got `{body}`)");
            };
            let Some(y) = parts.get(1).and_then(|s| s.parse::<i32>().ok()) else {
                bail!("Error: computer_click requires valid integer `y` coordinate (got `{body}`)");
            };
            let btn = parts.get(2).copied().unwrap_or("left");
            Ok(ToolDispatchResult {
                output: click_desktop(x, y, btn)?,
                image_path: None,
            })
        }
        "computer_drag" => {
            let parts: Vec<&str> = body
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .collect();
            let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
                parts.first().and_then(|s| s.parse::<i32>().ok()),
                parts.get(1).and_then(|s| s.parse::<i32>().ok()),
                parts.get(2).and_then(|s| s.parse::<i32>().ok()),
                parts.get(3).and_then(|s| s.parse::<i32>().ok()),
            ) else {
                bail!("Error: computer_drag requires `x1,y1,x2,y2` integers (got `{body}`)");
            };
            Ok(ToolDispatchResult {
                output: drag_desktop(x1, y1, x2, y2)?,
                image_path: None,
            })
        }
        "computer_type" => Ok(ToolDispatchResult {
            output: type_desktop_text(body)?,
            image_path: None,
        }),
        "computer_key" => Ok(ToolDispatchResult {
            output: press_desktop_key(body)?,
            image_path: None,
        }),
        "computer_scroll" => {
            let delta = body.parse::<i32>().unwrap_or(-3);
            Ok(ToolDispatchResult {
                output: scroll_desktop(delta)?,
                image_path: None,
            })
        }
        "computer_clipboard_read" => Ok(ToolDispatchResult {
            output: clipboard_read()?,
            image_path: None,
        }),
        "computer_clipboard_write" => Ok(ToolDispatchResult {
            output: clipboard_write(body)?,
            image_path: None,
        }),
        "computer_screen_info" => {
            let i = get_cursor_and_screen_info()?;
            Ok(ToolDispatchResult {
                output: format!(
                    "Screen {}x{}, Cursor ({}, {}), Foreground: `{}`",
                    i.screen_width, i.screen_height, i.cursor_x, i.cursor_y, i.foreground_title
                ),
                image_path: None,
            })
        }
        "computer_processes" => {
            let out = list_processes()?.into_iter().take(60).collect::<Vec<_>>().join(", ");
            Ok(ToolDispatchResult { output: out, image_path: None })
        }
        "computer_wait" => Ok(ToolDispatchResult {
            output: wait_ms(body.parse::<u64>().unwrap_or(500))?,
            image_path: None,
        }),
        other => bail!("Error: unknown computer_use tool `{other}`"),
    }
}

pub fn dispatch_tool_call(tool: &str, body: &str, capture_dir: &Path) -> Result<String> {
    dispatch_tool_call_rich(tool, body, capture_dir).map(|r| r.output)
}

/// Global Loopback HTTP Bridge (`127.0.0.1:<port>`) — multithreaded, handles `Expect: 100-continue`,
/// accepts BOTH string and JSON object `args`, and returns PNG base64 for screenshots.
static BRIDGE_INFO: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();

pub fn active_bridge_endpoint() -> Option<(String, String)> {
    BRIDGE_INFO
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
}

pub fn ensure_agent_bridge_started(capture_dir: std::path::PathBuf) -> Option<(String, String)> {
    let lock = BRIDGE_INFO.get_or_init(|| Mutex::new(None));
    if let Ok(g) = lock.lock() {
        if let Some(existing) = g.clone() {
            return Some(existing);
        }
    }
    let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0") else {
        return None;
    };
    let port = listener.local_addr().ok()?.port();
    let url = format!("http://127.0.0.1:{port}");
    let token = format!(
        "nkcu-{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(42)
    );
    let token_bg = token.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tok = token_bg.clone();
            let cap_dir = capture_dir.clone();
            std::thread::spawn(move || {
                handle_bridge_client(stream, &tok, &cap_dir);
            });
        }
    });
    if let Ok(mut g) = lock.lock() {
        *g = Some((url.clone(), token.clone()));
    }
    Some((url, token))
}

fn handle_bridge_client(mut s: std::net::TcpStream, token_bg: &str, capture_dir: &Path) {
    use std::io::{Read, Write};
    let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(3000)));
    let mut raw = Vec::with_capacity(4096);
    let mut tmp = [0u8; 8192];
    let mut header_end: Option<usize> = None;
    let mut expected_body_len: usize = 0;
    let mut sent_continue = false;

    loop {
        match s.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&tmp[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let hdr_str = String::from_utf8_lossy(&raw[..pos]);
                        for line in hdr_str.lines() {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    expected_body_len = v.trim().parse::<usize>().unwrap_or(0).min(524_288);
                                } else if !sent_continue
                                    && k.trim().eq_ignore_ascii_case("expect")
                                    && v.to_ascii_lowercase().contains("100-continue")
                                {
                                    let _ = s.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
                                    let _ = s.flush();
                                    sent_continue = true;
                                }
                            }
                        }
                    }
                }
                if let Some(hend) = header_end {
                    if raw.len().saturating_sub(hend) >= expected_body_len {
                        break;
                    }
                }
                if raw.len() >= 524_288 {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if raw.is_empty() {
        return;
    }
    let req = String::from_utf8_lossy(&raw);
    let (head_part, body_part) = match header_end {
        Some(hend) if hend <= raw.len() => (
            String::from_utf8_lossy(&raw[..hend]),
            String::from_utf8_lossy(&raw[hend..]),
        ),
        _ => (req.clone(), std::borrow::Cow::Borrowed("")),
    };
    let first = head_part.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");
    let authorized = head_part.lines().any(|l| {
        l.split_once(':')
            .map(|(k, v)| k.trim().eq_ignore_ascii_case("x-nakroth-token") && v.trim() == token_bg)
            .unwrap_or(false)
    });

    let (status, json_body) = if path == "/health" {
        let on = is_global_computer_use_allowed();
        let pol = get_runtime_policy();
        (
            "200 OK",
            serde_json::json!({
                "ok": true,
                "enabled": on,
                "safety_mode": pol.safety_mode,
                "actions_logged": total_actions_count(),
            })
            .to_string(),
        )
    } else if !authorized {
        ("401 Unauthorized", r#"{"ok":false,"error":"Missing or invalid X-Nakroth-Token"}"#.to_string())
    } else if method == "POST" && path == "/tool" {
        let body_str = body_part.trim();
        match serde_json::from_str::<serde_json::Value>(body_str) {
            Ok(val) => {
                let tool = val.get("tool").and_then(|v| v.as_str()).unwrap_or("");
                let args = normalize_tool_args_json(tool, val.get("args"));
                match dispatch_tool_call_rich(tool, &args, capture_dir) {
                    Ok(res) => {
                        let mut payload = serde_json::json!({ "ok": true, "output": res.output });
                        if let Some(img_p) = res.image_path {
                            if let Ok(bytes) = std::fs::read(&img_p) {
                                payload["image_path"] = serde_json::json!(img_p.display().to_string());
                                payload["mime_type"] = serde_json::json!("image/png");
                                payload["image_base64"] = serde_json::json!(encode_base64_simple(&bytes));
                            }
                        }
                        ("200 OK", payload.to_string())
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        let code = if msg.starts_with("Blocked:") {
                            "403 Forbidden"
                        } else {
                            "400 Bad Request"
                        };
                        (code, serde_json::json!({ "ok": false, "error": msg }).to_string())
                    }
                }
            }
            Err(e) => (
                "400 Bad Request",
                serde_json::json!({ "ok": false, "error": format!("Invalid JSON: {e}") }).to_string(),
            ),
        }
    } else {
        ("404 Not Found", r#"{"ok":false,"error":"Not found"}"#.to_string())
    };
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        json_body.len(),
        json_body
    );
    let _ = s.write_all(resp.as_bytes());
    let _ = s.flush();
}

/// Builds a concise, XML-tagged prompt context block (cleanly stripped from Past Session titles)
/// injected into ALL AI Agents (Claude, Agy, OMP, Pi, Codex, OpenCode, Gemini, Cursor, BYOK, Fleet).
pub fn build_agent_computer_use_prompt_prefix() -> Option<String> {
    if !is_global_computer_use_allowed() {
        return None;
    }
    let (url, token) = active_bridge_endpoint()?;
    let pol = get_runtime_policy();
    Some(format!(
        "<computer_use>\n\
Nakroth Computer Use ACTIVE (mode={}, endpoint={}/tool, header X-Nakroth-Token: {}).\n\
Invoke via POST {}/tool with JSON {{\"tool\":\"<name>\",\"args\":\"<args>\"}} (or native tool calls / <tool_call name=\"<name>\">args</tool_call> for BYOK).\n\
Exact tool argument formats:\n\
- computer_screenshot: \"\" (saves PNG & returns image_base64; coordinates auto-scale to native screen)\n\
- computer_window_screenshot: \"<window title substring>\"\n\
- computer_windows: \"\" | computer_screen_info: \"\" | computer_processes: \"\"\n\
- computer_focus: \"<window title substring>\"\n\
- computer_manage_window: \"<title>|minimize|maximize|restore|close|move_resize|x|y|w|h\"\n\
- computer_click: \"x,y,left\" (button: left|right|double|middle) | computer_drag: \"x1,y1,x2,y2\"\n\
- computer_type: \"<text>\" | computer_key: \"ctrl+c\" (supports f1-f12, enter, tab, esc, home, end, pgup, pgdn, arrows)\n\
- computer_scroll: \"-3\" (negative=down, positive=up) | computer_wait: \"500\"\n\
- computer_launch: \"<app or URL>\" | computer_clipboard_read: \"\" | computer_clipboard_write: \"<text>\"\n\
</computer_use>\n\n",
        pol.safety_mode, url, token, url
    ))
}

/// OpenAI-compatible function tool schemas for Computer Use so BYOK OpenAI/Ollama/OpenAI-compat
/// models can call desktop tools natively in their multi-step tool loop with PNG vision feedback.
pub fn byok_openai_computer_use_tools_json() -> Vec<serde_json::Value> {
    let tool = |name: &str, desc: &str, args_desc: &str| {
        serde_json::json!({
            "type": "function",
            "function": {
                "name": name,
                "description": desc,
                "parameters": {
                    "type": "object",
                    "properties": {
                        "args": { "type": "string", "description": args_desc }
                    }
                }
            }
        })
    };
    vec![
        tool("computer_screenshot", "Capture desktop PNG screenshot (auto-returns image to vision models)", "Leave empty"),
        tool("computer_window_screenshot", "Capture PNG screenshot of a specific window by title substring", "Window title substring"),
        tool("computer_windows", "List visible desktop windows", "Leave empty"),
        tool("computer_screen_info", "Get native screen size, cursor position, and active foreground window title", "Leave empty"),
        tool("computer_focus", "Focus a visible window by title substring", "Window title substring"),
        tool("computer_manage_window", "Minimize, maximize, restore, close, or move/resize a window", "title|action[|x|y|w|h]"),
        tool("computer_click", "Click desktop coordinates (auto-scaled from screenshot coords)", "x,y,left|right|double|middle"),
        tool("computer_drag", "Drag mouse from (x1,y1) to (x2,y2)", "x1,y1,x2,y2"),
        tool("computer_type", "Type Unicode text into active window (newlines send Enter)", "Text to type"),
        tool("computer_key", "Press a keyboard shortcut or key (e.g. ctrl+c, alt+tab, f5, enter)", "Key combo"),
        tool("computer_scroll", "Scroll mouse wheel vertically", "Integer notches (negative=down, positive=up)"),
        tool("computer_launch", "Launch an application, file, or URL on the desktop", "App path or URL"),
        tool("computer_clipboard_read", "Read current OS clipboard text", "Leave empty"),
        tool("computer_clipboard_write", "Write text to OS clipboard", "Text to copy"),
        tool("computer_processes", "List running OS processes", "Leave empty"),
        tool("computer_wait", "Pause execution in milliseconds (max 10000)", "Milliseconds integer"),
    ]
}

#[cfg(windows)]
mod win32_impl {
    use super::{generate_cursor_glide_path, CaptureLimits, DesktopWindowInfo, ScreenAndCursorInfo};
    use anyhow::{bail, Result};
    use std::ffi::c_void;
    use std::path::Path;
    use std::thread;
    use std::time::Duration;

    type HWND = isize;
    type HDC = isize;
    type HBITMAP = isize;
    type HGDIOBJ = isize;
    type HGLOBAL = *mut c_void;
    type BOOL = i32;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct BITMAPINFOHEADER {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BITMAPINFO {
        bmi_header: BITMAPINFOHEADER,
        bmi_colors: [u32; 1],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KEYBDINPUT {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MOUSEINPUT {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union INPUT_UNION {
        mi: MOUSEINPUT,
        ki: KEYBDINPUT,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct INPUT {
        r#type: u32,
        u: INPUT_UNION,
    }

    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const SRCCOPY: u32 = 0x00CC_0020;
    const HALFTONE: i32 = 4;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const SW_MINIMIZE: i32 = 6;
    const SW_MAXIMIZE: i32 = 3;
    const SW_RESTORE: i32 = 9;
    const WM_CLOSE: u32 = 0x0010;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;

    #[link(name = "user32")]
    extern "system" {
        fn GetDC(hwnd: HWND) -> HDC;
        fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetCursorPos(pt: *mut POINT) -> BOOL;
        fn SetCursorPos(x: i32, y: i32) -> BOOL;
        fn GetAsyncKeyState(v_key: i32) -> i16;
        fn mouse_event(flags: u32, dx: u32, dy: u32, data: u32, extra: usize);
        fn SendInput(c_inputs: u32, p_inputs: *const INPUT, cb_size: i32) -> u32;
        fn EnumWindows(cb: extern "system" fn(HWND, isize) -> BOOL, lparam: isize) -> BOOL;
        fn IsWindowVisible(hwnd: HWND) -> BOOL;
        fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max_count: i32) -> i32;
        fn GetForegroundWindow() -> HWND;
        fn SetForegroundWindow(hwnd: HWND) -> BOOL;
        fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
        fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> BOOL;
        fn MoveWindow(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, repaint: BOOL) -> BOOL;
        fn PostMessageW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> BOOL;
        fn OpenClipboard(hwnd_new_owner: HWND) -> BOOL;
        fn CloseClipboard() -> BOOL;
        fn EmptyClipboard() -> BOOL;
        fn GetClipboardData(u_format: u32) -> HGLOBAL;
        fn SetClipboardData(u_format: u32, h_mem: HGLOBAL) -> HGLOBAL;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> HGLOBAL;
        fn GlobalLock(h_mem: HGLOBAL) -> *mut c_void;
        fn GlobalUnlock(h_mem: HGLOBAL) -> BOOL;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: HDC) -> HDC;
        fn DeleteDC(hdc: HDC) -> BOOL;
        fn CreateCompatibleBitmap(hdc: HDC, cx: i32, cy: i32) -> HBITMAP;
        fn SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
        fn DeleteObject(obj: HGDIOBJ) -> BOOL;
        fn SetStretchBltMode(hdc: HDC, mode: i32) -> i32;
        fn StretchBlt(
            hdc_dest: HDC, x_dest: i32, y_dest: i32, w_dest: i32, h_dest: i32,
            hdc_src: HDC, x_src: i32, y_src: i32, w_src: i32, h_src: i32, rop: u32,
        ) -> BOOL;
        fn GetDIBits(
            hdc: HDC, hbm: HBITMAP, start: u32, c_lines: u32,
            lpv_bits: *mut c_void, lpbmi: *mut BITMAPINFO, usage: u32,
        ) -> i32;
    }

    extern "system" fn enum_win_cb(hwnd: HWND, lparam: isize) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if len > 0 {
                let title = String::from_utf16_lossy(&buf[..len as usize]).trim().to_string();
                if !title.is_empty() {
                    let list = &mut *(lparam as *mut Vec<DesktopWindowInfo>);
                    list.push(DesktopWindowInfo { hwnd, title });
                }
            }
        }
        1
    }

    pub fn enum_windows() -> Result<Vec<DesktopWindowInfo>> {
        let mut list: Vec<DesktopWindowInfo> = Vec::new();
        unsafe {
            EnumWindows(enum_win_cb, (&mut list as *mut Vec<DesktopWindowInfo>) as isize);
        }
        Ok(list)
    }

    pub fn screen_and_cursor_info() -> ScreenAndCursorInfo {
        unsafe {
            let sw = GetSystemMetrics(SM_CXSCREEN).max(1) as u32;
            let sh = GetSystemMetrics(SM_CYSCREEN).max(1) as u32;
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let fg = GetForegroundWindow();
            let mut buf = [0u16; 256];
            let len = if fg != 0 {
                GetWindowTextW(fg, buf.as_mut_ptr(), buf.len() as i32)
            } else {
                0
            };
            let title = if len > 0 {
                String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
            } else {
                String::new()
            };
            ScreenAndCursorInfo {
                screen_width: sw,
                screen_height: sh,
                cursor_x: pt.x,
                cursor_y: pt.y,
                foreground_title: title,
            }
        }
    }

    pub fn focus_hwnd(hwnd: HWND) {
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }

    pub fn manage_hwnd(hwnd: HWND, action: &str, rect_opt: Option<(i32, i32, i32, i32)>) -> Result<()> {
        unsafe {
            match action.trim().to_ascii_lowercase().as_str() {
                "minimize" | "min" => { ShowWindow(hwnd, SW_MINIMIZE); }
                "maximize" | "max" => { ShowWindow(hwnd, SW_MAXIMIZE); }
                "restore" => { ShowWindow(hwnd, SW_RESTORE); SetForegroundWindow(hwnd); }
                "close" => { PostMessageW(hwnd, WM_CLOSE, 0, 0); }
                "move_resize" | "resize" | "move" => {
                    if let Some((x, y, w, h)) = rect_opt {
                        ShowWindow(hwnd, SW_RESTORE);
                        MoveWindow(hwnd, x, y, w.max(100), h.max(80), 1);
                    } else {
                        bail!("move_resize requires (x, y, w, h)");
                    }
                }
                other => bail!("Unknown window action `{other}`"),
            }
        }
        Ok(())
    }

    pub fn is_vk_down(vk: i32) -> bool {
        unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    }

    fn capture_rect_image(
        sx: i32,
        sy: i32,
        sw: u32,
        sh: u32,
        out_path: &Path,
        limits: CaptureLimits,
        record_scale: bool,
    ) -> Result<(u32, u32, String)> {
        unsafe {
            let (dw, dh) = limits.clamp_dimensions(sw.max(1), sh.max(1));
            let hdc_screen = GetDC(0);
            if hdc_screen == 0 {
                bail!("Error: GetDC(0) failed");
            }
            let hdc_mem = CreateCompatibleDC(hdc_screen);
            let hbm = CreateCompatibleBitmap(hdc_screen, dw as i32, dh as i32);
            let old = SelectObject(hdc_mem, hbm);
            SetStretchBltMode(hdc_mem, HALFTONE);
            StretchBlt(
                hdc_mem, 0, 0, dw as i32, dh as i32,
                hdc_screen, sx, sy, sw as i32, sh as i32,
                SRCCOPY,
            );

            let row_stride = ((dw * 3 + 3) & !3) as usize;
            let pixel_bytes = row_stride * (dh as usize);
            let mut pixels = vec![0u8; pixel_bytes];
            let mut bmi = BITMAPINFO {
                bmi_header: BITMAPINFOHEADER {
                    bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    bi_width: dw as i32,
                    bi_height: dh as i32,
                    bi_planes: 1,
                    bi_bit_count: 24,
                    bi_compression: BI_RGB,
                    bi_size_image: pixel_bytes as u32,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                dh,
                pixels.as_mut_ptr() as *mut c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            );
            SelectObject(hdc_mem, old);
            DeleteObject(hbm);
            DeleteDC(hdc_mem);
            ReleaseDC(0, hdc_screen);

            if let Some(parent) = out_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let is_bmp = out_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("bmp"))
                .unwrap_or(false);
            if is_bmp {
                let file_size = (14 + 40 + pixel_bytes) as u32;
                let mut bmp = Vec::with_capacity(file_size as usize);
                bmp.extend_from_slice(b"BM");
                bmp.extend_from_slice(&file_size.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&54u32.to_le_bytes());
                bmp.extend_from_slice(&40u32.to_le_bytes());
                bmp.extend_from_slice(&(dw as i32).to_le_bytes());
                bmp.extend_from_slice(&(dh as i32).to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&24u16.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
                bmp.extend_from_slice(&0i32.to_le_bytes());
                bmp.extend_from_slice(&0i32.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&pixels);
                std::fs::write(out_path, &bmp)?;
            } else {
                // Convert bottom-up 24-bit BGR DIB into top-down RGB PNG for Vision LLMs!
                let mut rgb = vec![0u8; (dw as usize) * (dh as usize) * 3];
                for y in 0..(dh as usize) {
                    let src_row = ((dh as usize) - 1 - y) * row_stride;
                    let dst_row = y * (dw as usize) * 3;
                    for x in 0..(dw as usize) {
                        let s = src_row + x * 3;
                        let d = dst_row + x * 3;
                        rgb[d] = pixels[s + 2];
                        rgb[d + 1] = pixels[s + 1];
                        rgb[d + 2] = pixels[s];
                    }
                }
                let img = image::RgbImage::from_raw(dw, dh, rgb)
                    .ok_or_else(|| anyhow::anyhow!("Error: failed to construct PNG RgbImage"))?;
                img.save_with_format(out_path, image::ImageFormat::Png)?;
            }
            if record_scale {
                super::set_last_capture_scale(dw, dh, sw, sh);
            }
            Ok((dw, dh, out_path.display().to_string()))
        }
    }

    pub fn capture_desktop(out_path: &Path, limits: CaptureLimits) -> Result<(u32, u32, String)> {
        unsafe {
            let sw = GetSystemMetrics(SM_CXSCREEN).max(1) as u32;
            let sh = GetSystemMetrics(SM_CYSCREEN).max(1) as u32;
            capture_rect_image(0, 0, sw, sh, out_path, limits, true)
        }
    }

    pub fn capture_window(hwnd: HWND, out_path: &Path, limits: CaptureLimits) -> Result<(u32, u32, String)> {
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
            thread::sleep(Duration::from_millis(80));
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r) == 0 {
                bail!("Error: GetWindowRect failed");
            }
            let w = (r.right - r.left).max(16) as u32;
            let h = (r.bottom - r.top).max(16) as u32;
            capture_rect_image(r.left, r.top, w, h, out_path, limits, false)
        }
    }

    fn glide_cursor(to_x: i32, to_y: i32, speed_ms: u32, human_guard: bool) -> Result<()> {
        unsafe {
            if !super::is_global_computer_use_allowed() {
                bail!("Blocked: Computer Use halted before cursor motion");
            }
            if speed_ms == 0 {
                SetCursorPos(to_x, to_y);
                return Ok(());
            }
            let mut cur = POINT::default();
            let _ = GetCursorPos(&mut cur);
            let steps = 12usize;
            let per_step = (speed_ms / steps as u32).max(2);
            let mut last_expected = (cur.x, cur.y);
            for (i, (px, py)) in generate_cursor_glide_path(
                (cur.x as f32, cur.y as f32),
                (to_x as f32, to_y as f32),
                steps,
            )
            .into_iter()
            .enumerate()
            {
                if !super::is_global_computer_use_allowed() {
                    bail!("Blocked: Computer Use halted mid-motion");
                }
                if human_guard && i > 0 {
                    let mut actual = POINT::default();
                    let _ = GetCursorPos(&mut actual);
                    let dx = (actual.x - last_expected.0).abs();
                    let dy = (actual.y - last_expected.1).abs();
                    if dx > 28 || dy > 28 {
                        super::set_global_computer_use_allowed(false);
                        super::record_audit(
                            "human_override",
                            &format!("Human mouse override detected (drift {dx}x{dy}px) — halted"),
                            false,
                        );
                        bail!("Blocked: Human mouse override detected — Computer Use halted immediately");
                    }
                }
                SetCursorPos(px, py);
                last_expected = (px, py);
                thread::sleep(Duration::from_millis(per_step as u64));
            }
            Ok(())
        }
    }

    pub fn glide_and_click(x: i32, y: i32, button: &str, speed_ms: u32, human_guard: bool) -> Result<()> {
        glide_cursor(x, y, speed_ms, human_guard)?;
        unsafe {
            match button.trim().to_ascii_lowercase().as_str() {
                "right" => {
                    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
                    mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
                }
                "middle" => {
                    mouse_event(MOUSEEVENTF_MIDDLEDOWN, 0, 0, 0, 0);
                    mouse_event(MOUSEEVENTF_MIDDLEUP, 0, 0, 0, 0);
                }
                "double" => {
                    for _ in 0..2 {
                        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
                        thread::sleep(Duration::from_millis(35));
                    }
                }
                _ => {
                    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
                }
            }
        }
        Ok(())
    }

    pub fn glide_and_drag(
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        speed_ms: u32,
        human_guard: bool,
    ) -> Result<()> {
        glide_cursor(x1, y1, speed_ms / 2, human_guard)?;
        unsafe {
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        }
        thread::sleep(Duration::from_millis(30));
        let res = glide_cursor(x2, y2, speed_ms.max(80), human_guard);
        unsafe {
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        }
        res
    }

    pub fn send_unicode_text(text: &str) -> Result<()> {
        let mut inputs = Vec::new();
        for ch in text.chars() {
            if ch == '\r' {
                continue;
            }
            if ch == '\n' {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    u: INPUT_UNION {
                        ki: KEYBDINPUT { w_vk: 0x0D, w_scan: 0, dw_flags: 0, time: 0, dw_extra_info: 0 },
                    },
                });
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    u: INPUT_UNION {
                        ki: KEYBDINPUT { w_vk: 0x0D, w_scan: 0, dw_flags: KEYEVENTF_KEYUP, time: 0, dw_extra_info: 0 },
                    },
                });
                continue;
            }
            let mut buf = [0u16; 2];
            for &unit in ch.encode_utf16(&mut buf).iter() {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    u: INPUT_UNION {
                        ki: KEYBDINPUT { w_vk: 0, w_scan: unit, dw_flags: KEYEVENTF_UNICODE, time: 0, dw_extra_info: 0 },
                    },
                });
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    u: INPUT_UNION {
                        ki: KEYBDINPUT { w_vk: 0, w_scan: unit, dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, time: 0, dw_extra_info: 0 },
                    },
                });
            }
        }
        if !inputs.is_empty() {
            unsafe {
                let sent = SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
                if sent == 0 {
                    bail!("Error: SendInput returned 0 (desktop input may be blocked by UIPI/UAC)");
                }
            }
        }
        Ok(())
    }

    fn vk_for_name(name: &str) -> Option<u16> {
        match name.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => Some(0x11),
            "alt" => Some(0x12),
            "shift" => Some(0x10),
            "win" | "meta" | "super" => Some(0x5B),
            "enter" | "return" => Some(0x0D),
            "tab" => Some(0x09),
            "esc" | "escape" => Some(0x1B),
            "backspace" | "bs" => Some(0x08),
            "delete" | "del" => Some(0x2E),
            "insert" | "ins" => Some(0x2D),
            "space" => Some(0x20),
            "up" => Some(0x26),
            "down" => Some(0x28),
            "left" => Some(0x25),
            "right" => Some(0x27),
            "home" => Some(0x24),
            "end" => Some(0x23),
            "pageup" | "pgup" => Some(0x21),
            "pagedown" | "pgdn" => Some(0x22),
            "printscreen" | "prtsc" => Some(0x2C),
            "capslock" => Some(0x14),
            "numlock" => Some(0x90),
            "f1" => Some(0x70),
            "f2" => Some(0x71),
            "f3" => Some(0x72),
            "f4" => Some(0x73),
            "f5" => Some(0x74),
            "f6" => Some(0x75),
            "f7" => Some(0x76),
            "f8" => Some(0x77),
            "f9" => Some(0x78),
            "f10" => Some(0x79),
            "f11" => Some(0x7A),
            "f12" => Some(0x7B),
            "-" | "minus" => Some(0xBD),
            "=" | "equal" => Some(0xBB),
            "[" => Some(0xDB),
            "]" => Some(0xDD),
            "\\" => Some(0xDC),
            ";" => Some(0xBA),
            "'" => Some(0xDE),
            "," => Some(0xBC),
            "." => Some(0xBE),
            "/" => Some(0xBF),
            "`" => Some(0xC0),
            s if s.len() == 1 => {
                let b = s.as_bytes()[0].to_ascii_uppercase();
                if b.is_ascii_alphanumeric() { Some(b as u16) } else { None }
            }
            _ => None,
        }
    }

    pub fn send_key_combo(combo: &str) -> Result<()> {
        let vks: Vec<u16> = combo.split('+').filter_map(vk_for_name).collect();
        if vks.is_empty() {
            bail!("Unknown key combo `{combo}`");
        }
        let mut inputs = Vec::new();
        for &vk in &vks {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                u: INPUT_UNION {
                    ki: KEYBDINPUT { w_vk: vk, w_scan: 0, dw_flags: 0, time: 0, dw_extra_info: 0 },
                },
            });
        }
        for &vk in vks.iter().rev() {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                u: INPUT_UNION {
                    ki: KEYBDINPUT { w_vk: vk, w_scan: 0, dw_flags: KEYEVENTF_KEYUP, time: 0, dw_extra_info: 0 },
                },
            });
        }
        unsafe {
            SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        }
        Ok(())
    }

    pub fn scroll_wheel(delta_notches: i32) {
        let amount = (delta_notches * 120) as i32 as u32;
        unsafe {
            mouse_event(MOUSEEVENTF_WHEEL, 0, 0, amount, 0);
        }
    }

    pub fn read_clipboard_text() -> Result<String> {
        unsafe {
            if OpenClipboard(0) == 0 {
                bail!("OpenClipboard failed");
            }
            let h = GetClipboardData(CF_UNICODETEXT);
            if h.is_null() {
                CloseClipboard();
                return Ok(String::new());
            }
            let ptr = GlobalLock(h) as *const u16;
            let text = if ptr.is_null() {
                String::new()
            } else {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 65_536 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                String::from_utf16_lossy(slice)
            };
            GlobalUnlock(h);
            CloseClipboard();
            Ok(text)
        }
    }

    pub fn write_clipboard_text(text: &str) -> Result<()> {
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        utf16.push(0);
        let bytes = utf16.len() * 2;
        unsafe {
            if OpenClipboard(0) == 0 {
                bail!("OpenClipboard failed");
            }
            EmptyClipboard();
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if h.is_null() {
                CloseClipboard();
                bail!("GlobalAlloc failed");
            }
            let ptr = GlobalLock(h) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
                GlobalUnlock(h);
            }
            SetClipboardData(CF_UNICODETEXT, h);
            CloseClipboard();
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod unix_impl {
    use super::{CaptureLimits, DesktopWindowInfo, ScreenAndCursorInfo};
    use anyhow::{anyhow, bail, Result};
    use std::path::Path;
    use std::process::Command;

    fn run_ok(bin: &str, args: &[&str]) -> Result<String> {
        let out = Command::new(bin)
            .args(args)
            .output()
            .map_err(|e| anyhow!("Failed to run `{bin}`: {e}"))?;
        if !out.status.success() {
            bail!(
                "`{bin}` exited with {}: {}",
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    pub fn enum_windows() -> Result<Vec<DesktopWindowInfo>> {
        #[cfg(target_os = "macos")]
        {
            let script = r#"tell application "System Events"
    set out to ""
    repeat with p in (every application process whose visible is true)
        set pname to name of p
        set pidVal to unix id of p
        set out to out & (pidVal as string) & "\t" & pname & "\n"
    end repeat
    return out
end tell"#;
            let raw = run_ok("osascript", &["-e", script])?;
            let mut wins = Vec::new();
            for line in raw.lines() {
                if let Some((pid_s, title)) = line.split_once('\t') {
                    let hwnd = pid_s.trim().parse::<isize>().unwrap_or(0);
                    let title = title.trim().to_string();
                    if !title.is_empty() {
                        wins.push(DesktopWindowInfo { hwnd, title });
                    }
                }
            }
            return Ok(wins);
        }
        #[cfg(not(target_os = "macos"))]
        {
            if let Ok(raw) = run_ok("wmctrl", &["-lp"]) {
                let mut wins = Vec::new();
                for line in raw.lines() {
                    let mut cols = line.splitn(5, char::is_whitespace).filter(|s| !s.is_empty());
                    let id_hex = cols.next().unwrap_or("");
                    let _desk = cols.next();
                    let _pid = cols.next();
                    let _host = cols.next();
                    let title = cols.next().unwrap_or("").trim().to_string();
                    let hwnd = isize::from_str_radix(id_hex.trim_start_matches("0x"), 16).unwrap_or(0);
                    if !title.is_empty() {
                        wins.push(DesktopWindowInfo { hwnd, title });
                    }
                }
                return Ok(wins);
            }
            if let Ok(raw) = run_ok("xdotool", &["search", "--onlyvisible", "--name", "."]) {
                let mut wins = Vec::new();
                for wid in raw.lines() {
                    let wid_trim = wid.trim();
                    if wid_trim.is_empty() {
                        continue;
                    }
                    let title = run_ok("xdotool", &["getwindowname", wid_trim])
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    let hwnd = wid_trim.parse::<isize>().unwrap_or(0);
                    if !title.is_empty() {
                        wins.push(DesktopWindowInfo { hwnd, title });
                    }
                }
                return Ok(wins);
            }
            Ok(Vec::new())
        }
    }

    pub fn focus_window(hwnd: isize, title: &str) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let _ = hwnd;
            let escaped = title.replace('"', "\\\"");
            let script = format!(r#"tell application "{escaped}" to activate"#);
            let _ = run_ok("osascript", &["-e", &script])?;
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = title;
            let id_s = hwnd.to_string();
            if run_ok("xdotool", &["windowactivate", "--sync", &id_s]).is_ok() {
                return Ok(());
            }
            let hex_id = format!("0x{hwnd:x}");
            run_ok("wmctrl", &["-ia", &hex_id]).map(|_| ())
        }
    }

    pub fn manage_window(
        hwnd: isize,
        title: &str,
        action: &str,
        rect_opt: Option<(i32, i32, i32, i32)>,
    ) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let _ = hwnd;
            let escaped = title.replace('"', "\\\"");
            let script = match action {
                "minimize" => format!(
                    r#"tell application "System Events" to tell process "{escaped}" to set value of attribute "AXMinimized" of window 1 to true"#
                ),
                "restore" => format!(
                    r#"tell application "System Events" to tell process "{escaped}" to set value of attribute "AXMinimized" of window 1 to false"#
                ),
                "close" => format!(r#"tell application "{escaped}" to quit"#),
                "move_resize" => {
                    if let Some((x, y, w, h)) = rect_opt {
                        format!(
                            r#"tell application "System Events" to tell process "{escaped}"
    set position of window 1 to {{{x}, {y}}}
    set size of window 1 to {{{w}, {h}}}
end tell"#
                        )
                    } else {
                        return Ok(());
                    }
                }
                _ => format!(r#"tell application "{escaped}" to activate"#),
            };
            let _ = run_ok("osascript", &["-e", &script])?;
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = title;
            let id_s = hwnd.to_string();
            match action {
                "minimize" => {
                    let _ = run_ok("xdotool", &["windowminimize", &id_s])?;
                }
                "maximize" => {
                    let hex_id = format!("0x{hwnd:x}");
                    let _ = run_ok("wmctrl", &["-ir", &hex_id, "-b", "add,maximized_vert,maximized_horz"])?;
                }
                "restore" => {
                    let hex_id = format!("0x{hwnd:x}");
                    let _ = run_ok("wmctrl", &["-ir", &hex_id, "-b", "remove,maximized_vert,maximized_horz"])?;
                }
                "close" => {
                    let _ = run_ok("xdotool", &["windowclose", &id_s])?;
                }
                "move_resize" => {
                    if let Some((x, y, w, h)) = rect_opt {
                        let _ = run_ok("xdotool", &["windowmove", &id_s, &x.to_string(), &y.to_string()])?;
                        let _ = run_ok("xdotool", &["windowsize", &id_s, &w.to_string(), &h.to_string()])?;
                    }
                }
                _ => focus_window(hwnd, "")?,
            }
            Ok(())
        }
    }

    fn normalize_and_save_capture(
        tmp_png: &Path,
        out_path: &Path,
        limits: CaptureLimits,
        record_scale: bool,
    ) -> Result<(u32, u32, String)> {
        let img = image::open(tmp_png)
            .map_err(|e| anyhow!("Failed to decode captured image {}: {e}", tmp_png.display()))?;
        let sw = img.width().max(1);
        let sh = img.height().max(1);
        let scale_w = limits.max_width as f32 / sw as f32;
        let scale_h = limits.max_height as f32 / sh as f32;
        let scale = scale_w.min(scale_h).min(1.0);
        let dw = ((sw as f32 * scale).round() as u32).max(1);
        let dh = ((sh as f32 * scale).round() as u32).max(1);
        let final_img = if dw != sw || dh != sh {
            img.resize_exact(dw, dh, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        if let Some(parent) = out_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        final_img.save_with_format(out_path, image::ImageFormat::Png)?;
        let _ = std::fs::remove_file(tmp_png);
        if record_scale {
            super::set_last_capture_scale(dw, dh, sw, sh);
        }
        Ok((dw, dh, out_path.display().to_string()))
    }

    pub fn capture_desktop(out_path: &Path, limits: CaptureLimits) -> Result<(u32, u32, String)> {
        let tmp = out_path.with_extension("raw.png");
        let tmp_s = tmp.to_string_lossy().to_string();
        #[cfg(target_os = "macos")]
        {
            run_ok("screencapture", &["-x", &tmp_s])?;
            return normalize_and_save_capture(&tmp, out_path, limits, true);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let captured = run_ok("grim", &[&tmp_s]).is_ok()
                || run_ok("scrot", &["-o", &tmp_s]).is_ok()
                || run_ok("import", &["-window", "root", &tmp_s]).is_ok()
                || run_ok("gnome-screenshot", &["-f", &tmp_s]).is_ok();
            if !captured || !tmp.is_file() {
                bail!("No Linux screenshot utility succeeded (tried grim, scrot, import, gnome-screenshot)");
            }
            normalize_and_save_capture(&tmp, out_path, limits, true)
        }
    }

    pub fn capture_window(hwnd: isize, out_path: &Path, limits: CaptureLimits) -> Result<(u32, u32, String)> {
        let tmp = out_path.with_extension("win.raw.png");
        let tmp_s = tmp.to_string_lossy().to_string();
        #[cfg(target_os = "macos")]
        {
            let _ = hwnd;
            run_ok("screencapture", &["-x", &tmp_s])?;
            return normalize_and_save_capture(&tmp, out_path, limits, false);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let id_s = hwnd.to_string();
            if run_ok("import", &["-window", &id_s, &tmp_s]).is_ok() && tmp.is_file() {
                return normalize_and_save_capture(&tmp, out_path, limits, false);
            }
            capture_desktop(out_path, limits)
        }
    }

    pub fn click(x: i32, y: i32, button: &str) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let cmd_arg = match button {
                "right" => format!("rc:{x},{y}"),
                "double" => format!("dc:{x},{y}"),
                _ => format!("c:{x},{y}"),
            };
            if run_ok("cliclick", &[&cmd_arg]).is_ok() {
                return Ok(());
            }
            bail!("macOS click requires `cliclick` in PATH")
        }
        #[cfg(not(target_os = "macos"))]
        {
            let btn = match button {
                "right" => "3",
                "middle" => "2",
                _ => "1",
            };
            run_ok("xdotool", &["mousemove", "--sync", &x.to_string(), &y.to_string()])?;
            if button == "double" {
                run_ok("xdotool", &["click", "--repeat", "2", "1"])?;
            } else {
                run_ok("xdotool", &["click", btn])?;
            }
            Ok(())
        }
    }

    pub fn drag(x1: i32, y1: i32, x2: i32, y2: i32) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let dd = format!("dd:{x1},{y1}");
            let du = format!("du:{x2},{y2}");
            run_ok("cliclick", &[&dd, &du]).map(|_| ())
        }
        #[cfg(not(target_os = "macos"))]
        {
            run_ok("xdotool", &["mousemove", "--sync", &x1.to_string(), &y1.to_string()])?;
            run_ok("xdotool", &["mousedown", "1"])?;
            run_ok("xdotool", &["mousemove", "--sync", &x2.to_string(), &y2.to_string()])?;
            run_ok("xdotool", &["mouseup", "1"])?;
            Ok(())
        }
    }

    pub fn type_text(text: &str) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
            let script = format!(r#"tell application "System Events" to keystroke "{escaped}""#);
            run_ok("osascript", &["-e", &script]).map(|_| ())
        }
        #[cfg(not(target_os = "macos"))]
        {
            run_ok("xdotool", &["type", "--delay", "8", "--", text]).map(|_| ())
        }
    }

    pub fn press_key(combo: &str) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let parts: Vec<String> = combo.split('+').map(|p| p.trim().to_ascii_lowercase()).collect();
            let key = parts.last().cloned().unwrap_or_default();
            let escaped = key.replace('"', "\\\"");
            let script = if parts.iter().any(|p| p == "cmd" || p == "super" || p == "command") {
                format!(r#"tell application "System Events" to keystroke "{escaped}" using command down"#)
            } else if parts.iter().any(|p| p == "ctrl" || p == "control") {
                format!(r#"tell application "System Events" to keystroke "{escaped}" using control down"#)
            } else {
                format!(r#"tell application "System Events" to keystroke "{escaped}""#)
            };
            run_ok("osascript", &["-e", &script]).map(|_| ())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let mapped = combo
                .split('+')
                .map(|p| {
                    let key = p.trim().to_ascii_lowercase();
                    match key.as_str() {
                        "enter" | "return" => "Return".to_string(),
                        "esc" | "escape" => "Escape".to_string(),
                        "tab" => "Tab".to_string(),
                        "space" => "space".to_string(),
                        "backspace" => "BackSpace".to_string(),
                        "up" => "Up".to_string(),
                        "down" => "Down".to_string(),
                        "left" => "Left".to_string(),
                        "right" => "Right".to_string(),
                        _ => key,
                    }
                })
                .collect::<Vec<_>>()
                .join("+");
            run_ok("xdotool", &["key", "--clearmodifiers", &mapped]).map(|_| ())
        }
    }

    pub fn scroll_wheel(delta_notches: i32) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let dir = if delta_notches >= 0 { "up" } else { "down" };
            let count = delta_notches.abs().max(1);
            let _ = (dir, count);
            bail!("macOS scroll requires Accessibility event tap or `cliclick`")
        }
        #[cfg(not(target_os = "macos"))]
        {
            let btn = if delta_notches >= 0 { "4" } else { "5" };
            let repeat = delta_notches.abs().max(1).to_string();
            run_ok("xdotool", &["click", "--repeat", &repeat, btn]).map(|_| ())
        }
    }

    pub fn read_clipboard_text() -> Result<String> {
        #[cfg(target_os = "macos")]
        {
            return run_ok("pbpaste", &[]);
        }
        #[cfg(not(target_os = "macos"))]
        {
            if let Ok(s) = run_ok("wl-paste", &["--no-newline"]) {
                return Ok(s);
            }
            if let Ok(s) = run_ok("xclip", &["-o", "-selection", "clipboard"]) {
                return Ok(s);
            }
            if let Ok(s) = run_ok("xsel", &["--clipboard", "--output"]) {
                return Ok(s);
            }
            Ok(String::new())
        }
    }

    pub fn write_clipboard_text(text: &str) -> Result<()> {
        use std::io::Write;
        let candidates: &[(&str, &[&str])] = if cfg!(target_os = "macos") {
            &[("pbcopy", &[])]
        } else {
            &[
                ("wl-copy", &[]),
                ("xclip", &["-selection", "clipboard"]),
                ("xsel", &["--clipboard", "--input"]),
            ]
        };
        for (bin, args) in candidates {
            if let Ok(mut child) = Command::new(bin)
                .args(*args)
                .stdin(std::process::Stdio::piped())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                if child.wait().is_ok_and(|s| s.success()) {
                    return Ok(());
                }
            }
        }
        bail!("Failed to write OS clipboard (no clipboard helper available)")
    }

    pub fn screen_and_cursor_info() -> ScreenAndCursorInfo {
        #[cfg(target_os = "macos")]
        {
            let title = run_ok(
                "osascript",
                &["-e", r#"tell application "System Events" to get name of first application process whose frontmost is true"#],
            )
            .unwrap_or_default()
            .trim()
            .to_string();
            return ScreenAndCursorInfo {
                screen_width: 1920,
                screen_height: 1080,
                cursor_x: 0,
                cursor_y: 0,
                foreground_title: title,
            };
        }
        #[cfg(not(target_os = "macos"))]
        {
            let (mut sw, mut sh) = (1920u32, 1080u32);
            if let Ok(geom) = run_ok("xdotool", &["getdisplaygeometry"]) {
                let mut parts = geom.split_whitespace();
                if let (Some(w), Some(h)) = (parts.next(), parts.next()) {
                    sw = w.parse().unwrap_or(1920);
                    sh = h.parse().unwrap_or(1080);
                }
            }
            let (mut cx, mut cy) = (0i32, 0i32);
            if let Ok(loc) = run_ok("xdotool", &["getmouselocation", "--shell"]) {
                for l in loc.lines() {
                    if let Some(v) = l.strip_prefix("X=") {
                        cx = v.trim().parse().unwrap_or(0);
                    } else if let Some(v) = l.strip_prefix("Y=") {
                        cy = v.trim().parse().unwrap_or(0);
                    }
                }
            }
            let fg = run_ok("xdotool", &["getactivewindow", "getwindowname"])
                .unwrap_or_default()
                .trim()
                .to_string();
            ScreenAndCursorInfo {
                screen_width: sw,
                screen_height: sh,
                cursor_x: cx,
                cursor_y: cy,
                foreground_title: fg,
            }
        }
    }

    pub fn list_processes() -> Result<Vec<String>> {
        let out = run_ok("ps", &["-e", "-o", "comm="])?;
        let mut procs: Vec<String> = out
            .lines()
            .map(|l| l.trim().rsplit('/').next().unwrap_or("").to_string())
            .filter(|s| !s.is_empty())
            .collect();
        procs.sort();
        procs.dedup();
        Ok(procs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_GLOBAL_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn consent_gate_and_human_override_protect_desktop_automation() {
        let _guard = TEST_GLOBAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_global_computer_use_allowed(false);
        let mut ctrl = ComputerUseController::default();
        assert!(ctrl.plan_click((0.0, 0.0), (500.0, 300.0)).is_err());

        ctrl.grant_consent();
        assert!(is_global_computer_use_allowed());
        let path = ctrl.plan_click((10.0, 20.0), (510.0, 320.0)).unwrap();
        assert_eq!(path.len(), 16);
        assert_eq!(path[0], (10, 20));
        assert_eq!(*path.last().unwrap(), (510, 320));

        ctrl.on_human_override_or_esc();
        assert!(!is_global_computer_use_allowed());
        assert!(ctrl.plan_click((0.0, 0.0), (100.0, 100.0)).is_err());
    }

    #[test]
    fn capture_limits_preserves_aspect_ratio_when_downscaling_4k() {
        let lim = CaptureLimits::default();
        let (w, h) = lim.clamp_dimensions(3840, 2160);
        assert!(w <= 1280 && h <= 800);
        assert_eq!((w, h), (1280, 720));
    }

    #[test]
    fn granular_permissions_readonly_and_blocked_apps_enforce_safety() {
        let _guard = TEST_GLOBAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_global_computer_use_allowed(true);
        let mut pol = RuntimePolicy::default();
        pol.safety_mode = "read_only".into();
        set_runtime_policy(pol.clone());
        assert!(launch_desktop_target("__nakroth_blocked_test__.exe").is_err());

        pol.safety_mode = "full_auto".into();
        pol.perm_keyboard = false;
        set_runtime_policy(pol.clone());
        assert!(type_desktop_text("hello").is_err());

        pol.perm_keyboard = true;
        set_runtime_policy(pol);
        assert!(focus_window_by_title("1Password Vault").is_err());
        set_runtime_policy(RuntimePolicy::default());
        set_global_computer_use_allowed(false);
    }

    #[test]
    fn scale_mapping_rescales_downscaled_capture_coords_to_native_screen() {
        let _guard = TEST_GLOBAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_last_capture_scale(1280, 720, 2560, 1440);
        assert_eq!(map_capture_to_screen(640, 360), (1280, 720));
        set_last_capture_scale(1920, 1080, 1920, 1080);
        assert_eq!(map_capture_to_screen(500, 300), (500, 300));
    }

    #[test]
    fn confirm_destructive_blocks_destructive_ops_and_normalizes_json_args() {
        let _guard = TEST_GLOBAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_global_computer_use_allowed(true);
        let mut pol = RuntimePolicy::default();
        pol.safety_mode = "confirm_destructive".into();
        set_runtime_policy(pol);

        assert!(dispatch_tool_call("computer_launch", "__nakroth_test_app__.exe", Path::new(".")).is_err());
        assert!(dispatch_tool_call("computer_clipboard_write", "secret", Path::new(".")).is_err());
        assert!(dispatch_tool_call("computer_hotkey", "alt+f4", Path::new(".")).is_err());
        assert!(dispatch_tool_call("computer_manage_window", "close:Notepad", Path::new(".")).is_err());
        assert!(dispatch_tool_call("computer_click", "not_a_coord", Path::new(".")).is_err());

        let click_args = serde_json::json!({ "x": 420, "y": 210, "button": "double" });
        assert_eq!(normalize_tool_args_json("computer_click", Some(&click_args)), "420,210,double");
        let drag_args = serde_json::json!({ "x1": 10, "y1": 20, "x2": 300, "y2": 400 });
        assert_eq!(normalize_tool_args_json("computer_drag", Some(&drag_args)), "10,20,300,400");
        assert_eq!(byok_openai_computer_use_tools_json().len(), 16);

        if let Some(prefix) = build_agent_computer_use_prompt_prefix() {
            assert!(prefix.starts_with("<computer_use>"));
            assert!(prefix.contains("</computer_use>"));
        }

        set_runtime_policy(RuntimePolicy::default());
        set_global_computer_use_allowed(false);
    }
}
