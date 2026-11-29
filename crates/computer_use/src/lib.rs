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

fn check_policy(class: CuActionClass, tool_name: &str, target_hint: Option<&str>) -> Result<RuntimePolicy> {
    if !is_global_computer_use_allowed() {
        record_audit(tool_name, "BLOCKED: Master CU toggle is OFF", false);
        bail!("Computer Use is OFF. Enable 'Computer Use' in Settings > Computer Use or click the Status Bar CU badge (Esc stops immediately).");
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
        bail!("Computer Use Safety Mode is set to Read-Only (Screen & Windows inspection only). Switch to Full Auto in Settings > Computer Use.");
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
        bail!("Permission for `{tool_name}` is disabled in Settings > Computer Use.");
    }
    if let Some(hint) = target_hint {
        let low = hint.to_ascii_lowercase();
        for blk in &p.blocked_apps {
            let bl = blk.trim().to_ascii_lowercase();
            if !bl.is_empty() && low.contains(&bl) {
                record_audit(tool_name, &format!("BLOCKED app guard: `{blk}`"), false);
                bail!("Blocked by Computer Use Protected App Guard: `{blk}`");
            }
        }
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
        Ok(Vec::new())
    }
}

// 3. Focus window by title
pub fn focus_window_by_title(title_substr: &str) -> Result<String> {
    let _p = check_policy(CuActionClass::WindowMutate, "computer_focus", Some(title_substr))?;
    let q = title_substr.trim().to_ascii_lowercase();
    let wins = list_desktop_windows_raw()?;
    if let Some(w) = wins.into_iter().find(|w| w.title.to_ascii_lowercase().contains(&q)) {
        #[cfg(windows)]
        win32_impl::focus_hwnd(w.hwnd);
        record_audit("computer_focus", &w.title, true);
        Ok(format!("Focused window `{}`", w.title))
    } else {
        record_audit("computer_focus", &format!("Not found: {title_substr}"), false);
        bail!("No visible desktop window matching `{title_substr}`")
    }
}

// 4. Manage window (minimize / maximize / restore / close / move_resize)
pub fn manage_window(
    title_substr: &str,
    action: &str,
    rect_opt: Option<(i32, i32, i32, i32)>,
) -> Result<String> {
    let _p = check_policy(CuActionClass::WindowMutate, "computer_manage_window", Some(title_substr))?;
    let q = title_substr.trim().to_ascii_lowercase();
    let wins = list_desktop_windows_raw()?;
    let Some(w) = wins.into_iter().find(|w| w.title.to_ascii_lowercase().contains(&q)) else {
        bail!("No visible desktop window matching `{title_substr}`");
    };
    #[cfg(windows)]
    win32_impl::manage_hwnd(w.hwnd, action, rect_opt)?;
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
        win32_impl::capture_bmp(out_path, limits)
    }
    #[cfg(not(windows))]
    {
        let _ = (out_path, limits);
        bail!("Native desktop screenshot capture is currently implemented for Windows")
    }
}

// 6. Capture specific window screenshot
pub fn capture_window_screenshot(title_substr: &str, out_path: &Path) -> Result<(u32, u32, String)> {
    let p = check_policy(CuActionClass::ScreenCapture, "computer_window_screenshot", Some(title_substr))?;
    let q = title_substr.trim().to_ascii_lowercase();
    let wins = list_desktop_windows_raw()?;
    let Some(w) = wins.into_iter().find(|w| w.title.to_ascii_lowercase().contains(&q)) else {
        bail!("No visible desktop window matching `{title_substr}`");
    };
    let limits = CaptureLimits {
        max_width: p.capture_max_width.max(320),
        max_height: p.capture_max_height.max(200),
    };
    #[cfg(windows)]
    {
        let res = win32_impl::capture_window_bmp(w.hwnd, out_path, limits)?;
        record_audit("computer_window_screenshot", &format!("{} ({}x{})", w.title, res.0, res.1), true);
        Ok(res)
    }
    #[cfg(not(windows))]
    {
        let _ = (out_path, limits);
        bail!("Window screenshot requires Windows")
    }
}

// 7. Click desktop
pub fn click_desktop(x: i32, y: i32, button: &str) -> Result<String> {
    let p = check_policy(CuActionClass::Mouse, "computer_click", None)?;
    #[cfg(windows)]
    {
        win32_impl::glide_and_click(x, y, button, p.mouse_speed_ms)?;
        let msg = format!("Clicked ({x}, {y}) with `{button}` button.");
        record_audit("computer_click", &msg, true);
        Ok(msg)
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y, button, p);
        bail!("Win32 desktop click requires Windows")
    }
}

