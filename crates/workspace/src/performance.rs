use crate::{ram_label, NakrothRootWindow, StandalonePage};
use gpui::{canvas, div, point, prelude::*, px, Context, Div, FontWeight, MouseButton, PathBuilder, Rgba};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use ui::{h_flex, v_flex};

mod details;
mod hud;
mod services;
mod views;
#[cfg(windows)]
mod windows;

const MIB: u64 = 1024 * 1024;
const GROUPS: [&str; 4] = ["Nakroth", "WebView2", "Node.js & Bun", "Other processes"];
const SECTIONS: [&str; 11] = [
    "Overview",
    "Memory",
    "Processes",
    "Extensions",
    "AI Agents",
    "Editor",
    "Rendering",
    "Language Servers",
    "Terminal",
    "Diagnostics",
    "Optimization",
];

#[derive(Default)]
pub(super) struct Monitor {
    current: Option<Reading>,
    history: VecDeque<Sample>,
    pending: Option<mpsc::Receiver<Reading>>,
    worker: Option<mpsc::SyncSender<mpsc::Sender<Reading>>>,
    last_request: Option<Instant>,
    paused: bool,
    frozen_frames: VecDeque<f32>,
    section: usize,
    range: usize,
    metric: usize,
    sort: usize,
    descending: bool,
    filter: String,
    searching: bool,
    hover: Option<f32>,
    chart_bounds: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    pub(super) hud_drag: Option<(f32, f32)>,
    hud_position: Option<(f32, f32)>,
    pub(super) activation_errors: HashSet<String>,
    pub(super) extension_ready: HashMap<String, Duration>,
    pub(super) failures: VecDeque<String>,
    timings: VecDeque<String>,
    idle_since: Option<Instant>,
    host_idle_since: Option<Instant>,
    last_idle_check: Option<Instant>,
    idle_minutes: Option<u64>,
    pub(super) economy: bool,
    pub(super) host_touched: Option<Instant>,
}

#[derive(Default, Clone)]
struct Process {
    pid: u32,
    parent: Option<u32>,
    started: u64,
    uptime: u64,
    name: String,
    status: String,
    memory: u64,
    cpu: Option<f64>,
    private_ws: Option<u64>,
    commit: Option<u64>,
    level: usize,
}

struct Reading {
    at: Instant,
    groups: [(u64, usize); 4],
    processes: Vec<Process>,
    available: u64,
    physical: u64,
    used: u64,
    gpu: Option<f64>,
    vram: Option<u64>,
    shared_gpu: Option<u64>,
    renderer: Option<String>,
    fps: Option<f64>,
    last_crash: Option<String>,
}

#[derive(Clone, Copy)]
struct Sample {
    at: Instant,
    values: [Option<f64>; 5],
    committed: Option<u64>,
}

fn descendants(root: u32, list: Vec<Process>) -> Vec<Process> {
    let mut children = HashMap::<u32, Vec<usize>>::new();
    let mut queue = Vec::new();
    for (i, p) in list.iter().enumerate() {
        if p.pid == root {
            queue.push((i, 0));
        }
        if let Some(parent) = p.parent {
            children.entry(parent).or_default().push(i);
        }
    }
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    while let Some((idx, level)) = queue.pop() {
        let p = &list[idx];
        if !seen.insert(p.pid) {
            continue;
        }
        if let Some(kids) = children.get(&p.pid) {
            queue.extend(
                kids.iter()
                    .filter(|&&i| list[i].started >= p.started)
                    .map(|&i| (i, level + 1)),
            );
        }
        result.push(Process { level, ..p.clone() });
    }
    result
}

fn breakdown(list: &[Process]) -> [(u64, usize); 4] {
    let mut groups = [(0, 0); 4];
    for p in list {
        let kind = if p.level == 0 {
            0
        } else {
            match p.name.trim_end_matches(".exe") {
                "msedgewebview2" | "webview2" => 1,
                "node" | "bun" => 2,
                _ => 3,
            }
        };
        groups[kind].0 += p.memory;
        groups[kind].1 += 1;
    }
    groups
}

