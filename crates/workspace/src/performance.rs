use crate::{NakrothRootWindow, StandalonePage, ram_label};
use gpui::{canvas, div, point, prelude::*, px, Context, Div, FontWeight, MouseButton, PathBuilder, Rgba};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use ui::{h_flex, v_flex};

const LABELS: [&str; 4] = ["Nakroth", "WebView2", "Node.js & Bun", "Other child processes"];
const MIB: u64 = 1024 * 1024;

#[derive(Default)]
pub(super) struct Monitor {
    current: Option<Reading>,
    history: VecDeque<(Instant, u64)>,
    pending: Option<mpsc::Receiver<Reading>>,
    last_request: Option<Instant>,
}

struct Process {
    pid: u32,
    parent: Option<u32>,
    started: u64,
    name: String,
    memory: u64,
}

struct Reading {
    at: Instant,
    groups: [(u64, usize); 4],
    available: u64,
    physical: u64,
    used: u64,
}

fn breakdown(root: u32, list: &[Process]) -> [(u64, usize); 4] {
    let mut children = HashMap::<u32, Vec<&Process>>::new();
    for p in list {
        if let Some(parent) = p.parent { children.entry(parent).or_default().push(p); }
    }
    let mut groups = [(0,0); 4];
    let mut visited = HashSet::new();
    let mut queue: Vec<_> = list.iter().filter(|p| p.pid == root).collect();
    while let Some(p) = queue.pop() {
        if !visited.insert(p.pid) { continue; }
        let kind = if p.pid == root { 0 } else {
            match p.name.trim_end_matches(".exe") {
                "msedgewebview2" | "webview2" => 1,
                "node" | "bun" => 2,
                _ => 3,
            }
        };
        groups[kind].0 += p.memory;
        groups[kind].1 += 1;
        if let Some(family) = children.get(&p.pid) {
            queue.extend(family.iter().copied().filter(|c| c.started >= p.started));
        }
    }
    groups
}

impl Reading {
    fn capture() -> Self {
        let mut sys = System::new();
        sys.refresh_memory();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new().with_memory());
        let list: Vec<_> = sys.processes().iter().map(|(pid, p)| Process {
            pid: pid.as_u32(), parent: p.parent().map(|id| id.as_u32()), started: p.start_time(),
            name: p.name().to_string_lossy().to_ascii_lowercase(), memory: p.memory(),
        }).collect();
        Self { at: Instant::now(), groups: breakdown(std::process::id(), &list),
            available: sys.available_memory(), physical: sys.total_memory(), used: sys.used_memory() }
    }

    fn total(&self) -> u64 { self.groups.iter().map(|g| g.0).sum() }
}

impl Monitor {
    pub(super) fn request(&mut self) {
        if self.pending.is_some() { return; }
        self.last_request = Some(Instant::now());
        let (tx, rx) = mpsc::sync_channel(1);
        if std::thread::Builder::new().name("nakroth-memory".into()).spawn(move || {
            let _ = tx.send(Reading::capture());
        }).is_ok() { self.pending = Some(rx); }
    }

    fn accept(&mut self, reading: Reading) {
        if self.history.back().is_some_and(|(t,_)| reading.at.duration_since(*t) > Duration::from_secs(3)) {
            self.history.clear();
        }
        while self.history.front().is_some_and(|(t,_)| reading.at.duration_since(*t) > Duration::from_secs(60)) || self.history.len() >= 61 {
            self.history.pop_front();
        }
        if reading.groups[0].1 > 0 { self.history.push_back((reading.at, reading.total())); }
        self.current = Some(reading);
    }
}

fn memory(bytes: u64) -> String {
    if bytes >= 1024 * MIB { format!("{:.2} GiB", bytes as f64 / (1024 * MIB) as f64) }
    else { format!("{:.1} MiB", bytes as f64 / MIB as f64) }
}

