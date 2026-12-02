//! Nakroth Developer Mode:
//! 1. **Zero-Restart Live Runtime Reload** (`settings.json`, `.nakroth/settings.json`,
//!    `.nakroth/rules.md`, VS Code extensions, themes, fonts, and live disk `assets/`).
//! 2. **Seamless State-Preserving Binary Hot-Swap**: watches `<source>/target/dev/nakroth-next.exe`
//!    (plus debug/release binaries) and runs background incremental `cargo build --bin nakroth`
//!    without locking the running `.exe` on Windows, persists the full session snapshot, spawns
//!    the freshly built binary into a versioned `%LOCALAPPDATA%\Nakroth\dev-bin\nakroth-live-*.exe`,
//!    and hands off seamlessly.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{div, prelude::*, px, Context, Div, MouseButton, Rgba};
use ui::{h_flex, v_flex};

use crate::NakrothRootWindow;

pub struct DevRuntimeState {
    pub popover_open: bool,
    pub last_poll: Instant,
    pub runtime_reload_count: usize,
    pub last_reload_label: String,
    pub last_settings_mtime: Option<SystemTime>,
    pub last_project_settings_mtime: Option<SystemTime>,
    pub last_rules_mtime: Option<SystemTime>,
    pub last_ext_mtime: Option<SystemTime>,
    pub launch_exe_mtime: Option<SystemTime>,
    pub seen_candidate: Option<(PathBuf, SystemTime, u64, Instant)>,
    pub pending_swap_binary: Option<PathBuf>,
    pub build_in_progress: bool,
    pub build_status: String,
    pub build_rx: Option<Receiver<Result<PathBuf, String>>>,
}

impl DevRuntimeState {
    pub fn new(project_path: &str) -> Self {
        let launch_exe_mtime = std::env::current_exe()
            .ok()
            .and_then(|p| file_mtime(&p));
        let proj_settings = Path::new(project_path).join(".nakroth").join("settings.json");
        let proj_rules = Path::new(project_path).join(".nakroth").join("rules.md");
        Self {
            popover_open: false,
            last_poll: Instant::now(),
            runtime_reload_count: 0,
            last_reload_label: "Idle · watching".to_string(),
            last_settings_mtime: file_mtime(&paths::settings_file()),
            last_project_settings_mtime: file_mtime(&proj_settings),
            last_rules_mtime: file_mtime(&proj_rules),
            last_ext_mtime: file_mtime(&paths::vscode_extensions_dir()),
            launch_exe_mtime,
            seen_candidate: None,
            pending_swap_binary: None,
            build_in_progress: false,
            build_status: String::new(),
            build_rx: None,
        }
    }
}

pub fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

pub fn is_valid_nakroth_source(dir: &Path) -> bool {
    dir.join("Cargo.toml").is_file() && dir.join("crates").join("nakroth").join("Cargo.toml").is_file()
}

/// Auto-detects the Nakroth source repository root for Dev Mode hot-builds & binary watching.
pub fn detect_dev_source_dir(configured: &str, project_path: &str) -> Option<PathBuf> {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        let p = PathBuf::from(trimmed);
        if is_valid_nakroth_source(&p) {
            return Some(p);
        }
    }
    if let Ok(env_src) = std::env::var("NAKROTH_DEV_SOURCE") {
        let p = PathBuf::from(env_src.trim());
        if is_valid_nakroth_source(&p) {
            return Some(p);
        }
    }
    if !project_path.trim().is_empty() {
        let p = PathBuf::from(project_path);
        if is_valid_nakroth_source(&p) {
            return Some(p);
        }
        let sub = p.join("App");
        if is_valid_nakroth_source(&sub) {
            return Some(sub);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent();
        for _ in 0..5 {
            let Some(dir) = cur else {
                break;
            };
            if is_valid_nakroth_source(dir) {
                return Some(dir.to_path_buf());
            }
            cur = dir.parent();
        }
    }
    #[cfg(windows)]
    {
        let fallback = PathBuf::from(r"D:\Nakroth\App");
        if is_valid_nakroth_source(&fallback) {
            return Some(fallback);
        }
    }
    None
}

