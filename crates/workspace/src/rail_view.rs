use crate::crash::SettingsTab;
use crate::panels::LeftRailActivity;
use crate::NakrothRootWindow;
use gpui::{prelude::*, px, svg, Context, Div, MouseButton, Rgba};
use theme_core::WorkspaceMode;
use ui::{h_flex, v_flex};

/// Ultra-clean Necoder-style 44px Left Rail:
/// Top `[+]` Open Project/Folder button, bottom 12 crisp monochrome outline SVG icons
/// (active icon glows pure Crimson/Project color with zero noisy borders).
pub fn render_left_rail(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let proj_palette = ws.project_palette();

    let mut bottom_icons = v_flex()
        .id("left-rail-bottom-scroll")
        .mt_auto()
        .min_h_0()
        .overflow_y_scroll()
        .pb(px(10.0))
        .items_center()
        .gap(px(4.0));
    for &(act, tooltip, svg_path) in LeftRailActivity::all_bottom_icons() {
        let no_standalone = ws.standalone_page == crate::StandalonePage::None;
        let active = match act {
            LeftRailActivity::FleetJump => !ws.settings_open && no_standalone && ws.mode == WorkspaceMode::Fleet,
            LeftRailActivity::ChatJump => !ws.settings_open && no_standalone && ws.mode == WorkspaceMode::Chat,
            LeftRailActivity::TerminalToggle => !ws.settings_open && no_standalone && ws.docks.bottom_visible,
            LeftRailActivity::Settings => ws.settings_open,
            LeftRailActivity::Extensions => !ws.settings_open && ws.standalone_page == crate::StandalonePage::Extensions,
            LeftRailActivity::Analytics => !ws.settings_open && ws.standalone_page == crate::StandalonePage::Usage,
            _ => {
                !ws.settings_open
                    && no_standalone
                    && ws.mode == WorkspaceMode::Editor
                    && ws.docks.left_visible
                    && ws.docks.active_activity == act
            }
        };
        let col = if active {
            proj_palette.primary
        } else {
            t.text_secondary
        };
        let bg = if active {
            proj_palette.subtle_bg
        } else {
            Rgba { a: 0.0, ..t.bg_void }
        };
        let tip_label = if act == LeftRailActivity::Inbox && ws.mode == WorkspaceMode::Fleet {
            "Fleet sidebar (Tasks)"
        } else {
            tooltip
        };
        let btn = h_flex()
            .flex_shrink_0()
            .size(px(32.0))
            .justify_center()
            .items_center()
            .rounded(px(6.0))
            .bg(bg)
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_elevated))
            .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, cx| {
                let y: f32 = ev.position.y.into();
                let changed = match this.hovered_rail_tooltip {
                    Some((prev_lbl, prev_y)) => prev_lbl != tip_label || (prev_y - y).abs() > 14.0,
                    None => true,
                };
                if changed {
                    this.hovered_rail_tooltip = Some((tip_label, y));
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.hovered_rail_tooltip = None;
                    match act {
                        LeftRailActivity::FleetJump => {
                            this.settings_open = false;
                            this.standalone_page = crate::StandalonePage::None;
                            this.mode = WorkspaceMode::Fleet;
                        }
                        LeftRailActivity::ChatJump => {
                            this.settings_open = false;
                            this.standalone_page = crate::StandalonePage::None;
                            this.mode = WorkspaceMode::Chat;
                        }
                        LeftRailActivity::TerminalToggle => {
                            this.settings_open = false;
                            this.standalone_page = crate::StandalonePage::None;
                            this.docks.bottom_visible = !this.docks.bottom_visible;
                            this.persist_docks();
                        }
                        LeftRailActivity::Settings => {
                            this.standalone_page = crate::StandalonePage::None;
                            if this.settings_open {
                                this.settings_open = false;
                            } else {
                                this.refresh_agents_mcp_and_skills();
                                this.open_settings_tab(SettingsTab::General);
                            }
                        }
                        LeftRailActivity::Extensions => {
                            this.settings_open = false;
                            if this.standalone_page == crate::StandalonePage::Extensions {
                                this.standalone_page = crate::StandalonePage::None;
                            } else {
                                this.standalone_page = crate::StandalonePage::Extensions;
                                this.refresh_installed_extensions();
                                if this.marketplace_items.is_empty() && !this.ext_loading {
                                    this.fetch_marketplace_async(cx);
                                }
                            }
                        }
                        LeftRailActivity::Analytics => {
                            this.settings_open = false;
                            if this.standalone_page == crate::StandalonePage::Usage {
                                this.standalone_page = crate::StandalonePage::None;
                            } else {
                                this.standalone_page = crate::StandalonePage::Usage;
                                this.reload_usage_events();
                            }
                        }
                        other => {
                            let was_overlay = this.settings_open
                                || this.standalone_page != crate::StandalonePage::None;
                            this.settings_open = false;
                            this.standalone_page = crate::StandalonePage::None;
                            // In Fleet mode, the Inbox icon toggles the Fleet sidebar instead of kicking back to Editor!
                            if !was_overlay
                                && other == LeftRailActivity::Inbox
                                && this.mode == WorkspaceMode::Fleet
                            {
                                this.docks.left_visible = !this.docks.left_visible;
                            } else if !was_overlay
                                && this.mode == WorkspaceMode::Editor
                                && this.docks.left_visible
                                && this.docks.active_activity == other
                            {
                                this.docks.left_visible = false;
                            } else {
                                this.mode = WorkspaceMode::Editor;
                                this.docks.active_activity = other;
                                this.docks.left_visible = true;
                            }
                            if other == LeftRailActivity::SourceControl {
                                this.refresh_git_state();
                            } else if other == LeftRailActivity::Explorer {
                                let _ = this.explorer.refresh();
                            } else if other == LeftRailActivity::Inbox {
                                this.refresh_synced_sessions();
                            } else if other == LeftRailActivity::RemoteVps {
                                this.refresh_ssh_hosts();
                            }
                            this.persist_docks();
                        }
                    }
                    cx.notify();
                }),
            )
            .child(svg().path(svg_path).size(px(17.0)).text_color(col));

        bottom_icons = bottom_icons.child(btn);
    }

    // Top project monogram switcher badges (generous Necoder spacing between badges and [+])
    let mut top_projects = v_flex().items_center().gap(px(12.0));
    for (p_idx, proj) in ws.recent_projects.iter().take(6).enumerate() {
        let proj_str = proj.to_string_lossy().into_owned();
        let is_current = proj_str == ws.project_path;
        let proj_name = proj
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("App")
            .to_string();
        let initial = proj_name
            .chars()
            .next()
            .unwrap_or('N')
            .to_ascii_uppercase()
            .to_string();
        let p_col = ws.rail_color_for(proj, p_idx);
        let p_pal = theme_core::ProjectColorPalette::from_kind(p_col);
        let target_path = proj.clone();
        let hover_name = proj_name.clone();
        top_projects = top_projects.child(
            h_flex()
                .size(px(30.0))
                .justify_center()
                .items_center()
                .rounded(px(7.0))
                .bg(if is_current { p_pal.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if is_current { p_pal.primary } else { t.border_subtle })
                .cursor_pointer()
                .hover(|s| s.border_color(p_pal.primary))
                .text_size(px(12.5))
                .text_color(if is_current { t.text_primary } else { t.text_secondary })
                .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, cx| {
                    let y: f32 = ev.position.y.into();
                    let changed = match &this.hovered_rail_project {
                        Some((prev, prev_y)) => prev != &hover_name || (prev_y - y).abs() > 14.0,
                        None => true,
                    };
                    if changed {
                        this.hovered_rail_project = Some((hover_name.clone(), y));
                        this.hovered_rail_tooltip = None;
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.rail_project_ctx = None;
                        this.switch_workspace_root(target_path.clone());
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                        let y: f32 = ev.position.y.into();
                        this.hovered_rail_project = None;
                        this.rail_plus_menu_open = false;
                        this.project_menu_open = false;
                        this.project_more_colors = false;
                        this.rail_project_ctx = Some((p_idx, y));
                        cx.notify();
                    }),
                )
                .child(initial),
        );
    }

    v_flex()
        .w(px(50.0))
        .h_full()
        .min_h_0()
        .flex_shrink_0()
        .overflow_hidden()
        .bg(t.bg_void)
        .border_r_1()
        .border_color(t.border_hairline)
        .items_center()
        .pt(px(14.0))
        .child(top_projects.flex_shrink_0())
        .child(
            // Clean Necoder [+] Open Project Picker Modal button with clear vertical breathing gap
            h_flex()
                .flex_shrink_0()
                .mt(px(14.0))
                .size(px(30.0))
                .justify_center()
                .items_center()
                .rounded(px(7.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.border_color(proj_palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.open_project_picker_modal();
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("fluxicon/plus.svg")
                        .size(px(14.0))
                        .text_color(t.text_secondary),
                ),
        )
        .child(bottom_icons)
}