impl Reading {
    fn total(&self) -> u64 {
        self.groups.iter().map(|g| g.0).sum()
    }
    fn cpu(&self) -> Option<f64> {
        self.processes.first()?.cpu?;
        Some(
            self.processes
                .iter()
                .filter_map(|p| p.cpu)
                .sum::<f64>()
                .clamp(0., 100.),
        )
    }
    fn sample(&self) -> Sample {
        Sample {
            at: self.at,
            values: [
                Some(self.total() as f64),
                self.cpu(),
                self.gpu,
                self.fps,
                self.vram.map(|n| n as f64),
            ],
            committed: self.processes.first().and_then(|p| p.commit),
        }
    }
}

fn diagnostics() -> (Option<String>, Option<String>) {
    use std::io::{BufRead, Read};
    let logs = paths::logs_dir();
    let day = chrono::Utc::now().format("%Y-%m-%d");
    let renderer = std::fs::File::open(logs.join(format!("nakroth.log.{day}")))
        .ok()
        .and_then(|file| {
            std::io::BufReader::new(file.take(256 * 1024))
                .lines()
                .map_while(Result::ok)
                .filter_map(|s| {
                    s.split_once("Using GPU: ")
                        .map(|(_, name)| name.chars().take(80).collect())
                })
                .last()
        });
    let crash = std::fs::metadata(logs.join("crash-latest.log"))
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| {
            chrono::DateTime::<chrono::Local>::from(t)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        });
    (renderer, crash)
}

fn sample_worker(rx: mpsc::Receiver<mpsc::Sender<Reading>>) {
    let mut sys = System::new();
    let mut previous = HashSet::new();
    let (renderer, last_crash) = diagnostics();
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    #[cfg(windows)]
    let mut counters = windows::Counters::new();
    while let Ok(tx) = rx.recv_timeout(Duration::from_secs(8)) {
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::new().with_memory().with_cpu(),
        );
        let list = sys
            .processes()
            .iter()
            .map(|(pid, p)| Process {
                pid: pid.as_u32(),
                parent: p.parent().map(|id| id.as_u32()),
                started: p.start_time(),
                memory: p.memory(),
                ..Default::default()
            })
            .collect();
        let mut processes = descendants(std::process::id(), list);
        for row in &mut processes {
            if let Some(p) = sys.process(sysinfo::Pid::from_u32(row.pid)) {
                row.name = p.name().to_string_lossy().to_ascii_lowercase();
                row.status = p.status().to_string();
                row.uptime = p.run_time();
                let value = p.cpu_usage() as f64 / cores;
                row.cpu = (previous.contains(&(row.pid, row.started)) && value.is_finite())
                    .then_some(value.clamp(0., 100.));
            }
        }
        previous = processes.iter().map(|p| (p.pid, p.started)).collect();
        #[cfg(windows)]
        let (gpu, vram, shared_gpu) = counters.sample(&mut processes);
        #[cfg(not(windows))]
        let (gpu, vram, shared_gpu) = (None, None, None);
        let reading = Reading {
            at: Instant::now(),
            groups: breakdown(&processes),
            processes,
            available: sys.available_memory(),
            physical: sys.total_memory(),
            used: sys.used_memory(),
            gpu,
            vram,
            shared_gpu,
            renderer: renderer.clone(),
            last_crash: last_crash.clone(),
            fps: None,
        };
        if tx.send(reading).is_err() {
            break;
        }
    }
}

impl Monitor {
    fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if self.paused {
            self.pending = None;
            self.worker = None;
        } else {
            self.request();
        }
    }

    pub(super) fn request(&mut self) {
        if self.pending.is_some() {
            return;
        }
        self.last_request = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        if !self
            .worker
            .as_ref()
            .is_some_and(|w| w.try_send(tx.clone()).is_ok())
        {
            let (sender, requests) = mpsc::sync_channel(1);
            if std::thread::Builder::new()
                .name("nakroth-metrics".into())
                .spawn(move || sample_worker(requests))
                .is_err()
            {
                return;
            }
            if sender.try_send(tx).is_err() {
                return;
            }
            self.worker = Some(sender);
        }
        self.pending = Some(rx);
    }
    fn accept(&mut self, reading: Reading) {
        while self
            .history
            .front()
            .is_some_and(|s| reading.at.saturating_duration_since(s.at) > Duration::from_secs(3600))
            || self.history.len() >= 3601
        {
            self.history.pop_front();
        }
        if reading.groups[0].1 > 0 {
            self.history.push_back(reading.sample())
        }
        self.current = Some(reading);
    }
    pub(super) fn record_timing(&mut self, summary: String) {
        if self.timings.len() >= 12 { self.timings.pop_front(); }
        self.timings.push_back(format!("{}   {}", chrono::Local::now().format("%H:%M:%S"), summary));
    }

    pub(super) fn record_failure(&mut self, category: &str) {
        if self.failures.len() >= 32 {
            self.failures.pop_front();
        }
        self.failures.push_back(format!(
            "{}   {}",
            chrono::Local::now().format("%H:%M:%S"),
            category
        ));
    }
}