/// Scans standard Dev Mode binary output paths (`target/dev/nakroth-next.exe`,
/// `target/debug/nakroth.exe`, `target/release/nakroth.exe`) and returns the newest
/// binary that is strictly newer than the running process's launch mtime.
pub fn find_newer_binary(
    source_dir: &Path,
    _current_exe: Option<&Path>,
    launch_mtime: Option<SystemTime>,
) -> Option<(PathBuf, SystemTime, u64)> {
    #[cfg(windows)]
    let candidates = [
        source_dir.join("target").join("dev").join("nakroth-next.exe"),
        source_dir.join("target").join("debug").join("nakroth.exe"),
        source_dir.join("target").join("release").join("nakroth.exe"),
    ];
    #[cfg(not(windows))]
    let candidates = [
        source_dir.join("target").join("dev").join("nakroth-next"),
        source_dir.join("target").join("debug").join("nakroth"),
        source_dir.join("target").join("release").join("nakroth"),
    ];

    let threshold = launch_mtime
        .map(|t| t + Duration::from_secs(2))
        .unwrap_or(UNIX_EPOCH);

    let mut best: Option<(PathBuf, SystemTime, u64)> = None;
    for cand in candidates {
        let Ok(meta) = std::fs::metadata(&cand) else {
            continue;
        };
        if !meta.is_file() || meta.len() < 1_000_000 {
            continue;
        }
        let Ok(mt) = meta.modified() else {
            continue;
        };
        if mt <= threshold {
            continue;
        }
        if best.as_ref().map(|(_, bt, _)| mt > *bt).unwrap_or(true) {
            best = Some((cand, mt, meta.len()));
        }
    }
    best
}

/// Copies `new_binary` into a fresh versioned path under `dev-bin/` (bypassing Windows
/// running-exe locks), prunes stale dev-bin copies, and spawns the new instance with
/// `--dev --hot-swap --new-window` so it immediately restores the saved session snapshot.
pub fn spawn_hot_swap_relaunch(
    new_binary: &Path,
    project_path: &str,
    source_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    let dev_bin_dir = paths::app_data_dir().join("dev-bin");
    std::fs::create_dir_all(&dev_bin_dir).map_err(|e| format!("mkdir dev-bin failed: {e}"))?;

    // Prune older staged binaries (ignore locked ones still running)
    if let Ok(rd) = std::fs::read_dir(&dev_bin_dir) {
        let mut entries: Vec<(PathBuf, SystemTime)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let mt = e.metadata().ok()?.modified().ok()?;
                Some((p, mt))
            })
            .collect();
        entries.sort_by_key(|(_, mt)| std::cmp::Reverse(*mt));
        for (old_path, _) in entries.into_iter().skip(2) {
            let _ = std::fs::remove_file(old_path);
        }
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    #[cfg(windows)]
    let live_name = format!("nakroth-live-{ts}.exe");
    #[cfg(not(windows))]
    let live_name = format!("nakroth-live-{ts}");
    let live_path = dev_bin_dir.join(live_name);

    std::fs::copy(new_binary, &live_path)
        .map_err(|e| format!("failed to copy new binary to {}: {e}", live_path.display()))?;

    let mut cmd = std::process::Command::new(&live_path);
    cmd.arg("--dev").arg("--hot-swap").arg("--new-window");
    if !project_path.trim().is_empty() {
        cmd.arg(project_path);
    }
    cmd.env("NAKROTH_DEV", "1");
    if let Some(src) = source_dir {
        cmd.env("NAKROTH_DEV_SOURCE", src);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn()
        .map_err(|e| format!("failed to launch hot-swapped binary: {e}"))?;

    Ok(live_path)
}