// 8. Drag desktop (x1, y1) -> (x2, y2)
pub fn drag_desktop(x1: i32, y1: i32, x2: i32, y2: i32) -> Result<String> {
    let p = check_policy(CuActionClass::Mouse, "computer_drag", None)?;
    #[cfg(windows)]
    {
        win32_impl::glide_and_drag(x1, y1, x2, y2, p.mouse_speed_ms)?;
        let msg = format!("Dragged ({x1},{y1}) -> ({x2},{y2}).");
        record_audit("computer_drag", &msg, true);
        Ok(msg)
    }
    #[cfg(not(windows))]
    {
        let _ = (x1, y1, x2, y2, p);
        bail!("Win32 desktop drag requires Windows")
    }
}

// 9. Type Unicode text
pub fn type_desktop_text(text: &str) -> Result<String> {
    let _p = check_policy(CuActionClass::Keyboard, "computer_type", None)?;
    #[cfg(windows)]
    {
        win32_impl::send_unicode_text(text)?;
        let msg = format!("Typed {} char(s).", text.chars().count());
        record_audit("computer_type", &msg, true);
        Ok(msg)
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        bail!("Win32 desktop typing requires Windows")
    }
}

// 10. Press key combo
pub fn press_desktop_key(combo: &str) -> Result<String> {
    let _p = check_policy(CuActionClass::Keyboard, "computer_key", None)?;
    #[cfg(windows)]
    {
        win32_impl::send_key_combo(combo)?;
        let msg = format!("Pressed key combo `{combo}`.");
        record_audit("computer_key", combo, true);
        Ok(msg)
    }
    #[cfg(not(windows))]
    {
        let _ = combo;
        bail!("Win32 key press requires Windows")
    }
}

// 11. Scroll mouse wheel
pub fn scroll_desktop(delta_notches: i32) -> Result<String> {
    let _p = check_policy(CuActionClass::Mouse, "computer_scroll", None)?;
    #[cfg(windows)]
    {
        win32_impl::scroll_wheel(delta_notches);
        let msg = format!("Scrolled {delta_notches} notch(es).");
        record_audit("computer_scroll", &msg, true);
        Ok(msg)
    }
    #[cfg(not(windows))]
    {
        let _ = delta_notches;
        bail!("Win32 scroll requires Windows")
    }
}

// 12. Clipboard Read (Win32 CF_UNICODETEXT)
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
        Ok(String::new())
    }
}

// 13. Clipboard Write (Win32 CF_UNICODETEXT)
pub fn clipboard_write(text: &str) -> Result<String> {
    let _p = check_policy(CuActionClass::ClipboardWrite, "computer_clipboard_write", None)?;
    #[cfg(windows)]
    {
        win32_impl::write_clipboard_text(text)?;
        let msg = format!("Wrote {} char(s) to Windows clipboard.", text.chars().count());
        record_audit("computer_clipboard_write", &msg, true);
        Ok(msg)
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        bail!("Win32 clipboard write requires Windows")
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
        ScreenAndCursorInfo {
            screen_width: 1920,
            screen_height: 1080,
            cursor_x: 0,
            cursor_y: 0,
            foreground_title: String::new(),
        }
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
        Ok(Vec::new())
    }
}

pub fn wait_ms(ms: u64) -> Result<String> {
    ensure_global_consent()?;
    let clamped = ms.min(10_000);
    std::thread::sleep(std::time::Duration::from_millis(clamped));
    record_audit("computer_wait", &format!("{clamped}ms"), true);
    Ok(format!("Waited {clamped}ms."))
}

