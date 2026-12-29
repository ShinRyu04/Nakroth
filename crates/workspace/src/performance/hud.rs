use super::*;

const WIDTH: f32 = 286.;
fn hud_origin(position: Option<(f32, f32)>, w: f32, h: f32, monitor: bool) -> (f32, f32) {
    let floor = if monitor { 100. } else { 46. };
    let (x, y) = position.unwrap_or((w - WIDTH - 16., floor));
    (
        x.clamp(2., (w - WIDTH - 4.).max(2.)),
        y.clamp(floor, (h - 104.).max(floor)),
    )
}

impl NakrothRootWindow {
    pub(crate) fn drag_fps_hud(&mut self, x: f32, y: f32, held: bool) -> bool {
        let Some((dx, dy)) = self.performance.hud_drag else {
            return false;
        };
        if !held || !self.frame_hud.visible {
            self.performance.hud_drag = None;
            return false;
        }
        self.performance.hud_position = Some(hud_origin(
            Some((x - dx, y - dy)),
            self.last_viewport_w,
            self.last_viewport_h,
            self.standalone_page == StandalonePage::Ram,
        ));
        true
    }

    pub(crate) fn performance_key(&mut self, ev: &gpui::KeyDownEvent) -> bool {
        let ks = &ev.keystroke;
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        if ctrl && ks.modifiers.shift && ks.key == "f12" {
            if !ev.is_held {
                self.frame_hud.visible = !self.frame_hud.visible;
                self.performance.hud_drag = None;
            }
            return true;
        }
        if self.standalone_page != StandalonePage::Ram
            || self.palette.open
            || self.settings_open
            || self.pending_delete.is_some()
            || !self.pending_tab_close.is_empty()
            || self.confirm_close_modal_open
        {
            return false;
        }
        let m = &mut self.performance;
        if m.searching && m.section == 2 {
            match ks.key.as_str() {
                "escape" | "enter" => m.searching = false,
                "backspace" => {
                    m.filter.pop();
                }
                "a" if ctrl => m.filter.clear(),
                _ if !ctrl && !ks.modifiers.alt => {
                    if let Some(c) = ks.key_char.as_deref() {
                        m.filter.extend(
                            c.chars()
                                .filter(|c| !c.is_control())
                                .take(64usize.saturating_sub(m.filter.chars().count())),
                        )
                    }
                }
                _ => {}
            }
            return true;
        }
        match ks.key.as_str() {
            "escape" => self.standalone_page = StandalonePage::None,
            "f" if ctrl => {
                m.section = 2;
                m.searching = true;
            }
            "space" if !ctrl => {
                if !ev.is_held {
                    m.toggle_pause();
                }
            }
            "left" | "right" if !ctrl => {
                m.section =
                    (m.section + if ks.key == "left" { SECTIONS.len() - 1 } else { 1 }) % SECTIONS.len();
                m.hover = None;
            }
            _ => return !ctrl && !ks.modifiers.alt,
        }
        true
    }

    pub(crate) fn render_fps_hud(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let (x, y) = hud_origin(
            self.performance.hud_position,
            self.last_viewport_w,
            self.last_viewport_h,
            self.standalone_page == StandalonePage::Ram,
        );
        let mut spark = h_flex().items_end().gap(px(2.)).h(px(18.)).overflow_hidden();
        for &ms in self.frame_hud.samples_ms.iter().rev().take(43).rev() {
            spark = spark.child(
                div()
                    .w(px(4.))
                    .h(px((ms / 20. * 18.).clamp(2., 18.)))
                    .bg(if ms > 16.7 {
                        t.accent_secondary
                    } else {
                        t.accent_emerald
                    }),
            );
        }
        v_flex()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(WIDTH))
            .px(px(12.))
            .py(px(7.))
            .gap(px(4.))
            .rounded(px(6.))
            .bg(t.bg_popover)
            .border_1()
            .border_color(t.border_subtle)
            .occlude()
            .cursor(gpui::CursorStyle::OpenHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |ws, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    ws.performance.hud_drag =
                        Some((f32::from(e.position.x) - x, f32::from(e.position.y) - y));
                }),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(px(8.))
                    .w_full()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.status.fps_label.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.))
                            .text_color(t.text_secondary)
                            .child(format!(
                                "p95 {:.1} ms   {}",
                                self.frame_hud.p95_ms(),
                                self.status.ram_label
                            )),
                    )
                    .child(
                        h_flex()
                            .size(px(24.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .justify_center()
                            .items_center()
                            .hover(|v| v.bg(t.bg_elevated))
                            .child("×")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|ws, _, _, cx| {
                                    cx.stop_propagation();
                                    ws.frame_hud.visible = false;
                                    ws.performance.hud_drag = None;
                                    cx.notify();
                                }),
                            ),
                    ),
            )
            .child(spark)
    }
}

#[test]
fn hud_cannot_cover_monitor_header_or_leave_window() {
    for pos in [None, Some((-200., 20.)), Some((2200., 1500.))] {
        let (x, y) = hud_origin(pos, 900., 560., true);
        assert!(x >= 0. && x + WIDTH <= 900. && y >= 100. && y + 92. <= 560.);
    }
}