/// Runs an incremental `cargo build [--release] --bin nakroth` on a background thread
/// and stages the compiled binary to `<source>/target/dev/nakroth-next[.exe]`.
pub fn spawn_background_cargo_build(
    source_dir: PathBuf,
    release: bool,
) -> Receiver<Result<PathBuf, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut cmd = std::process::Command::new("cargo");
        cmd.current_dir(&source_dir).arg("build");
        if release {
            cmd.arg("--release");
        }
        cmd.arg("--bin").arg("nakroth");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        match cmd.output() {
            Ok(out) if out.status.success() => {
                let profile = if release { "release" } else { "debug" };
                #[cfg(windows)]
                let built = source_dir.join("target").join(profile).join("nakroth.exe");
                #[cfg(not(windows))]
                let built = source_dir.join("target").join(profile).join("nakroth");

                let dev_dir = source_dir.join("target").join("dev");
                let _ = std::fs::create_dir_all(&dev_dir);
                #[cfg(windows)]
                let staged = dev_dir.join("nakroth-next.exe");
                #[cfg(not(windows))]
                let staged = dev_dir.join("nakroth-next");

                match std::fs::copy(&built, &staged) {
                    Ok(_) => {
                        let _ = tx.send(Ok(staged));
                    }
                    Err(e) => {
                        let _ = tx.send(Err(format!("Built ok, stage copy failed: {e}")));
                    }
                }
            }
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                let tail = stderr
                    .lines()
                    .rev()
                    .find(|l| l.contains("error[") || l.contains("error:"))
                    .or_else(|| stderr.lines().last())
                    .unwrap_or("cargo build failed");
                let _ = tx.send(Err(tail.trim().to_string()));
            }
            Err(e) => {
                let _ = tx.send(Err(format!("failed to invoke cargo: {e}")));
            }
        }
    });
    rx
}

