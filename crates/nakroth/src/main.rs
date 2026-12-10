#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod memtrim;
mod motion_check;

use anyhow::Result;
use gpui::{
    px, size, App, AppContext, Application, AssetSource, Bounds, SharedString, TitlebarOptions,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
};
use rust_embed::RustEmbed;
use std::borrow::Cow;
use storage::StateDb;
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};
use workspace::NakrothRootWindow;

#[derive(RustEmbed)]
#[folder = "../../assets"]
struct EmbeddedAssets;

struct NakrothAssets {
    live_assets_root: Option<std::path::PathBuf>,
}

impl NakrothAssets {
    fn new(dev_enabled: bool) -> Self {
        let live_assets_root = if dev_enabled {
            let mut candidates: Vec<std::path::PathBuf> = Vec::new();
            if let Ok(src) = std::env::var("NAKROTH_DEV_SOURCE") {
                candidates.push(std::path::PathBuf::from(src).join("assets"));
            }
            if let Ok(cwd) = std::env::current_dir() {
                candidates.push(cwd.join("assets"));
            }
            if let Ok(exe) = std::env::current_exe() {
                let mut cur = exe.parent();
                for _ in 0..5 {
                    if let Some(d) = cur {
                        candidates.push(d.join("assets"));
                        cur = d.parent();
                    }
                }
            }
            #[cfg(windows)]
            candidates.push(std::path::PathBuf::from(r"D:\Nakroth\App\assets"));
            candidates.into_iter().find(|p| p.is_dir())
        } else {
            None
        };
        Self { live_assets_root }
    }
}

impl AssetSource for NakrothAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if let Some(ref root) = self.live_assets_root {
            let disk_path = root.join(path);
            if disk_path.is_file() {
                if let Ok(bytes) = std::fs::read(&disk_path) {
                    return Ok(Some(Cow::Owned(bytes)));
                }
            }
        }
        Ok(EmbeddedAssets::get(path).map(|f| f.data))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(EmbeddedAssets::iter()
            .filter(|p| p.starts_with(path))
            .map(|p| SharedString::from(p.into_owned()))
            .collect())
    }
}

