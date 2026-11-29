use gpui::{prelude::*, Div, Rgba};
use theme_core::NakrothTheme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassSurfaceRole {
    Sidebar,
    EditorOrChat,
    FloatingCard,
}

#[derive(Debug, Clone, Copy)]
pub struct LiquidGlassStyle {
    pub bg: Rgba,
    pub border_top: Rgba,
    pub border_color: Rgba,
}

impl LiquidGlassStyle {
    pub fn resolve(
        theme: &NakrothTheme,
        enabled: bool,
        role: GlassSurfaceRole,
        focused: bool,
    ) -> Self {
        if !enabled {
            let bg = match role {
                GlassSurfaceRole::Sidebar => theme.bg_panel,
                GlassSurfaceRole::EditorOrChat => theme.bg_editor,
                GlassSurfaceRole::FloatingCard => theme.bg_elevated,
            };
            return Self {
                bg,
                border_top: theme.border_hairline,
                border_color: if focused {
                    theme.border_focus
                } else {
                    theme.border_hairline
                },
            };
        }

        let (base, alpha) = match role {
            GlassSurfaceRole::Sidebar => (theme.bg_panel, theme.bg_panel.a.min(0.74)),
            GlassSurfaceRole::EditorOrChat => (theme.bg_editor, theme.bg_editor.a.min(0.80)),
            GlassSurfaceRole::FloatingCard => (theme.bg_elevated, theme.bg_elevated.a.min(0.84)),
        };
        let bg = Rgba { a: alpha, ..base };
        let border_top = Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.07,
        };
        let border_color = if focused {
            Rgba {
                a: 0.24,
                ..theme.accent_primary
            }
        } else {
            theme.border_subtle
        };
        Self {
            bg,
            border_top,
            border_color,
        }
    }
}

pub fn apply_liquid_glass(
    el: Div,
    theme: &NakrothTheme,
    enabled: bool,
    role: GlassSurfaceRole,
    focused: bool,
) -> Div {
    let style = LiquidGlassStyle::resolve(theme, enabled, role, focused);
    el.bg(style.bg)
        .border_1()
        .border_color(style.border_color)
}

#[cfg(target_os = "windows")]
mod dwm {
    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmSetWindowAttribute(
            hwnd: *mut core::ffi::c_void,
            dwAttribute: u32,
            pvAttribute: *const core::ffi::c_void,
            cbAttribute: u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn GetForegroundWindow() -> *mut core::ffi::c_void;
        pub fn GetActiveWindow() -> *mut core::ffi::c_void;
        pub fn GetWindowThreadProcessId(hwnd: *mut core::ffi::c_void, lpdwProcessId: *mut u32) -> u32;
        pub fn EnumWindows(
            lpEnumFunc: unsafe extern "system" fn(*mut core::ffi::c_void, isize) -> i32,
            lParam: isize,
        ) -> i32;
        pub fn IsWindowVisible(hwnd: *mut core::ffi::c_void) -> i32;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowBlurMode {
    Off,
    Mica,
    Acrylic,
    Transparent,
}

impl WindowBlurMode {
    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "mica" => Self::Mica,
            "acrylic" => Self::Acrylic,
            "transparent" | "glass" => Self::Transparent,
            _ => Self::Off,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Mica => "mica",
            Self::Acrylic => "acrylic",
            Self::Transparent => "transparent",
        }
    }
}

/// Finds the primary visible Win32 HWND belonging to the current Nakroth process.
pub fn find_current_process_hwnd() -> *mut core::ffi::c_void {
    #[cfg(target_os = "windows")]
    unsafe {
        let my_pid = std::process::id();
        for cand in [dwm::GetActiveWindow(), dwm::GetForegroundWindow()] {
            if !cand.is_null() {
                let mut pid: u32 = 0;
                dwm::GetWindowThreadProcessId(cand, &mut pid);
                if pid == my_pid {
                    return cand;
                }
            }
        }
        struct EnumCtx {
            pid: u32,
            found: *mut core::ffi::c_void,
        }
        unsafe extern "system" fn enum_cb(hwnd: *mut core::ffi::c_void, lparam: isize) -> i32 {
            let ctx = &mut *(lparam as *mut EnumCtx);
            if dwm::IsWindowVisible(hwnd) != 0 {
                let mut pid: u32 = 0;
                dwm::GetWindowThreadProcessId(hwnd, &mut pid);
                if pid == ctx.pid {
                    ctx.found = hwnd;
                    return 0;
                }
            }
            1
        }
        let mut ctx = EnumCtx {
            pid: my_pid,
            found: core::ptr::null_mut(),
        };
        dwm::EnumWindows(enum_cb, (&mut ctx as *mut EnumCtx) as isize);
        ctx.found
    }
    #[cfg(not(target_os = "windows"))]
    {
        core::ptr::null_mut()
    }
}

/// Applies Windows 11 DWM backdrop mode (`Off`, `Mica`, `Acrylic`, `Transparent`) live to an HWND.
///
/// # Safety
/// `hwnd` must be null or a valid Win32 `HWND` for a live window.
pub unsafe fn apply_windows_backdrop_mode(hwnd: *mut core::ffi::c_void, mode: WindowBlurMode) -> bool {
    if hwnd.is_null() {
        return false;
    }
    #[cfg(target_os = "windows")]
    unsafe {
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
        let dark: i32 = 1;
        let _ = dwm::DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        // 1 = None, 2 = Mica, 3 = Acrylic (TransientWindow), 4 = Tabbed (Mica Alt)
        let backdrop_type: i32 = match mode {
            WindowBlurMode::Off => 1,
            WindowBlurMode::Mica => 2,
            WindowBlurMode::Acrylic => 3,
            WindowBlurMode::Transparent => 4,
        };
        dwm::DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&backdrop_type as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        ) == 0
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = mode;
        false
    }
}

/// Applies Windows 11 DWM backdrop mode to the active Nakroth window without restart.
pub fn apply_current_window_backdrop(mode: WindowBlurMode) -> bool {
    let hwnd = find_current_process_hwnd();
    unsafe { apply_windows_backdrop_mode(hwnd, mode) }
}

/// Applies Windows 11 DWM Mica/Acrylic backdrop when supported by the OS.
///
/// # Safety
/// `hwnd` must be null or a valid Win32 `HWND` for a live window.
pub unsafe fn apply_windows_backdrop(hwnd: *mut core::ffi::c_void, enable_acrylic: bool) -> bool {
    unsafe {
        apply_windows_backdrop_mode(
            hwnd,
            if enable_acrylic {
                WindowBlurMode::Acrylic
            } else {
                WindowBlurMode::Off
            },
        )
    }
}