/// Universal Dispatcher used by BOTH BYOK tools and the Localhost HTTP Bridge for ALL CLI Agents
/// (Claude, OMP, Codex, OpenCode, Antigravity, Gemini)!
pub fn dispatch_tool_call(tool: &str, body: &str, capture_dir: &Path) -> Result<String> {
    let body = body.trim();
    match tool.trim() {
        "computer_screenshot" => {
            let dest = capture_dir.join("desktop-latest.bmp");
            capture_desktop_screenshot(&dest)
                .map(|(w, h, p)| format!("Captured desktop screenshot ({w}x{h}) saved to {p}"))
        }
        "computer_window_screenshot" => {
            let dest = capture_dir.join("window-latest.bmp");
            capture_window_screenshot(body, &dest)
                .map(|(w, h, p)| format!("Captured window `{body}` ({w}x{h}) saved to {p}"))
        }
        "computer_launch" => launch_desktop_target(body),
        "computer_windows" => list_desktop_windows().map(|wins| {
            wins.into_iter()
                .take(30)
                .map(|w| format!("[{}] {}", w.hwnd, w.title))
                .collect::<Vec<_>>()
                .join("\n")
        }),
        "computer_focus" => focus_window_by_title(body),
        "computer_manage_window" => {
            let parts: Vec<&str> = body.split('|').map(str::trim).collect();
            let title = parts.first().copied().unwrap_or("");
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
            manage_window(title, act, rect)
        }
        "computer_click" => {
            let parts: Vec<&str> = body
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .collect();
            let x = parts.first().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            let y = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            let btn = parts.get(2).copied().unwrap_or("left");
            click_desktop(x, y, btn)
        }
        "computer_drag" => {
            let parts: Vec<&str> = body
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .collect();
            let x1 = parts.first().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            let y1 = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            let x2 = parts.get(2).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            let y2 = parts.get(3).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            drag_desktop(x1, y1, x2, y2)
        }
        "computer_type" => type_desktop_text(body),
        "computer_key" => press_desktop_key(body),
        "computer_scroll" => {
            let delta = body.parse::<i32>().unwrap_or(-3);
            scroll_desktop(delta)
        }
        "computer_clipboard_read" => clipboard_read(),
        "computer_clipboard_write" => clipboard_write(body),
        "computer_screen_info" => get_cursor_and_screen_info().map(|i| {
            format!(
                "Screen {}x{}, Cursor ({}, {}), Foreground: `{}`",
                i.screen_width, i.screen_height, i.cursor_x, i.cursor_y, i.foreground_title
            )
        }),
        "computer_processes" => {
            list_processes().map(|ps| ps.into_iter().take(60).collect::<Vec<_>>().join(", "))
        }
        "computer_wait" => wait_ms(body.parse::<u64>().unwrap_or(500)),
        other => bail!("unknown computer_use tool `{other}`"),
    }
}

/// Global Loopback HTTP Bridge (`127.0.0.1:<port>`) so EVERY AI CLI Agent
/// (Claude, OMP, Codex, OpenCode, Antigravity, Gemini) can invoke Nakroth's 14 Win32 Computer Use tools
/// with full live consent, 7-permission matrix, blocked-apps guard, and real-time Audit Log!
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
        use std::io::{Read, Write};
        for stream in listener.incoming().flatten() {
            let mut s = stream;
            let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(1200)));
            let mut raw = Vec::with_capacity(4096);
            let mut tmp = [0u8; 8192];
            let mut header_end: Option<usize> = None;
            let mut expected_body_len: usize = 0;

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
                                            expected_body_len = v.trim().parse::<usize>().unwrap_or(0).min(262_144);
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
                        if raw.len() >= 262_144 {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            if raw.is_empty() {
                continue;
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
                        let args = val.get("args").and_then(|v| v.as_str()).unwrap_or("");
                        match dispatch_tool_call(tool, args, &capture_dir) {
                            Ok(out) => (
                                "200 OK",
                                serde_json::json!({ "ok": true, "output": out }).to_string(),
                            ),
                            Err(e) => (
                                "403 Forbidden",
                                serde_json::json!({ "ok": false, "error": e.to_string() }).to_string(),
                            ),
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
    });
    if let Ok(mut g) = lock.lock() {
        *g = Some((url.clone(), token.clone()));
    }
    Some((url, token))
}