fn plot(points: Vec<(f32,f32)>, color: Rgba, grid: Rgba, height: f32) -> impl IntoElement {
    canvas(|_,_,_| (), move |bounds, (), window, _| {
        let w = f32::from(bounds.size.width) - 8.0;
        let h = f32::from(bounds.size.height) - 10.0;
        if w <= 0.0 || h <= 0.0 { return; }
        let xy = |x: f32, y: f32| point(bounds.origin.x + px(4.0+x*w), bounds.origin.y + px(5.0+(1.0-y)*h));
        let mut guides = PathBuilder::stroke(px(1.0));
        for n in 0..=4 {
            let y = n as f32 / 4.0;
            guides.move_to(xy(0.0,y)); guides.line_to(xy(1.0,y));
        }
        if let Ok(path) = guides.build() { window.paint_path(path, grid); }
        let Some(&(x,y)) = points.first() else { return };
        let mut line = PathBuilder::stroke(px(2.0));
        let mut area = PathBuilder::fill();
        area.move_to(xy(x,0.0)); area.line_to(xy(x,y));
        line.move_to(xy(x,y));
        for &(x,y) in points.iter().skip(1) {
            area.line_to(xy(x,y)); line.line_to(xy(x,y));
        }
        if let Some(&(x,y)) = points.last() {
            area.line_to(xy(x,0.0)); area.close();
            if points.len() > 1 {
                if let Ok(path) = area.build() { window.paint_path(path, Rgba { a:0.11, ..color }); }
                if let Ok(path) = line.build() { window.paint_path(path, color); }
            }
            let center = xy(x,y);
            window.paint_quad(gpui::fill(gpui::Bounds::new(center-point(px(3.0),px(3.0)),gpui::size(px(6.0),px(6.0))),color).corner_radii(px(3.0)));
        }
    }).w_full().h(px(height)).flex_shrink_0()
}

