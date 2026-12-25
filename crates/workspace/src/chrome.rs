use crate::panels::LeftRailActivity;
use crate::settings_and_viewers::blend_tint;
use crate::NakrothRootWindow;
use gpui::{div, prelude::*, px, svg, Context, Div, MouseButton, Rgba, WindowControlArea};
use theme_core::WorkspaceMode;
use ui::h_flex;

// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/workbench/title_bar_style.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
use gpui::{AnyWindowHandle, DispatchPhase, MouseMoveEvent, MouseUpEvent, Pixels, Point};
use std::cell::Cell;
use std::rc::Rc;

pub(super) type TitleBarPress = Rc<Cell<Option<(AnyWindowHandle, Point<Pixels>)>>>;

fn exceeds_threshold(dx: Pixels, dy: Pixels) -> bool {
    dx.abs() > px(8.) || dy.abs() > px(8.)
}

fn drag_region(bar: Div, press: &TitleBarPress) -> Div {
    let tracked = press.clone();
    let tracker = gpui::canvas(|_, _, _| (), move |_, _, window, _| {
        let released = tracked.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _| {
            let Some((pressed_in, origin)) = tracked.get().filter(|_| phase == DispatchPhase::Capture) else { return };
            if pressed_in != window.window_handle() {
                return;
            }
            if event.pressed_button != Some(MouseButton::Left) {
                return tracked.set(None);
            }
            let delta = event.position - origin;
            if exceeds_threshold(delta.x, delta.y) {
                tracked.set(None);
                #[cfg(windows)]
                if begin_caption_drag(window) { return; }
                window.start_window_move();
            }
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, _| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                released.set(None);
            }
        });
    });
    let press = press.clone();
    bar.child(tracker.absolute().size_0()).on_mouse_down(MouseButton::Left, move |event, window, _| match event.click_count {
        2 => {
            press.set(None);
            toggle_zoom(window);
        }
        _ => press.set(Some((window.window_handle(), event.position))),
    })
}

#[cfg(test)]
#[test]
fn small_movements_preserve_double_click_before_drag() {
    assert!(!exceeds_threshold(px(0.), px(0.)));
    assert!(!exceeds_threshold(px(-8.), px(7.)));
    assert!(exceeds_threshold(px(-9.), px(0.)));
    assert!(exceeds_threshold(px(0.), px(9.)));
}

#[cfg(windows)]
fn caption_hwnd(window: &gpui::Window) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw() else { return None };
    Some(handle.hwnd.get() as *mut std::ffi::c_void)
}

#[cfg(windows)]
fn begin_caption_drag(window: &gpui::Window) -> bool {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn ReleaseCapture() -> i32;
        fn GetMessagePos() -> u32;
        fn PostMessageW(hwnd: *mut c_void, message: u32, wparam: usize, lparam: isize) -> i32;
    }
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_MOVE_CAPTION: usize = 0xf010 | 2;
    // SAFETY: this HWND belongs to the pressed window. Posting avoids
    // re-entering GPUI's window state while its mouse callback is still borrowed.
    unsafe {
        let Some(hwnd) = caption_hwnd(window) else { return false };
        ReleaseCapture();
        PostMessageW(hwnd, WM_SYSCOMMAND, SC_MOVE_CAPTION, GetMessagePos() as isize) != 0
    }
}

#[cfg(windows)]
fn restore_maximized_window(window: &gpui::Window) {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindowAsync(hwnd: *mut c_void, cmd_show: i32) -> i32;
    }
    // SAFETY: restore only this UI thread's active HWND, outside the GPUI event callback.
    unsafe {
        if let Some(hwnd) = caption_hwnd(window) { ShowWindowAsync(hwnd, 9); }
    }
}

fn toggle_zoom(window: &mut gpui::Window) {
    #[cfg(windows)]
    if window.is_maximized() {
        restore_maximized_window(window);
        return;
    }
    window.zoom_window();
}