/// Builds a concise prompt context block injected into ALL AI Agents (Claude, OMP, Codex, OpenCode, Antigravity, Gemini)
/// whenever Computer Use is ON, so every agent knows the live endpoint, token, and all 14 Win32 tools!
pub fn build_agent_computer_use_prompt_prefix() -> Option<String> {
    if !is_global_computer_use_allowed() {
        return None;
    }
    let (url, token) = active_bridge_endpoint()?;
    let pol = get_runtime_policy();
    Some(format!(
        "[Nakroth Computer Use ACTIVE | mode={} | endpoint={}/tool | header X-Nakroth-Token: {}]\nYou may execute desktop actions via POST {}/tool with JSON {{\"tool\":\"<name>\",\"args\":\"<args>\"}} (or <tool_call name=\"<name>\"> for BYOK). Available tools: computer_screenshot, computer_window_screenshot, computer_windows, computer_focus, computer_manage_window, computer_click, computer_drag, computer_type, computer_key, computer_scroll, computer_launch, computer_clipboard_read, computer_clipboard_write, computer_screen_info, computer_processes, computer_wait.\n\n",
        pol.safety_mode, url, token, url
    ))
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

    fn capture_rect_bmp(
        sx: i32,
        sy: i32,
        sw: u32,
        sh: u32,
        out_path: &Path,
        limits: CaptureLimits,
    ) -> Result<(u32, u32, String)> {
        unsafe {
            let (dw, dh) = limits.clamp_dimensions(sw.max(1), sh.max(1));
            let hdc_screen = GetDC(0);
            if hdc_screen == 0 {
                bail!("GetDC(0) failed");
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
            Ok((dw, dh, out_path.display().to_string()))
        }
    }

    pub fn capture_bmp(out_path: &Path, limits: CaptureLimits) -> Result<(u32, u32, String)> {
        unsafe {
            let sw = GetSystemMetrics(SM_CXSCREEN).max(1) as u32;
            let sh = GetSystemMetrics(SM_CYSCREEN).max(1) as u32;
            capture_rect_bmp(0, 0, sw, sh, out_path, limits)
        }
    }

    pub fn capture_window_bmp(hwnd: HWND, out_path: &Path, limits: CaptureLimits) -> Result<(u32, u32, String)> {
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
            thread::sleep(Duration::from_millis(80));
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r) == 0 {
                bail!("GetWindowRect failed");
            }
            let w = (r.right - r.left).max(16) as u32;
            let h = (r.bottom - r.top).max(16) as u32;
            capture_rect_bmp(r.left, r.top, w, h, out_path, limits)
        }
    }

    fn glide_cursor(to_x: i32, to_y: i32, speed_ms: u32) {
        unsafe {
            if speed_ms == 0 {
                SetCursorPos(to_x, to_y);
                return;
            }
            let mut cur = POINT::default();
            let _ = GetCursorPos(&mut cur);
            let steps = 12usize;
            let per_step = (speed_ms / steps as u32).max(2);
            for (px, py) in generate_cursor_glide_path((cur.x as f32, cur.y as f32), (to_x as f32, to_y as f32), steps) {
                SetCursorPos(px, py);
                thread::sleep(Duration::from_millis(per_step as u64));
            }
        }
    }

    pub fn glide_and_click(x: i32, y: i32, button: &str, speed_ms: u32) -> Result<()> {
        glide_cursor(x, y, speed_ms);
        unsafe {
            match button.trim().to_ascii_lowercase().as_str() {
                "right" => {
                    mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0, 0);
                    mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0);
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

    pub fn glide_and_drag(x1: i32, y1: i32, x2: i32, y2: i32, speed_ms: u32) -> Result<()> {
        glide_cursor(x1, y1, speed_ms / 2);
        unsafe {
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        }
        thread::sleep(Duration::from_millis(30));
        glide_cursor(x2, y2, speed_ms.max(80));
        unsafe {
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        }
        Ok(())
    }

    pub fn send_unicode_text(text: &str) -> Result<()> {
        let mut inputs = Vec::new();
        for unit in text.encode_utf16() {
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
        if !inputs.is_empty() {
            unsafe {
                SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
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
            "backspace" => Some(0x08),
            "delete" | "del" => Some(0x2E),
            "space" => Some(0x20),
            "up" => Some(0x26),
            "down" => Some(0x28),
            "left" => Some(0x25),
            "right" => Some(0x27),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_gate_and_human_override_protect_desktop_automation() {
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
        set_global_computer_use_allowed(true);
        let mut pol = RuntimePolicy::default();
        pol.safety_mode = "read_only".into();
        set_runtime_policy(pol.clone());
        assert!(launch_desktop_target("notepad.exe").is_err());

        pol.safety_mode = "full_auto".into();
        pol.perm_keyboard = false;
        set_runtime_policy(pol.clone());
        assert!(type_desktop_text("hello").is_err());

        pol.perm_keyboard = true;
        set_runtime_policy(pol);
        assert!(focus_window_by_title("1Password Vault").is_err());
        set_global_computer_use_allowed(false);
    }
}