fn memory(bytes: u64) -> String {
    if bytes >= 1024 * MIB {
        format!("{:.2} GiB", bytes as f64 / (1024 * MIB) as f64)
    } else {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    }
}

fn plot(points: Vec<(f32, f32)>, color: Rgba, grid: Rgba, height: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width) - 8.0;
            let h = f32::from(bounds.size.height) - 10.0;
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            let xy = |x: f32, y: f32| {
                point(
                    bounds.origin.x + px(4.0 + x * w),
                    bounds.origin.y + px(5.0 + (1.0 - y) * h),
                )
            };
            let mut guides = PathBuilder::stroke(px(1.0));
            for n in 0..=4 {
                let y = n as f32 / 4.0;
                guides.move_to(xy(0.0, y));
                guides.line_to(xy(1.0, y));
            }
            if let Ok(path) = guides.build() {
                window.paint_path(path, grid);
            }
            let Some(&(x, y)) = points.first() else { return };
            let mut line = PathBuilder::stroke(px(2.0));
            let mut area = PathBuilder::fill();
            area.move_to(xy(x, 0.0));
            area.line_to(xy(x, y));
            line.move_to(xy(x, y));
            let mut previous = x;
            let mut interrupted = false;
            for &(x, y) in points.iter().skip(1) {
                if !y.is_finite() {
                    area.line_to(xy(previous, 0.));
                    area.close();
                    interrupted = true;
                    continue;
                }
                if interrupted {
                    area.move_to(xy(x, 0.));
                    line.move_to(xy(x, y));
                    interrupted = false;
                } else {
                    line.line_to(xy(x, y));
                }
                area.line_to(xy(x, y));
                previous = x;
            }
            if let Some(&(x, y)) = points.last() {
                area.line_to(xy(x, 0.0));
                area.close();
                if points.len() > 1 {
                    if let Ok(path) = area.build() {
                        window.paint_path(path, Rgba { a: 0.11, ..color });
                    }
                    if let Ok(path) = line.build() {
                        window.paint_path(path, color);
                    }
                }
                let center = xy(x, y);
                window.paint_quad(
                    gpui::fill(
                        gpui::Bounds::new(center - point(px(3.0), px(3.0)), gpui::size(px(6.0), px(6.0))),
                        color,
                    )
                    .corner_radii(px(3.0)),
                );
            }
        },
    )
    .w_full()
    .h(px(height))
    .flex_shrink_0()
}