impl NakrothRootWindow {
    pub(super) fn poll_performance(&mut self) -> bool {
        let visible = self.standalone_page == StandalonePage::Ram && self.window_is_focused;
        let m = &mut self.performance;
        let mut changed = false;
        if let Some(rx) = &m.pending {
            match rx.try_recv() {
                Ok(sample) => {
                    m.pending = None;
                    self.status.ram_label = ram_label((sample.groups[0].1 != 0).then_some(sample.groups[0].0 / MIB));
                    m.accept(sample);
                    changed = visible;
                }
                Err(mpsc::TryRecvError::Disconnected) => m.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if visible && m.last_request.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) { m.request(); }
        changed
    }

    pub(super) fn render_performance(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let wide = self.last_viewport_w >= 1010.0;
        let narrow = self.last_viewport_w < 650.0;
        let colors = [t.accent_secondary, t.accent_emerald, self.project_palette().primary, t.text_secondary];
        let text = |s: String, size: f32| div().text_size(px(size)).text_color(t.text_secondary).child(s);
        let label = |s: &'static str| div().font_weight(FontWeight::MEDIUM).text_size(px(14.0)).text_color(t.text_primary).child(s);
        let number = |s: String, size: f32| div().text_color(t.text_primary).text_size(px(size)).font_weight(FontWeight::SEMIBOLD).child(s);
        let control = |title: &'static str| h_flex().cursor_pointer().rounded(px(4.0)).px(px(10.0)).h(px(28.0))
            .items_center().bg(t.bg_elevated).text_color(t.text_primary).text_size(px(12.0)).hover(|s| s.bg(t.bg_popover)).child(title);
        let header = h_flex().w_full().flex_shrink_0().items_center().justify_between().px(px(18.0)).py(px(10.0))
            .bg(t.bg_panel).border_b_1().border_color(t.border_hairline).child(label("RAM & Performance"))
            .child(h_flex().items_center().gap(px(8.0))
                .when(!narrow, |row| row.child(control(if self.frame_hud.visible { "Hide FPS HUD" } else { "Show FPS HUD" })
                    .on_mouse_down(MouseButton::Left,cx.listener(|ws,_,_,cx| { ws.frame_hud.visible = !ws.frame_hud.visible; cx.notify(); }))))
                .child(control("Refresh").on_mouse_down(MouseButton::Left,cx.listener(|ws,_,_,cx| { ws.performance.request(); cx.notify(); })))
                .child(control("Close (Esc)").on_mouse_down(MouseButton::Left,cx.listener(|ws,_,_,cx| { ws.standalone_page = StandalonePage::None; cx.notify(); }))));
        let page = v_flex().flex_1().min_w_0().min_h_0().h_full().bg(t.bg_editor).child(header);
        let Some(sample) = &self.performance.current else { return page.child(text("Reading process memory…".into(),14.0).p(px(24.0))) };
        if sample.groups[0].1 == 0 { return page.child(text("Process data unavailable. Refresh to retry.".into(),14.0).p(px(24.0))) }
        let total = sample.total();
        let history = &self.performance.history;
        let peak = history.iter().map(|(_,b)| *b).max().unwrap_or(total);
        let bottom = history.iter().map(|(_,b)| *b).min().unwrap_or(total);
        let pad = ((peak - bottom) / 4).max(8 * MIB);
        let low = bottom.saturating_sub(pad);
        let high = peak + pad;
        let span = history.front().map_or(0.0, |(t,_)| sample.at.duration_since(*t).as_secs_f32());
        let series = history.iter().map(|(time,bytes)| (1.0 - sample.at.duration_since(*time).as_secs_f32()/span.max(1.0),
            (bytes-low) as f32/(high-low) as f32)).collect();
        let mut memory_view = v_flex().min_w_0().gap(px(10.0))
            .child(label("Nakroth and child processes"))
            .child(h_flex().items_center().justify_between().child(number(memory(total),32.0))
                .child(text(format!("Peak  {}", memory(peak)),12.0)))
            .child(text(memory(high),11.0))
            .child(plot(series, colors[0], t.border_subtle, if wide { 184.0 } else { 126.0 }))
            .child(h_flex().justify_between().child(text(memory(low),11.0)).child(text(if history.len() == 1 { "First sample".into() } else { format!("Last {span:.0} seconds") },11.0)));
        let mut processes = v_flex().min_w_0().gap(px(12.0)).child(label("Memory by process"));
        let mut stacked = h_flex().h(px(10.0)).w_full().rounded(px(3.0)).overflow_hidden().bg(t.bg_elevated);
        let mut order = [0usize,1,2,3];
        order.sort_by_key(|&i| std::cmp::Reverse(sample.groups[i].0));
        for &i in &order {
            let ratio = sample.groups[i].0 as f32 / total.max(1) as f32;
            if ratio > 0.0 { stacked = stacked.child(div().h_full().w(gpui::relative(ratio)).bg(colors[i])); }
        }
        processes = processes.child(stacked);
        for i in order {
            let (bytes, count) = sample.groups[i];
            let ratio = bytes as f32 / total.max(1) as f32;
            let name = if count > 1 { format!("{} ({count})",LABELS[i]) } else { LABELS[i].into() };
            processes = processes.child(h_flex().items_center().gap(px(10.0)).py(px(7.0)).border_b_1().border_color(t.border_hairline)
                .child(div().size(px(8.0)).rounded(px(2.0)).bg(colors[i]))
                .child(div().flex_1().min_w_0().text_color(t.text_primary).text_size(px(13.0)).child(name))
                .child(number(if count==0 { "—".into() } else { memory(bytes) },13.0))
                .child(text(format!("{:.1}%",ratio*100.0),12.0).w(px(54.0)).text_right()));
        }
        processes = processes.child(text("Working sets can include shared memory. Task Manager may report a different total.".into(),12.0));
        let card = || v_flex().p(px(if narrow {14.0} else {22.0})).gap(px(12.0)).min_w_0().bg(t.bg_panel)
            .border_1().border_color(t.border_hairline).rounded(px(8.0));
        let pair = |left: Div, right: Div| if wide {
            div().flex().flex_row().w_full().gap(px(18.0)).child(card().flex_1().child(left)).child(card().w(gpui::relative(0.4)).child(right))
        } else { v_flex().gap(px(16.0)).child(card().child(left)).child(card().child(right)) };
        let used_ratio = (sample.used as f32 / sample.physical.max(1) as f32).clamp(0.0,1.0);
        let mut system = v_flex().gap(px(14.0)).child(label("System memory"))
            .child(h_flex().justify_between().items_center().child(number(format!("{:.1}% in use", used_ratio*100.0),21.0))
                .child(text(memory(sample.physical),13.0)))
            .child(div().h(px(9.0)).rounded(px(3.0)).overflow_hidden().bg(t.bg_elevated)
                .child(div().h_full().w(gpui::relative(used_ratio)).bg(t.accent_emerald)));
        for (name, value) in [("Used", sample.used),("Available", sample.available)] {
            system = system.child(h_flex().justify_between().child(text(name.into(),13.0)).child(number(memory(value),13.0)));
        }
        let frames = &self.frame_hud.samples_ms;
        let cap = frames.iter().copied().fold(16.7_f32,f32::max)*1.08;
        let intervals = frames.iter().enumerate().map(|(i,ms)| (i as f32 / frames.len().saturating_sub(1).max(1) as f32, *ms/cap)).collect();
        let redraw = v_flex().gap(px(10.0)).child(label("Editor redraws"))
            .child(h_flex().justify_between().items_center()
                .child(number(self.status.fps_label.clone(),21.0))
                .child(text(if frames.is_empty() { "Waiting for samples".into() } else { format!("p95 interval  {:.1} ms", self.frame_hud.p95_ms()) },13.0)))
            .child(plot(intervals, t.accent_emerald, t.border_subtle, 78.0))
            .child(text(format!("{} recent redraw intervals. Idle windows redraw less often.", frames.len()),12.0));
        memory_view = memory_view.child(text("Sampled every second while this view is active".into(),12.0));
        let body = v_flex().w_full().max_w(px(1360.0)).flex_shrink_0().gap(px(18.0))
            .p(px(if narrow { 12.0 } else { 28.0 }))
            .child(pair(memory_view,processes)).child(pair(redraw,system));
        page.child(v_flex().id("performance-scroll").flex_1().min_h_0().overflow_y_scroll().items_center().child(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_sample_includes_our_own_process() {
        let r = Reading::capture();
        assert_eq!(r.groups[0].1, 1);
        assert!(r.groups[0].0 > 0 && r.total() >= r.groups[0].0);
        assert!(r.physical > 0 && r.available <= r.physical);
    }

    #[test]
    fn only_current_process_and_descendants_are_counted() {
        let p = |pid,parent,name:&str,started| Process {pid,parent:Some(parent), name:name.into(), started, memory:100};
        let list = [p(1,0,"nakroth.exe",3), p(2,1,"node.exe",4), p(3,2,"msedgewebview2.exe",5),
            p(4,1,"cmd.exe",6), p(5,4,"node.exe",7), p(6,0,"node.exe",8), p(7,1,"node.exe",2)];
        assert_eq!(breakdown(1, &list), [(100,1),(100,1),(200,2),(100,1)]);
    }
    #[test]
    fn memory_history_expires_and_resets_after_inactivity() {
        let mut monitor = Monitor::default();
        let now = Instant::now();
        for i in (0..80).chain([90]) {
            monitor.accept(Reading {at:now+Duration::from_secs(i), groups:[(1,1);4], physical:100,used:80,available:20});
            if i==79 { assert_eq!(monitor.history.len(),61); }
        }
        assert_eq!(monitor.history.len(),1);
        assert_eq!(monitor.history[0].1,4);
    }
}