/// Floating Dev Mode popover anchored right below the Topbar `DEV` pill.
pub fn render_dev_mode_popover(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let src_dir = detect_dev_source_dir(&ws.settings.dev_source_dir, &ws.project_path);
    let has_source_repo = src_dir.is_some();
    let src_label = src_dir
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "Installed app (Runtime Reload only)".to_string());
    let has_pending = ws.dev_runtime.pending_swap_binary.is_some();
    let building = ws.dev_runtime.build_in_progress;

    let toggle_row = |label: &'static str,
                      sub: &'static str,
                      on: bool,
                      kind: u8,
                      cx: &mut Context<NakrothRootWindow>| {
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(5.0))
            .cursor_pointer()
            .hover(|s| s.bg(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.04 }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    cx.stop_propagation();
                    match kind {
                        0 => {
                            this.settings.dev_live_runtime_reload =
                                !this.settings.dev_live_runtime_reload;
                            let _ = this.settings.save_to(&paths::settings_file());
                        }
                        1 => {
                            this.settings.dev_auto_hot_swap = !this.settings.dev_auto_hot_swap;
                            let _ = this.settings.save_to(&paths::settings_file());
                        }
                        2 => {
                            this.frame_hud.visible = !this.frame_hud.visible;
                        }
                        _ => {}
                    }
                    cx.notify();
                }),
            )
            .child(
                v_flex()
                    .gap(px(1.0))
                    .child(div().text_size(px(11.0)).text_color(t.text_primary).child(label))
                    .child(div().text_size(px(9.5)).text_color(t.text_muted).child(sub)),
            )
            .child(
                div()
                    .px(px(7.0))
                    .py(px(1.5))
                    .rounded(px(4.0))
                    .bg(if on {
                        Rgba { a: 0.18, ..t.accent_emerald }
                    } else {
                        t.bg_elevated
                    })
                    .border_1()
                    .border_color(if on { t.accent_emerald } else { t.border_hairline })
                    .text_size(px(9.5))
                    .text_color(if on { t.accent_emerald } else { t.text_muted })
                    .child(if on { "ON" } else { "OFF" }),
            )
    };

    v_flex()
        .absolute()
        .right(px(120.0))
        .top(px(42.0))
        .w(px(330.0))
        .p(px(10.0))
        .gap(px(8.0))
        .rounded(px(8.0))
        .bg(t.bg_popover)
        .border_1()
        .border_color(t.border_subtle)
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()),
        )
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            div()
                                .size(px(7.0))
                                .rounded(px(4.0))
                                .bg(if building {
                                    t.accent_secondary
                                } else {
                                    t.accent_emerald
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Nakroth Dev Mode"),
                        ),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(t.text_muted)
                        .child(format!("Reloads: {}", ws.dev_runtime.runtime_reload_count)),
                ),
        )
        .child(
            v_flex()
                .w_full()
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .bg(t.bg_void)
                .border_1()
                .border_color(t.border_hairline)
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(t.text_muted)
                        .child(format!("Source: {src_label}")),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(if building {
                            t.accent_secondary
                        } else {
                            t.text_secondary
                        })
                        .child(if !ws.dev_runtime.build_status.is_empty() {
                            ws.dev_runtime.build_status.clone()
                        } else {
                            ws.dev_runtime.last_reload_label.clone()
                        }),
                ),
        )
        .when(has_pending, |el| {
            el.child(
                h_flex()
                    .w_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(5.0))
                    .bg(Rgba { a: 0.22, ..t.accent_emerald })
                    .border_1()
                    .border_color(t.accent_emerald)
                    .justify_center()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(t.text_primary)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.trigger_dev_hot_swap();
                            cx.notify();
                        }),
                    )
                    .child("↻ New Build Ready — Hot-Swap Now"),
            )
        })
        .child(
            h_flex()
                .w_full()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .flex_1()
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(5.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_hairline)
                        .justify_center()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.dev_reload_runtime_now();
                                cx.notify();
                            }),
                        )
                        .child("↻ Reload Runtime"),
                )
                .when(has_source_repo, |row| {
                    row.child(
                        h_flex()
                            .flex_1()
                            .h(px(28.0))
                            .px(px(8.0))
                            .rounded(px(5.0))
                            .bg(if building { t.bg_panel } else { Rgba { a: 0.16, ..palette.primary } })
                            .border_1()
                            .border_color(if building { t.border_hairline } else { palette.primary })
                            .justify_center()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(10.5))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.start_dev_rebuild(false);
                                    cx.notify();
                                }),
                            )
                            .child(if building { "Building…" } else { "⚡ Fast Build & Swap" }),
                    )
                }),
        )
        .when(has_source_repo, |el| {
            el.child(
                h_flex()
                    .w_full()
                    .h(px(26.0))
                    .px(px(8.0))
                    .rounded(px(5.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_hairline)
                    .justify_center()
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.border_color(t.border_subtle))
                    .text_size(px(10.0))
                    .text_color(t.text_secondary)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.start_dev_rebuild(true);
                            cx.notify();
                        }),
                    )
                    .child("Build Release & Hot-Swap (Optimized)"),
            )
        })
        .child(div().w_full().h(px(1.0)).bg(t.border_hairline))
        .child(toggle_row(
            "Live Runtime Watch (No Restart)",
            "Auto-reloads settings, theme, rules & extensions",
            ws.settings.dev_live_runtime_reload,
            0,
            cx,
        ))
        .child(toggle_row(
            "Auto Hot-Swap on New Build",
            "Saves session & swaps binary automatically",
            ws.settings.dev_auto_hot_swap,
            1,
            cx,
        ))
        .child(toggle_row(
            "Frame-Time & FPS HUD",
            "Show live FPS / p95 / RAM overlay",
            ws.frame_hud.visible,
            2,
            cx,
        ))
        .child(
            h_flex()
                .w_full()
                .pt(px(2.0))
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(t.text_muted)
                        .child("Shortcut: Ctrl+Shift+F5 reload"),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.text_color(t.accent_danger))
                        .text_size(px(9.5))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.settings.dev_mode = false;
                                this.dev_runtime.popover_open = false;
                                let _ = this.settings.save_to(&paths::settings_file());
                                cx.notify();
                            }),
                        )
                        .child("Turn Off Dev Mode"),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_nakroth_workspace_source_dir() {
        let manifest_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        assert!(is_valid_nakroth_source(&manifest_root));
        let detected = detect_dev_source_dir(
            &manifest_root.to_string_lossy(),
            "",
        );
        assert_eq!(detected.as_deref(), Some(manifest_root.as_path()));
    }
}