impl NakrothRootWindow {
    pub(super) fn poll_performance(&mut self) -> bool {
        let visible = self.standalone_page == StandalonePage::Ram && self.window_is_focused;
        self.retire_idle_services();
        let m = &mut self.performance;
        let mut changed = false;
        if let Some(rx) = &m.pending {
            match rx.try_recv() {
                Ok(mut sample) => {
                    m.pending = None;
                    self.status.ram_label = ram_label(sample.processes.first().map(|p| p.memory / MIB));
                    sample.fps = self
                        .status
                        .fps_label
                        .strip_suffix(" FPS")
                        .and_then(|s| s.parse().ok());
                    m.frozen_frames.clone_from(&self.frame_hud.samples_ms);
                    m.accept(sample);
                    changed = visible;
                }
                Err(mpsc::TryRecvError::Disconnected) => m.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if visible
            && !m.paused
            && m.last_request
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(if m.economy { 3 } else { 1 }))
        {
            m.request()
        }
        if !visible {
            m.searching = false;
            m.hover = None;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_sample_includes_our_own_process() {
        let mut m = Monitor::default();
        m.request();
        let r = m
            .pending
            .take()
            .unwrap()
            .recv_timeout(Duration::from_secs(12))
            .unwrap();
        eprintln!(
            "resident={} private={:?} commit={:?}",
            r.total(),
            r.processes[0].private_ws,
            r.processes[0].commit
        );
        assert_eq!(r.groups[0].1, 1);
        assert!(r.groups[0].0 > 0 && r.total() >= r.groups[0].0);
        assert!(r.physical > 0 && r.available <= r.physical);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "uses an isolated GPUI window and a disposable profile"]
    fn gpui_monitor_sections_and_hud() {
        use gpui::{size, App, AppContext, Application, Bounds, WindowBounds, WindowOptions};
        crate::configure_windowed_webviews();
        let root = std::env::temp_dir().join(format!("nk-monitor-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        paths::set_override_root(root.clone()).unwrap();
        let done = std::rc::Rc::new(std::cell::Cell::new(0));
        let result = done.clone();
        Application::new().run(move |cx: &mut App| {
            let mut m = Monitor::default();
            m.request();
            let reading = m
                .pending
                .take()
                .unwrap()
                .recv_timeout(Duration::from_secs(12))
                .unwrap();
            m.accept(reading);
            let opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(950.), px(650.)),
                    cx,
                ))),
                titlebar: Some(gpui::TitlebarOptions { title: Some("Nakroth test".into()), appears_transparent: true, traffic_light_position: None }),
                focus: false,
                show: false,
                ..Default::default()
            };
            let handle = cx
                .open_window(opts, move |_, cx| {
                    cx.new(|cx| {
                        let mut app =
                            NakrothRootWindow::new(None, Some(root.display().to_string()), cx.focus_handle());
                        app.performance = m;
                        app.standalone_page = StandalonePage::Ram;
                        app.frame_hud.visible = true;
                        app
                    })
                })
                .unwrap();
            let window: gpui::AnyWindowHandle = handle.into();
            for i in 0..SECTIONS.len() {
                handle
                    .update(cx, |ws, _, cx| {
                        ws.performance.section = i;
                        ws.performance.hover = Some(0.9);
                        ws.performance.hud_drag = Some((5., 5.));
                        assert!(ws.drag_fps_hud(440., 62., true));
                        assert!(ws.performance.hud_position.unwrap().1 >= 100.);
                        assert!(!ws.drag_fps_hud(440., 62., false));
                        cx.notify();
                    })
                    .unwrap();
                window
                    .update(cx, |_, w, cx| {
                        w.refresh();
                        w.draw(cx).clear();
                    })
                    .unwrap();
                eprintln!("Rendered {}", SECTIONS[i]);
                result.set(i + 1);
            }
            handle.update(cx, |ws, _, cx| {
                use crate::{OpenDocumentKind, OpenTab, WorkspaceMode};
                ws.settings.separate_chat_and_editor_threads = true;
                ws.mode = WorkspaceMode::Chat;
                ws.create_new_chat_thread(Some("Fixture A"));
                let a = ws.active_chat_thread_idx;
                let id = ws.current_thread().id.clone();
                ws.current_run_mut().begin_turn();
                ws.current_thread_mut().draft_input = "only in A".into();
                ws.send_ai_prompt(cx);
                assert_eq!(ws.current_run().prompt_queue.len(),1);
                ws.create_new_chat_thread(Some("Fixture B"));
                assert!(!ws.current_run().mascot_agent_running);
                assert!(ws.current_run().prompt_queue.is_empty());
                assert!(ws.current_thread().external_session_id.is_none());
                ws.current_run_mut().begin_turn();
                ws.apply_event_to_target(true,&id,acp_client::AcpStreamEvent::MessageDelta {
                    message_id:"fixture".into(),text_delta:"reply for A".into(),
                });
                assert!(ws.current_thread().blocks.is_empty());
                ws.stop_active_ai_turn();
                ws.switch_chat_thread(a);
                assert!(ws.current_run().mascot_agent_running);
                assert_eq!(ws.current_run().prompt_queue[0].text,"only in A");
                assert!(ws.current_thread().matches_fulltext("reply for a"));
                ws.current_run_mut().finish_turn();
                ws.mode=WorkspaceMode::Editor;
                assert!(ws.current_run().prompt_queue.is_empty());
                ws.standalone_page=StandalonePage::None;
                ws.settings.minimap_enabled=true;
                ws.settings.word_wrap=true;
                ws.settings_open=false;
                ws.docks.left_visible=false;
                ws.docks.right_visible=false;
                ws.docks.bottom_visible=false;
                ws.open_tabs.push(OpenTab { path: "fixture.rs".into(),title:"fixture.rs".into(),is_dirty:false,
                    kind:OpenDocumentKind::Code(editor_view::EditorViewState::from_text(900,"fn line() {\n    let value = 3;\n}\n\n".repeat(160).as_str())) });
                ws.active_tab_idx=Some(ws.open_tabs.len()-1);
                cx.notify();
            }).unwrap();
            window.update(cx,|_,w,cx|{w.refresh();w.draw(cx).clear();}).unwrap();
            let (hwnd,scale,width)=handle.update(cx,|ws,w,_|{
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                let RawWindowHandle::Win32(handle)=HasWindowHandle::window_handle(w).unwrap().as_raw() else{unreachable!()};
                assert!(ws.minimap_cache_bytes()>0);
                let bounds=ws.editor_bounds[0].get().expect("editor bounds");
                let idx=ws.active_tab_idx.unwrap();
                let top=f32::from(bounds.origin.y);
                let height=f32::from(bounds.size.height);
                ws.scroll_minimap(idx,false,top+height*0.75,None);
                let crate::OpenDocumentKind::Code(ed)=&ws.open_tabs[idx].kind else{unreachable!()};
                let first=ed.viewport.scroll_offset_y;
                assert!(first>0.);
                ws.scroll_minimap(idx,false,top+height*0.45,ws.minimap_drag.map(|v|v.2));
                let crate::OpenDocumentKind::Code(ed)=&ws.open_tabs[idx].kind else{unreachable!()};
                assert!(ed.viewport.scroll_offset_y<first);
                (handle.hwnd.get(),w.scale_factor(),f32::from(w.viewport_size().width))
            }).unwrap();
            eprintln!("Checked chat independence and minimap drag");
            cx.spawn(async move |cx| {
                use ::windows::Win32::{Foundation::{HWND,LPARAM,WPARAM},UI::WindowsAndMessaging::{SendMessageW,WM_MOUSEMOVE,WM_NCHITTEST,HTCAPTION}};
                let check=|x:f32| {
                    let packed=LPARAM((((19.*scale) as isize)<<16) | (x*scale) as isize);
                    let hwnd=HWND(hwnd as *mut std::ffi::c_void);
                    // SAFETY: send only to this hidden test window. No OS cursor or desktop input is changed.
                    unsafe {
                        SendMessageW(hwnd,WM_MOUSEMOVE,Some(WPARAM(0)),Some(packed));
                        SendMessageW(hwnd,WM_NCHITTEST,Some(WPARAM(0)),Some(packed)).0
                    }
                };
                let hit=check(width-320.);
                let control=check(50.);
                eprintln!("GPUI native caption {hit}, project control {control}");
                if hit==HTCAPTION as isize && control!=hit {result.set(SECTIONS.len()+1);}
                let _=cx.update(|app|app.quit());
            }).detach();
        });
        assert_eq!(done.get(), SECTIONS.len()+1);
    }