fn init_logging() -> Result<tracing_appender::non_blocking::WorkerGuard> {
    paths::ensure_all_dirs()?;
    let file_appender = tracing_appender::rolling::daily(paths::logs_dir(), "nakroth.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_writer(non_blocking).with_ansi(false))
        .try_init()
        .ok();
    Ok(guard)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("nakroth {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("Nakroth — Native Rust GPUI AI-First IDE & Multi-Agent Cockpit");
        println!("Usage: nakroth [OPTIONS] [PATH]");
        println!("  --version, -V    Print version");
        println!("  --help, -h       Print help");
        println!("  --dev            Enable Developer Mode (live reload & seamless hot-swap)");
        println!("  --smoke-boot     Initialize storage/logs and exit cleanly");
        println!("  mcp-stdio        Run local Nakroth MCP JSON-RPC 2.0 server over stdio");
        return Ok(());
    }
    let dev_flag = args.iter().any(|a| a == "--dev")
        || std::env::var("NAKROTH_DEV")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    if dev_flag {
        std::env::set_var("NAKROTH_DEV", "1");
    }
    if args.get(1).map(|a| a.as_str()) == Some("mcp-stdio") {
        return agent_skills::mcp::run_mcp_stdio_loop();
    }

    let _log_guard = init_logging()?;
    let crash_log_path = paths::logs_dir().join("crash-latest.log");
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let msg = format!(
            "NAKROTH CRASH REPORT\nUnixEpoch: {secs}\nInfo: {info}\nBacktrace:\n{bt}\n"
        );
        let _ = std::fs::write(&crash_log_path, &msg);
        eprintln!("{msg}");
    }));
    tracing::info!("Starting Nakroth v{}", env!("CARGO_PKG_VERSION"));

    let db = StateDb::open_default()?;
    tracing::info!("SQLite state initialized at {}", db.path().display());

    let motion = motion_check::detect_motion_capability(false);
    tracing::info!(
        "Motion capability: rdp={}, battery_saver={}, allow_anim={}",
        motion.is_remote_desktop,
        motion.is_battery_saver,
        motion.allow_animated_background
    );
    let _atlas = gpui_fast_windows::DirectXAtlas::new(2048, 2048);

    if args.iter().any(|a| a == "--smoke-boot") {
        let _ = memtrim::trim_working_set();
        let metrics = memtrim::sample_process_metrics();
        println!("NAKROTH_SMOKE_BOOT_OK {}", memtrim::format_ram_mb(metrics.working_set_bytes));
        return Ok(());
    }

    // Post-boot working set trim after 1.5s
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let _ = memtrim::trim_working_set();
    });

    let mut diff_pair: Option<(String, String)> = None;
    let mut initial_path: Option<String> = None;
    if let Some(pos) = args.iter().position(|a| a == "--diff") {
        if pos + 2 < args.len() {
            diff_pair = Some((args[pos + 1].clone(), args[pos + 2].clone()));
        }
    } else {
        initial_path = args.iter().skip(1).find(|a| !a.starts_with('-')).cloned();
    }

    // Single-instance IPC forward: if Nakroth is already running and user opened a file/folder/diff,
    // forward it to the existing window instead of spawning a duplicate process.
    if !args.iter().any(|a| a == "--new-window" || a == "--hot-swap") {
        let ipc_cmd = if let Some((ref l, ref r)) = diff_pair {
            Some(workspace::session_ipc::IpcCommand::DiffFiles {
                left: l.clone(),
                right: r.clone(),
            })
        } else if let Some(ref raw) = initial_path {
            let (p, line, col) = workspace::session_ipc::parse_path_with_line_col(raw);
            let abs = if p.is_absolute() {
                p
            } else {
                std::env::current_dir().unwrap_or_default().join(p)
            };
            Some(workspace::session_ipc::IpcCommand::OpenPath {
                path: abs.to_string_lossy().into_owned(),
                line,
                col,
            })
        } else {
            None
        };
        if let Some(cmd) = ipc_cmd {
            if workspace::session_ipc::try_send_to_existing_instance(&cmd) {
                return Ok(());
            }
        }
    }

    let ipc_server = workspace::session_ipc::start_ipc_server();
    let saved_bounds = workspace::session_ipc::load_session_state().window_bounds;
    workspace::register_embedded_sound_loader(|rel| {
        EmbeddedAssets::get(rel).map(|f| f.data.into_owned())
    });

    Application::new().with_assets(NakrothAssets::new(dev_flag)).run(move |cx: &mut App| {
        let (win_w, win_h) = saved_bounds
            .as_ref()
            .map(|b| (b.width.clamp(960.0, 3840.0), b.height.clamp(600.0, 2160.0)))
            .unwrap_or((1440.0, 900.0));
        let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
        let db_clone = db.clone();
        let path_clone = initial_path.clone();
        let diff_clone = diff_pair.clone();
        let mut ipc_server_opt = ipc_server;
        let window_result = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(900.0), px(560.0))),
                kind: WindowKind::Normal,
                window_background: WindowBackgroundAppearance::Blurred,
                titlebar: Some(TitlebarOptions {
                    title: Some(SharedString::from("Nakroth")),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            move |window, cx| {
                let root = cx.new(|cx| {
                    let fh = cx.focus_handle();
                    fh.focus(window);
                    // Adaptive smooth ticker: 33ms (~30 FPS) when animating or streaming,
                    // 140ms when idle, 260ms when window is unfocused (zero CPU/GPU waste).
                    cx.spawn(async move |this, cx| {
                        let mut wait_ms: u64 = 48;
                        loop {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(wait_ms))
                                .await;
                            let mut next_ms = 140u64;
                            let alive = this.update(cx, |ws: &mut NakrothRootWindow, cx| {
                                let mut dirty = ws.tick_animations();
                                if ws.maybe_dispatch_queued_prompt(cx) {
                                    dirty = true;
                                }
                                ws.maybe_prewarm_active_worker(cx);
                                next_ms = ws.next_tick_interval_ms();
                                if dirty {
                                    cx.notify();
                                }
                            });
                            if alive.is_err() {
                                break;
                            }
                            wait_ms = next_ms;
                        }
                    })
                    .detach();
                    // Silent background pre-warm for active persistent AI worker (1.2s after first frame)
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(1200))
                            .await;
                        let _ = this.update(cx, |ws: &mut NakrothRootWindow, cx| {
                            ws.prewarm_pending = true;
                            ws.maybe_prewarm_active_worker(cx);
                        });
                    })
                    .detach();
                    // Non-blocking startup update check against GitHub Releases latest.json (4s delay)
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(4))
                            .await;
                        let _ = this.update(cx, |ws: &mut NakrothRootWindow, cx| {
                            ws.check_for_updates_status(cx);
                        });
                    })
                    .detach();
                    let mut ws = NakrothRootWindow::new(Some(db_clone), path_clone, fh);
                    if let Some((rx, guard)) = ipc_server_opt.take() {
                        ws.attach_ipc_server(rx, guard);
                    }
                    if let Some((left, right)) = diff_clone {
                        ws.open_diff_files(std::path::PathBuf::from(left), std::path::PathBuf::from(right));
                    }
                    ws
                });
                let close_root = root.clone();
                window.on_window_should_close(cx, move |_window, cx| {
                    close_root.update(cx, |ws, cx| {
                        if ws.needs_close_confirmation() {
                            ws.confirm_close_modal_open = true;
                            cx.notify();
                            false
                        } else {
                            ws.on_clean_exit();
                            true
                        }
                    })
                });
                root
            },
        );
        if let Err(error) = window_result {
            tracing::error!(%error, "Failed to open Nakroth window");
        }
        cx.activate(true);
    });

    Ok(())
}
