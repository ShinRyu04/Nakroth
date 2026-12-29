use super::*;
use theme_core::NakrothTheme;
use ui::{h_flex, v_flex};

const METRICS: [&str; 5] = ["Working set", "CPU", "GPU", "Redraws", "VRAM"];
const RANGES: [(&str, u64); 4] = [("1m", 60), ("5m", 300), ("15m", 900), ("1h", 3600)];

pub(super) fn label(t: &NakrothTheme, s: impl Into<String>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(t.text_secondary)
        .child(s.into())
}
pub(super) fn heading(t: &NakrothTheme, s: impl Into<String>) -> Div {
    div()
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_primary)
        .child(s.into())
}
pub(super) fn button(t: &NakrothTheme, s: impl Into<String>, active: bool) -> Div {
    let hover = t.bg_elevated;
    h_flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(28.))
        .px(px(10.))
        .cursor_pointer()
        .rounded(px(4.))
        .border_1()
        .border_color(if active { t.border_focus } else { t.border_subtle })
        .bg(if active { t.bg_elevated } else { t.bg_panel })
        .hover(move |d| d.bg(hover))
        .text_color(t.text_primary)
        .text_size(px(12.))
        .child(s.into())
}
pub(super) fn section(t: &NakrothTheme, title: &str) -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .p(px(16.))
        .gap(px(10.))
        .rounded(px(6.))
        .border_1()
        .border_color(t.border_hairline)
        .bg(t.bg_panel)
        .child(heading(t, title))
}
pub(super) fn duration(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
}
pub(super) fn bytes(n: Option<u64>) -> String {
    n.map(memory).unwrap_or_else(|| "—".into())
}
pub(super) fn value(index: usize, v: Option<f64>) -> String {
    match v {
        Some(n) if index == 0 || index == 4 => memory(n as u64),
        Some(n) if index == 3 => format!("{n:.0} FPS"),
        Some(n) => format!("{n:.1}%"),
        None => "—".into(),
    }
}
pub(super) fn row(t: &NakrothTheme, key: impl Into<String>, val: impl Into<String>) -> Div {
    h_flex()
        .w_full()
        .min_h(px(24.))
        .items_center()
        .justify_between()
        .gap(px(10.))
        .child(label(t, key).min_w_0().flex_1().truncate())
        .child(
            div()
                .max_w(gpui::relative(0.7))
                .truncate()
                .text_size(px(12.))
                .text_color(t.text_primary)
                .child(val.into()),
        )
}
fn accent(t: &NakrothTheme, i: usize) -> Rgba {
    [
        t.accent_secondary,
        t.accent_emerald,
        t.syntax.property,
        t.accent_primary,
        t.syntax.function,
    ][i]
}

impl Monitor {
    fn plot_values(&self) -> (Vec<(f32, f32)>, Option<f64>, Option<f64>, Option<(u64, f64)>) {
        let Some(latest) = self.history.back() else {
            return (vec![], None, None, None);
        };
        let span = RANGES[self.range].1 as f32;
        let mut data = vec![];
        let mut previous: Option<Instant> = None;
        let mut nearest = None;
        let mut distance = f32::MAX;
        for s in &self.history {
            let age = latest.at.saturating_duration_since(s.at).as_secs_f32();
            if age > span {
                continue;
            }
            let x = 1. - age / span;
            let Some(v) = s.values[self.metric] else { continue };
            let gap_seconds = previous.map_or(0., |last| s.at.saturating_duration_since(last).as_secs_f32());
            if gap_seconds > 5. {
                data.push((x, f64::NAN));
            }
            previous = Some(s.at);
            if let Some(cursor) = self.hover {
                if (cursor - x).abs() < distance {
                    distance = (cursor - x).abs();
                    nearest = Some((age.round() as u64, v));
                }
            }
            data.push((x, v));
        }
        let min = data.iter().map(|p| p.1).reduce(f64::min);
        let max = data.iter().map(|p| p.1).reduce(f64::max);
        let low = min.unwrap_or_default();
        let high = max.unwrap_or_default();
        let pad = ((high - low) * 0.15).max(if self.metric == 0 || self.metric == 4 {
            MIB as f64
        } else {
            1.
        });
        let bottom = (low - pad).max(0.);
        let ceiling = high + pad;
        let points = data
            .into_iter()
            .map(|(x, y)| (x, ((y - bottom) / (ceiling - bottom)) as f32))
            .collect();
        (points, min, max, nearest.filter(|_| distance * span <= 4.))
    }
}