    #[test]
    fn only_current_process_and_descendants_are_counted() {
        let p = |pid, parent, name: &str, started| Process {
            pid,
            parent: Some(parent),
            name: name.into(),
            started,
            memory: 100,
            ..Default::default()
        };
        let list = [
            p(1, 0, "nakroth.exe", 3),
            p(2, 1, "node.exe", 4),
            p(3, 2, "msedgewebview2.exe", 5),
            p(4, 1, "cmd.exe", 6),
            p(5, 4, "node.exe", 7),
            p(6, 0, "node.exe", 8),
            p(7, 1, "node.exe", 2),
        ];
        assert_eq!(
            breakdown(&descendants(1, list.to_vec())),
            [(100, 1), (100, 1), (200, 2), (100, 1)]
        );
    }
    #[test]
    fn history_expires_and_keeps_a_bounded_hour() {
        let mut monitor = Monitor::default();
        let now = Instant::now();
        for i in 0..4000 {
            monitor.accept(Reading {
                at: now + Duration::from_secs(i),
                groups: [(1, 1); 4],
                physical: 100,
                used: 80,
                available: 20,
                processes: vec![],
                gpu: None,
                vram: None,
                shared_gpu: None,
                renderer: None,
                last_crash: None,
                fps: None,
            });
        }
        assert_eq!(monitor.history.len(), 3601);
        assert_eq!(monitor.history[0].values[0], Some(4.0));
        assert!(monitor.history[0].values[1].is_none());
    }
}