/// Nakroth-inspired 38px Project-Color Tinted Frameless Topbar with crisp vector SVG icons,
/// clean segmented mode pill, middle drag spacer, and native Windows 11 caption controls.
pub fn render_topbar(
    ws: &NakrothRootWindow,
    is_maximized: bool,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let proj_palette = ws.project_palette();
    let is_neutral = !ws.project_color_custom && t.id == "dark-modern-neutral";
    let bar_bg = if is_neutral {
        t.bg_panel
    } else {
        blend_tint(t.bg_void, proj_palette.primary, 0.20)
    };
    let pill_bg = if is_neutral {
        t.bg_void
    } else {
        blend_tint(t.bg_void, proj_palette.primary, 0.12)
    };
    let active_pill_bg = if is_neutral {
        t.bg_elevated
    } else {
        blend_tint(t.bg_elevated, proj_palette.primary, 0.34)
    };
    let hover_bg = if is_neutral {
        t.bg_popover
    } else {
        blend_tint(t.bg_elevated, proj_palette.primary, 0.28)
    };
    let border_tinted = if is_neutral {
        t.border_hairline
    } else {
        blend_tint(t.border_hairline, proj_palette.primary, 0.25)
    };

    let mode = ws.mode;
    let unread_inbox = ws.inbox.items.iter().filter(|i| !i.read).count();

    let mode_btn = |target: WorkspaceMode, label: String, cx: &mut Context<NakrothRootWindow>| {
        let active = !ws.settings_open
            && ws.standalone_page == crate::StandalonePage::None
            && mode == target;
        let bg = if active {
            active_pill_bg
        } else {
            Rgba { a: 0.0, ..bar_bg }
        };
        let text_col = if active {
            t.text_primary
        } else {
            t.text_secondary
        };
        h_flex()
            .flex_shrink_0()
            .px(px(12.0))
            .h(px(26.0))
            .rounded(px(5.0))
            .bg(bg)
            .text_size(px(12.5))
            .text_color(text_col)
            .occlude().cursor_pointer()
            .hover(|s| s.bg(hover_bg).text_color(t.text_primary))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    cx.stop_propagation();
                    this.switch_workspace_mode(target);
                    cx.notify();
                }),
            )
            .child(label)
    };

    let dock_btn =
        |icon_path: &'static str, active: bool, action_id: u8, cx: &mut Context<NakrothRootWindow>| {
            let col = if active {
                t.text_primary
            } else {
                t.text_secondary
            };
            h_flex()
                .flex_shrink_0()
                .w(px(30.0))
                .h(px(26.0))
                .justify_center()
                .items_center()
                .rounded(px(5.0))
                .bg(if active {
                    active_pill_bg
                } else {
                    Rgba { a: 0.0, ..bar_bg }
                })
                .occlude().cursor_pointer()
                .hover(|s| s.bg(hover_bg))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        match action_id {
                            0 => this.docks.left_visible = !this.docks.left_visible,
                            1 => this.docks.bottom_visible = !this.docks.bottom_visible,
                            2 => this.docks.right_visible = !this.docks.right_visible,
                            _ => {}
                        }
                        this.persist_docks();
                        cx.notify();
                    }),
                )
                .child(svg().path(icon_path).size(px(15.0)).text_color(col))
        };

    let mut bell_btn = h_flex()
        .flex_shrink_0()
        .w(px(30.0))
        .h(px(26.0))
        .justify_center()
        .items_center()
        .rounded(px(5.0))
        .bg(if ws.notification_popover_open {
            active_pill_bg
        } else {
            Rgba { a: 0.0, ..bar_bg }
        })
        .occlude().cursor_pointer()
        .hover(|s| s.bg(hover_bg))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.notification_popover_open = !this.notification_popover_open;
                this.project_menu_open = false;
                this.rail_plus_menu_open = false;
                this.composer_popup = None;
                cx.notify();
            }),
        )
        .child(
            svg()
                .path(if ws.inbox.do_not_disturb {
                    "fluxicon/bell-off.svg"
                } else {
                    "fluxicon/bell.svg"
                })
                .size(px(15.0))
                .text_color(if unread_inbox > 0 || ws.notification_popover_open {
                    t.text_primary
                } else {
                    t.text_secondary
                }),
        );
    if unread_inbox > 0 {
        bell_btn = bell_btn.child(
            div()
                .ml(px(2.0))
                .w(px(6.0))
                .h(px(6.0))
                .rounded(px(3.0))
                .bg(t.accent_secondary),
        );
    }

    h_flex()
        .h(px(38.0))
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .overflow_hidden()
        .bg(bar_bg)
        .border_b_1()
        .border_color(border_tinted)
        .window_control_area(WindowControlArea::Drag)
        .child(
            // Left cluster: Project Selector + Clean Segmented Mode Pill + Git Branch
            h_flex()
                .pl(px(8.0))
                .gap(px(8.0))
                .min_w_0()
                .overflow_hidden()
                .items_center()
                .child(
                    h_flex()
                        .h(px(26.0))
                        .px(px(10.0))
                        .gap(px(7.0))
                        .rounded(px(6.0))
                        .bg(pill_bg)
                        .border_1()
                        .border_color(border_tinted)
                        .occlude().cursor_pointer()
                        .hover(|s| s.bg(hover_bg))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.project_menu_open = !this.project_menu_open;
                                if this.project_menu_open {
                                    this.project_switcher_query.clear();
                                    this.input_target = crate::InputTarget::ProjectSwitcherSearch;
                                }
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .w(px(7.0))
                                .h(px(7.0))
                                .rounded(px(4.0))
                                .flex_shrink_0()
                                .bg(proj_palette.primary),
                        )
                        .child(
                            div()
                                .max_w(px(140.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(ws.project_name.clone()),
                        )
                        .child(
                            svg()
                                .path("fluxicon/chevron-down.svg")
                                .size(px(12.0))
                                .flex_shrink_0()
                                .text_color(t.text_secondary),
                        ),
                )
                .child(
                    // Clean segmented 4-mode pill [Editor | Fleet | Chat | Creator]
                    h_flex()
                        .flex_shrink_0()
                        .p(px(2.0))
                        .gap(px(2.0))
                        .rounded(px(6.0))
                        .bg(pill_bg)
                        .border_1()
                        .border_color(border_tinted)
                        .child(mode_btn(WorkspaceMode::Editor, i18n::t("mode.editor"), cx))
                        .child(mode_btn(WorkspaceMode::Fleet, i18n::t("mode.fleet"), cx))
                        .child(mode_btn(WorkspaceMode::Chat, i18n::t("mode.chat"), cx))
                        .child(mode_btn(WorkspaceMode::Creator, i18n::t("mode.creator"), cx)),
                )
                .child(
                    h_flex()
                        .h(px(26.0))
                        .px(px(8.0))
                        .gap(px(5.0))
                        .min_w_0()
                        .overflow_hidden()
                        .rounded(px(5.0))
                        .occlude().cursor_pointer()
                        .hover(|s| s.bg(hover_bg))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.settings_open = false;
                                this.standalone_page = crate::StandalonePage::None;
                                this.docks.active_activity = LeftRailActivity::SourceControl;
                                this.docks.left_visible = true;
                                this.mode = WorkspaceMode::Editor;
                                this.refresh_git_state();
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/git-branch.svg")
                                .size(px(13.0))
                                .flex_shrink_0()
                                .text_color(t.text_secondary),
                        )
                        .child(
                            div()
                                .max_w(px(210.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(12.0))
                                .text_color(t.text_secondary)
                                .child(ws.git_branch.clone()),
                        ),
                ),
        )
        .child(
            drag_region(div().flex_1().min_w(px(88.0)).h_full()
                .window_control_area(WindowControlArea::Drag), &ws.title_bar_press),
        )
        .child(
            // Right cluster: Optional Update Pill, Notification Bell, 3 Dock Toggles, Search, Windows 11 Controls
            h_flex()
                .h_full()
                .flex_shrink_0()
                .gap(px(4.0))
                .items_center()
                .when_some(ws.available_update.clone(), |el, _upd| {
                    el.child(
                        h_flex()
                            .id("topbar-update-pill")
                            .h(px(24.0))
                            .px(px(9.0))
                            .mr(px(4.0))
                            .gap(px(5.0))
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(Rgba {
                                a: 0.65,
                                ..t.accent_primary
                            })
                            .hover(|s| s.bg(t.bg_popover))
                            .occlude().cursor_pointer()
                            .items_center()
                            .on_hover(cx.listener(|this, hovered: &bool, _win, cx| {
                                if this.update_pill_hovered != *hovered {
                                    this.update_pill_hovered = *hovered;
                                    cx.notify();
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.update_pill_hovered = false;
                                    this.open_update_center();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(t.accent_primary)
                                    .child("↓"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(t.text_primary)
                                    .child(i18n::tr("Update")),
                            ),
                    )
                })
                .when(ws.settings.dev_mode, |el| {
                    let dev_building = ws.dev_runtime.build_in_progress;
                    let dev_ready = ws.dev_runtime.pending_swap_binary.is_some();
                    let dot_col = if dev_building {
                        t.accent_secondary
                    } else {
                        t.accent_emerald
                    };
                    let lbl = if dev_building {
                        "DEV · Building…"
                    } else if dev_ready {
                        "DEV · Swap ↻"
                    } else {
                        "DEV"
                    };
                    el.child(
                        h_flex()
                            .flex_shrink_0()
                            .h(px(24.0))
                            .px(px(8.0))
                            .gap(px(5.0))
                            .rounded(px(5.0))
                            .bg(if ws.dev_runtime.popover_open {
                                active_pill_bg
                            } else if dev_ready {
                                Rgba { a: 0.16, ..t.accent_emerald }
                            } else {
                                pill_bg
                            })
                            .border_1()
                            .border_color(if dev_ready {
                                t.accent_emerald
                            } else {
                                border_tinted
                            })
                            .items_center()
                            .occlude().cursor_pointer()
                            .hover(|s| s.bg(hover_bg))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.dev_runtime.popover_open = !this.dev_runtime.popover_open;
                                    this.notification_popover_open = false;
                                    this.project_menu_open = false;
                                    cx.notify();
                                }),
                            )
                            .child(div().size(px(6.0)).rounded(px(3.0)).bg(dot_col))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child(lbl),
                            ),
                    )
                })
                .child(bell_btn)
                .when(ws.mode == WorkspaceMode::Editor, |el| {
                    el.child(dock_btn("fluxicon/panel-left.svg", ws.docks.left_visible, 0, cx))
                        .child(dock_btn("fluxicon/panel-bottom.svg", ws.docks.bottom_visible, 1, cx))
                        .child(dock_btn("fluxicon/panel-right.svg", ws.docks.right_visible, 2, cx))
                })
                .when(ws.mode == WorkspaceMode::Fleet, |el| {
                    el.child(dock_btn("fluxicon/panel-left.svg", ws.docks.left_visible, 0, cx))
                })
                .child(
                    // 5/5: Quick Search / Command Palette (ref-topbar-dock-toggles.png)
                    h_flex()
                        .w(px(30.0))
                        .h(px(26.0))
                        .flex_shrink_0()
                        .justify_center()
                        .items_center()
                        .rounded(px(5.0))
                        .occlude().cursor_pointer()
                        .hover(|s| s.bg(hover_bg))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.open_command_palette(">");
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/search.svg")
                                .size(px(15.0))
                                .text_color(t.text_secondary),
                        ),
                )
                .child(
                    // Native Windows 11 Caption Controls (46x38px standard Fluent geometry)
                    h_flex()
                        .ml(px(4.0))
                        .h_full()
                        .flex_shrink_0()
                        .child(
                            h_flex()
                                .w(px(46.0))
                                .h_full()
                                .flex_shrink_0()
                                .justify_center()
                                .items_center()
                                .occlude().cursor_pointer()
                                .hover(|s| s.bg(hover_bg))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|_this, _ev, window, cx| {
                                        cx.stop_propagation();
                                        window.minimize_window();
                                    }),
                                )
                                .child(
                                    svg()
                                        .path("fluxicon/win-minimize.svg")
                                        .size(px(14.0))
                                        .text_color(t.text_primary),
                                ),
                        )
                        .child(
                            h_flex()
                                .w(px(46.0))
                                .h_full()
                                .flex_shrink_0()
                                .justify_center()
                                .items_center()
                                .occlude().cursor_pointer()
                                .hover(|s| s.bg(hover_bg))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|_this, _ev, window, cx| {
                                        cx.stop_propagation();
                                        toggle_zoom(window);
                                        window.refresh();
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    svg()
                                        .path(if is_maximized {
                                            "fluxicon/win-restore.svg"
                                        } else {
                                            "fluxicon/win-maximize.svg"
                                        })
                                        .size(px(14.0))
                                        .text_color(t.text_primary),
                                ),
                        )
                        .child(
                            h_flex()
                                .w(px(46.0))
                                .h_full()
                                .flex_shrink_0()
                                .justify_center()
                                .items_center()
                                .occlude().cursor_pointer()
                                .hover(|s| s.bg(t.accent_button))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, window, cx| {
                                        cx.stop_propagation();
                                        if this.needs_close_confirmation() {
                                            this.confirm_close_modal_open = true;
                                            cx.notify();
                                            return;
                                        }
                                        this.on_clean_exit();
                                        window.remove_window();
                                    }),
                                )
                                .child(
                                    svg()
                                        .path("fluxicon/win-close.svg")
                                        .size(px(14.0))
                                        .text_color(t.text_primary),
                                ),
                        ),
                ),
        )
}