impl NakrothRootWindow {
    pub(crate) fn render_performance(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let m = &self.performance;
        let compact = self.last_viewport_w < 1120.;
        let pad = if compact { 12. } else { 22. };
        let header = h_flex()
            .h(px(50.))
            .flex_shrink_0()
            .w_full()
            .px(px(pad))
            .items_center()
            .gap(px(8.))
            .border_b_1()
            .border_color(t.border_hairline)
            .bg(t.bg_panel)
            .child(heading(t, "Performance Monitor"))
            .child(div().size(px(7.)).rounded(px(4.)).bg(if m.paused {
                t.text_secondary
            } else {
                t.accent_emerald
            }))
            .child(label(
                t,
                if m.paused {
                    "Paused"
                } else if m.economy {
                    "Live · 3s"
                } else {
                    "Live · 1s"
                },
            ))
            .child(div().flex_1())
            .child(
                button(
                    t,
                    if self.frame_hud.visible {
                        "Hide FPS HUD"
                    } else {
                        "Show FPS HUD"
                    },
                    self.frame_hud.visible,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|ws, _, _, cx| {
                        ws.frame_hud.visible = !ws.frame_hud.visible;
                        ws.performance.hud_drag = None;
                        cx.notify();
                    }),
                ),
            )
            .child(
                button(t, if m.paused { "Resume" } else { "Pause" }, false).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|ws, _, _, cx| {
                        ws.performance.toggle_pause();
                        cx.notify();
                    }),
                ),
            )
            .child(button(t, "Refresh", false).on_mouse_down(
                MouseButton::Left,
                cx.listener(|ws, _, _, cx| {
                    ws.performance.request();
                    cx.notify();
                }),
            ))
            .child(button(t, "Export JSON", false).on_mouse_down(
                MouseButton::Left,
                cx.listener(|ws, _, _, cx| {
                    ws.export_metrics();
                    cx.notify();
                }),
            ))
            .child(button(t, "Close  Esc", false).on_mouse_down(
                MouseButton::Left,
                cx.listener(|ws, _, _, cx| {
                    ws.standalone_page = StandalonePage::None;
                    cx.notify();
                }),
            ));
        let page = v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg_editor)
            .child(header);
        let mut nav = v_flex()
            .id("monitor-nav")
            .w(px(if compact { 144. } else { 184. }))
            .flex_shrink_0()
            .h_full()
            .overflow_y_scroll()
            .bg(t.bg_panel)
            .border_r_1()
            .border_color(t.border_hairline)
            .p(px(8.))
            .gap(px(3.));
        for (i, &title) in SECTIONS.iter().enumerate() {
            if let Some(group) = match i {
                0 => Some("System"),
                3 => Some("Workspace"),
                9 => Some("Maintenance"),
                _ => None,
            } {
                nav = nav.child(
                    label(t, group)
                        .pl(px(11.))
                        .pt(px(12.))
                        .pb(px(5.))
                        .text_size(px(11.)),
                );
            }
            let active = i == m.section;
            nav = nav.child(
                h_flex()
                    .w_full()
                    .h(px(32.))
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .gap(px(9.))
                    .items_center()
                    .cursor_pointer()
                    .bg(if active { t.bg_elevated } else { t.bg_panel })
                    .hover(|v| v.bg(t.bg_elevated))
                    .child(div().w(px(2.)).h(px(18.)).bg(if active {
                        t.accent_secondary
                    } else {
                        t.bg_panel
                    }))
                    .child(label(t, title).text_color(if active { t.text_primary } else { t.text_secondary }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |ws, _, _, cx| {
                            let m = &mut ws.performance;
                            m.section = i;
                            m.searching = false;
                            m.hover = None;
                            cx.notify();
                        }),
                    ),
            );
        }
        nav = nav.child(div().flex_1()).child(
            label(t, "HUD   Ctrl+Shift+F12")
                .px(px(6.))
                .py(px(10.))
                .text_size(px(11.)),
        );
        let mut body = v_flex()
            .id(("monitor-body", m.section))
            .overflow_y_scroll()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(pad))
            .gap(px(16.));
        if let Some(r) = m.current.as_ref().filter(|r| !r.processes.is_empty()) {
            let uptime = duration(r.processes[0].uptime);
            let title = SECTIONS.get(m.section).copied().unwrap_or("Optimization");
            body = body.child(
                h_flex()
                    .w_full()
                    .flex_shrink_0()
                    .justify_between()
                    .items_center()
                    .child(heading(t, title).text_size(px(20.)))
                    .child(label(
                        t,
                        format!("{} processes   ·   Uptime {uptime}", r.processes.len()),
                    )),
            );
            if matches!(m.section, 0 | 1 | 6) {
                let readings = r.sample().values;
                let mut cards = h_flex()
                    .w_full()
                    .gap(px(if compact { 5. } else { 10. }))
                    .flex_shrink_0();
                for (i, &name) in METRICS.iter().enumerate() {
                    let col = accent(t, i);
                    let reading = if i == 3 && readings[i].is_none() {
                        "Idle".into()
                    } else {
                        value(i, readings[i])
                    };
                    let vals: Vec<_> = m
                        .history
                        .iter()
                        .rev()
                        .take(45)
                        .rev()
                        .filter_map(|v| v.values[i])
                        .collect();
                    let bottom = vals.iter().copied().reduce(f64::min).unwrap_or_default();
                    let spread =
                        (vals.iter().copied().reduce(f64::max).unwrap_or_default() - bottom).max(0.001);
                    let spark = vals
                        .into_iter()
                        .enumerate()
                        .map(|(k, v)| (k as f32 / 44., 0.12 + 0.76 * ((v - bottom) / spread) as f32))
                        .collect();
                    cards = cards.child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap(px(4.))
                            .rounded(px(5.))
                            .p(px(if compact { 8. } else { 12. }))
                            .bg(t.bg_panel)
                            .border_1()
                            .border_color(if m.metric == i { col } else { t.border_hairline })
                            .cursor_pointer()
                            .hover(|v| v.bg(t.bg_elevated))
                            .child(label(t, name))
                            .child(
                                heading(t, reading)
                                    .text_size(px(if compact { 16. } else { 22. }))
                                    .truncate(),
                            )
                            .child(plot(spark, col, t.bg_panel, 28.))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |ws, _, _, cx| {
                                    ws.performance.metric = i;
                                    ws.performance.hover = None;
                                    cx.notify();
                                }),
                            ),
                    );
                }
                body = body.child(cards).child(self.history_chart(cx));
            }
            body = body.child(self.monitor_details(r, cx));
        } else {
            body = body.child(label(
                t,
                if m.pending.is_some() {
                    "Reading system counters…"
                } else {
                    "No sample available. Use Refresh to retry."
                },
            ));
        }
        page.child(h_flex().flex_1().w_full().min_h_0().child(nav).child(body))
    }

    fn history_chart(&self, cx: &mut Context<Self>) -> Div {
        let m = &self.performance;
        let t = &self.theme;
        let (points, min, max, hover) = m.plot_values();
        let mut controls = h_flex()
            .gap(px(6.))
            .items_center()
            .w_full()
            .child(heading(t, METRICS[m.metric]))
            .child(label(
                t,
                if m.metric == 2 {
                    "Busiest engine"
                } else if m.metric == 3 {
                    "Editor"
                } else {
                    "Process tree"
                },
            ))
            .child(div().flex_1());
        for (i, &(name, _)) in RANGES.iter().enumerate() {
            controls = controls.child(button(t, name, m.range == i).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |ws, _, _, cx| {
                    ws.performance.range = i;
                    ws.performance.hover = None;
                    cx.notify();
                }),
            ));
        }
        let slot = m.chart_bounds.clone();
        let h = (self.last_viewport_h * 0.22).clamp(116., 260.);
        let mut graph = div()
            .id("resources-chart")
            .relative()
            .h(px(h))
            .w_full()
            .flex_shrink_0()
            .child(
                canvas(|_, _, _| (), move |b, (), _, _| slot.set(Some(b)))
                    .absolute()
                    .inset_0(),
            )
            .on_mouse_move(cx.listener(|ws, e: &gpui::MouseMoveEvent, _, cx| {
                let m = &mut ws.performance;
                if let Some(b) = m.chart_bounds.get() {
                    let x = f32::from(e.position.x - b.origin.x) / f32::from(b.size.width).max(1.);
                    m.hover = Some(x.clamp(0., 1.));
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|ws, inside: &bool, _, cx| {
                if !inside {
                    ws.performance.hover = None;
                    cx.notify();
                }
            }));
        if points.is_empty() {
            graph = graph.child(label(t, "No readings available for this interval").mt(px(24.)));
        } else {
            graph = graph.child(plot(points, accent(t, m.metric), t.border_hairline, h));
        }
        if let (Some(x), Some((age, v))) = (m.hover, hover) {
            let time = chrono::Local::now()
                - chrono::Duration::seconds(
                    age as i64 + m.history.back().map_or(0, |s| s.at.elapsed().as_secs() as i64),
                );
            graph = graph
                .child(
                    div()
                        .absolute()
                        .left(gpui::relative(x))
                        .w(px(1.))
                        .h_full()
                        .bg(t.text_secondary),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(6.))
                        .left(gpui::relative(x.min(0.62)))
                        .bg(t.bg_popover)
                        .border_1()
                        .border_color(t.border_subtle)
                        .rounded(px(4.))
                        .p(px(7.))
                        .text_size(px(12.))
                        .child(format!(
                            "{}   ·   {}",
                            value(m.metric, Some(v)),
                            time.format("%H:%M:%S")
                        )),
                );
        }
        v_flex()
            .flex_shrink_0()
            .w_full()
            .gap(px(10.))
            .child(controls)
            .child(graph)
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .child(label(t, format!("{} ago", RANGES[m.range].0)))
                    .child(label(
                        t,
                        format!("Min {}    Peak {}", value(m.metric, min), value(m.metric, max)),
                    ))
                    .child(label(t, if m.paused { "Paused" } else { "Now" })),
            )
    }
}
