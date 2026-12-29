use crate::panels::{BottomPanelTab, LeftRailActivity};
use crate::NakrothRootWindow;
use gpui::{div, prelude::*, px, svg, Context, Div, MouseButton};
use power_studios::vim_modal::VimMode;
use theme_core::WorkspaceMode;
use ui::h_flex;

#[derive(Debug, Clone)]
pub struct StatusBarSnapshot {
    pub git_branch: String,
    pub dirty_count: usize,
    pub error_count: usize,
    pub warning_count: usize,
    pub crashed_last_time: bool,
    pub ram_label: String,
    pub fps_label: String,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub encoding: String,
    pub language: String,
}

impl Default for StatusBarSnapshot {
    fn default() -> Self {
        Self {
            git_branch: "master".to_string(),
            dirty_count: 0,
            error_count: 0,
            warning_count: 0,
            crashed_last_time: false,
            ram_label: "RAM: -- MB".to_string(),
            fps_label: "-- FPS".to_string(),
            cursor_line: 1,
            cursor_col: 1,
            encoding: "UTF-8".to_string(),
            language: "Plain Text".to_string(),
        }
    }
}

fn extension_status_label(text: &str, color: gpui::Rgba) -> Div {
    let mut row = h_flex().items_center().max_w(px(180.)).overflow_hidden();
    let mut remaining = text;
    while let Some((prefix, token)) = remaining.split_once("$(") {
        let Some((name, suffix)) = token.split_once(')') else { break };
        let icon = match name.trim_end_matches("~spin") {
            "check" | "pass" => "square-check",
            "warning" => "triangle-alert",
            "error" | "close" => "circle-x",
            "sync" | "loading" | "refresh" => "refresh-cw",
            "gear" | "settings-gear" => "settings",
            "source-control" | "git-branch" => "git-branch",
            "terminal" => "square-terminal",
            "copilot" => "brand-copilot",
            "comment" => "message-square",
            "watch" | "history" => "clock",
            "play" | "bell" | "info" | "search" | "eye" => name.trim_end_matches("~spin"),
            _ => "",
        };
        if icon.is_empty() || prefix.ends_with('\\') {
            row = row.child(format!("{}$({name})", prefix.strip_suffix('\\').unwrap_or(prefix)));
        } else {
            if !prefix.is_empty() { row = row.child(prefix.to_owned()); }
            row = row.child(svg().path(format!("fluxicon/{icon}.svg")).size(px(13.)).flex_shrink_0().text_color(color));
        }
        remaining = suffix;
    }
    if !remaining.is_empty() { row = row.child(div().truncate().child(remaining.to_owned())); }
    row
}

/// Clean 26px Project-Color Tinted Status Bar (Remote VPS, Branch, Dirty, Diagnostics, Vim, Relay, Zoom, Crash Recovery, RAM/FPS, Cursor, Spaces, Encoding, Language).
pub fn render_status_bar(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let s = &ws.status;
    let palette = ws.project_palette();

    let mut right = h_flex().gap(px(12.0));
    if s.crashed_last_time {
        right = right.child(
            h_flex()
                .gap(px(4.0))
                .px(px(6.0))
                .h(px(20.0))
                .rounded(px(4.0))
                .bg(t.bg_elevated)
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.dismiss_crash_banner();
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("fluxicon/triangle-alert.svg")
                        .size(px(13.0))
                        .text_color(t.accent_secondary),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.accent_secondary)
                        .child(i18n::t("status.crashed_last_time")),
                ),
        );
    }

    // Built-in Native Rust Live Server ("Go Live" / "Live :5500")
    let live_port = ws.live_server.as_ref().map(|srv| srv.port);
    right = right.child(
        h_flex()
            .gap(px(4.0))
            .px(px(7.0))
            .h(px(18.0))
            .rounded(px(4.0))
            .bg(if live_port.is_some() {
                gpui::rgba(0x11241dff)
            } else {
                t.bg_elevated
            })
            .border_1()
            .border_color(if live_port.is_some() {
                t.accent_emerald
            } else {
                t.border_hairline
            })
            .cursor_pointer()
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _win, cx| {
                    this.toggle_live_server();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .size(px(5.5))
                    .rounded(px(3.0))
                    .bg(if live_port.is_some() {
                        t.accent_emerald
                    } else {
                        t.text_muted
                    }),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(if live_port.is_some() {
                        t.accent_emerald
                    } else {
                        t.text_secondary
                    })
                    .child(match live_port {
                        Some(p) => format!("Live :{p}"),
                        None => "Go Live".to_string(),
                    }),
            ),
    );

    // Computer Use Desktop Automation Consent Pill (instant click toggle + Esc emergency stop!)
    let cu_on = ws.computer_use.ensure_allowed().is_ok();
    right = right.child(
        div()
            .px(px(6.0))
            .h(px(18.0))
            .rounded(px(4.0))
            .bg(if cu_on {
                gpui::rgba(0x2b1518ff)
            } else {
                t.bg_elevated
            })
            .border_1()
            .border_color(if cu_on {
                t.accent_secondary
            } else {
                t.border_hairline
            })
            .cursor_pointer()
            .flex()
            .items_center()
            .text_size(px(10.5))
            .text_color(if cu_on {
                t.accent_secondary
            } else {
                t.text_muted
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _win, cx| {
                    if this.computer_use.ensure_allowed().is_ok() {
                        this.computer_use.revoke_consent();
                        this.settings.computer_use.enabled = false;
                        let _ = this.settings.save_to(&paths::settings_file());
                        this.settings_status_toast = "Computer Use paused (OFF)".into();
                    } else {
                        this.sync_computer_use_policy();
                        this.computer_use.grant_consent();
                        this.settings.computer_use.enabled = true;
                        let _ = this.settings.save_to(&paths::settings_file());
                        this.settings_status_toast =
                            "Computer Use ON — press Esc anytime to emergency-stop (Right-click for Settings)".into();
                    }
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _ev, _win, cx| {
                    this.open_settings_tab(crate::crash::SettingsTab::ComputerUse);
                    cx.notify();
                }),
            )
            .child(if cu_on { "CU: ON (Esc)" } else { "CU: OFF" }),
    );

    if ws.mobile_relay.is_some() {
        right = right.child(
            div()
                .px(px(6.0))
                .h(px(18.0))
                .rounded(px(4.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.accent_emerald)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_panel))
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(t.accent_emerald)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.open_settings_tab(crate::crash::SettingsTab::PhoneConnection);
                        cx.notify();
                    }),
                )
                .child(format!("📱 {}", i18n::t("statusbar.relay_on"))),
        );
    }

    if (ws.ui_zoom.scale - 1.0).abs() > 0.001 {
        let zoom_pct = (ws.ui_zoom.scale * 100.0).round() as i32;
        right = right.child(
            div()
                .px(px(6.0))
                .h(px(18.0))
                .rounded(px(4.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(t.accent_secondary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.ui_zoom.reset();
                        cx.notify();
                    }),
                )
                .child(format!("{} {zoom_pct}%", i18n::t("statusbar.zoom"))),
        );
    }

    if ws.node_ext_host.is_some() {
        let act_cnt = ws.ext_activated_ids.len();
        right = right.child(
            div()
                .px(px(6.0))
                .h(px(18.0))
                .rounded(px(4.0))
                .bg(t.bg_elevated)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_panel))
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(t.accent_emerald)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.settings_open = false;
                        this.standalone_page = crate::StandalonePage::Extensions;
                        this.ext_tab_installed = true;
                        this.ext_scroll = 0;
                        this.refresh_extension_catalog();
                        cx.notify();
                    }),
                )
                .id("ext-host-status")
                .tooltip(ws.extension_tip(format!("{act_cnt} activated extensions. Show installed extensions")))
                .child(format!("ExtHost ({act_cnt})")),
        );
    }
    let mut entries: Vec<_> = ws.ext_status_items.iter().filter(|(_,item)| ws.status_visible(item)).collect();
    entries.sort_by(|(a,x),(b,y)| y.priority.cmp(&x.priority).then_with(||a.cmp(b)));
    let mut left_items = None;
    for left in [true, false] {
        let mut group = entries.iter().copied().filter(|(_, item)| item.left == left).peekable();
        if group.peek().is_none() { continue; }
        let group_id = if left { "extension-status-left" } else { "extension-status-items" };
        let mut items = h_flex().id(group_id).gap(px(5.)).min_w_0()
            .max_w(px((ws.last_viewport_w * 0.22).clamp(96., 480.))).overflow_x_scroll();
        for (id, item) in group {
            let (bg, fg) = match item.background.as_str() {
                "statusBarItem.errorBackground" => (t.accent_danger, t.bg_void),
                "statusBarItem.warningBackground" => (t.accent_secondary, t.bg_void),
                _ => (t.bg_elevated, crate::editor_decorations::color(&item.color, t).unwrap_or(t.text_secondary)),
            };
            let key = id.clone();
            let tooltip = if item.tooltip.is_empty() {item.text.clone()} else {item.tooltip.clone()};
            items = items.child(div().id(gpui::SharedString::from(format!("status-{id}")))
                .flex_shrink_0().px(px(6.)).h(px(18.)).rounded(px(4.)).bg(bg)
                .flex().items_center().text_size(px(11.)).text_color(fg)
                .tooltip(ws.extension_tip(tooltip))
                .when(ws.status_has_action(item), |el|el.cursor_pointer().hover(|s|s.bg(t.bg_panel).text_color(t.text_primary))
                    .on_mouse_down(MouseButton::Left,cx.listener(move|ws,_,_,cx|{
                        ws.run_status_item(&key);
                        cx.notify();
                    })))
                .child(extension_status_label(&item.text, fg)));
        }
        if left { left_items = Some(items); } else { right = right.child(items); }
    }

    let vim_enabled = ws.vim_modal.enabled;
    let vim_label = if vim_enabled {
        ws.vim_modal.mode_badge().to_string()
    } else {
        i18n::t("statusbar.vim")
    };
    let vim_fg = if !vim_enabled {
        t.text_muted
    } else {
        match ws.vim_modal.mode {
            VimMode::Normal => palette.primary,
            VimMode::Insert => t.accent_emerald,
            VimMode::Visual => t.accent_secondary,
        }
    };
    let vim_bg = if vim_enabled {
        palette.subtle_bg
    } else {
        t.bg_elevated
    };
    let vim_border = if vim_enabled {
        vim_fg
    } else {
        t.border_hairline
    };

    let editor = ws.active_tab_idx.and_then(|index| ws.open_tabs.get(index)).and_then(|tab| match &tab.kind {
        crate::OpenDocumentKind::Code(ed) => Some(ed), _ => None,
    });
    let spaces = editor.and_then(|ed| ed.extension_insert_spaces).unwrap_or(ws.settings.insert_spaces);
    let spaces_label = if spaces {
        let width = editor.map_or(ws.settings.tab_size, |ed| ed.indent_width(ws.settings.tab_size));
        format!("{}: {}", i18n::t("statusbar.spaces"), width)
    } else {
        let width = editor.map_or(ws.settings.tab_size, |ed| ed.tab_width(ws.settings.tab_size));
        format!("Tab: {width}")
    };
    let encoding_label = if s.encoding.eq_ignore_ascii_case("utf-8") {
        i18n::t("statusbar.utf8")
    } else {
        s.encoding.clone()
    };

    right = right
        .child(
            div()
                .px(px(6.0))
                .h(px(18.0))
                .rounded(px(4.0))
                .bg(vim_bg)
                .border_1()
                .border_color(vim_border)
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(vim_fg)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.toggle_vim_mode();
                        cx.notify();
                    }),
                )
                .child(vim_label),
        )
        .child(
            div()
                .px(px(4.0))
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated).text_color(t.text_primary))
                .text_size(px(12.0))
                .text_color(t.text_secondary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.settings_open = false;
                        this.standalone_page = crate::StandalonePage::Ram;
                        this.performance.request();
                        cx.notify();
                    }),
                )
                .child(format!("{} | {}", s.ram_label, s.fps_label)),
        )
        .child(
            div()
                .px(px(4.0))
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated).text_color(t.text_primary))
                .text_size(px(12.0))
                .text_color(t.text_secondary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.open_command_palette(":");
                        cx.notify();
                    }),
                )
                .child(format!("Ln {}, Col {}", s.cursor_line, s.cursor_col)),
        )
        .child(
            div()
                .px(px(4.0))
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated).text_color(t.text_primary))
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.settings.tab_size = match this.settings.tab_size {
                            2 => 4,
                            4 => 8,
                            _ => 2,
                        };
                        let _ = this.settings.save_to(&paths::settings_file());
                        let mode = if this.settings.insert_spaces { "Spaces" } else { "Tabs" };
                        this.settings_status_toast =
                            format!("Indentation: {mode} {} (Right-click to toggle Spaces/Tabs)", this.settings.tab_size);
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _ev, _win, cx| {
                        this.settings.insert_spaces = !this.settings.insert_spaces;
                        let _ = this.settings.save_to(&paths::settings_file());
                        let mode = if this.settings.insert_spaces { "Spaces" } else { "Tabs" };
                        this.settings_status_toast = format!("Indentation mode: {mode} ({})", this.settings.tab_size);
                        cx.notify();
                    }),
                )
                .child(spaces_label),
        )
        .child(
            div()
                .px(px(4.0))
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated).text_color(t.text_primary))
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        let next = match this.status.encoding.as_str() {
                            "UTF-8" => "UTF-8 with BOM",
                            "UTF-8 with BOM" => "ASCII",
                            _ => "UTF-8",
                        };
                        if let Some(tab) = this.active_tab_idx.and_then(|i| this.open_tabs.get_mut(i)) {
                            if let crate::OpenDocumentKind::Code(ed) = &mut tab.kind {
                                if next == "ASCII" && ed.buffer.rope.chars().any(|ch| !ch.is_ascii()) {
                                    this.settings_status_toast = "ASCII cannot represent this file. Encoding unchanged.".into();
                                    cx.notify();
                                    return;
                                }
                                ed.buffer.encoding = editor_core::encoding::FileEncoding::Utf8;
                                ed.buffer.has_bom = next == "UTF-8 with BOM";
                                tab.is_dirty = true;
                            }
                        }
                        this.status.encoding = next.to_string();
                        this.settings_status_toast = format!("File encoding set to {next}");
                        cx.notify();
                    }),
                )
                .child(encoding_label),
        )
        .child(
            div()
                .px(px(4.0))
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .text_size(px(12.0))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.cycle_active_tab_language();
                        cx.notify();
                    }),
                )
                .child(s.language.clone()),
        );

    let (vps_label, vps_connected) = match ws.ssh_active_host.as_deref() {
        Some(host) if !host.is_empty() => (format!("SSH: {host}"), true),
        _ => ("VPS".to_string(), false),
    };

    let bar_bg = crate::settings_and_viewers::blend_tint(
        t.bg_void,
        palette.primary,
        0.22,
    );
    let border_tinted = crate::settings_and_viewers::blend_tint(
        t.border_hairline,
        palette.primary,
        0.25,
    );

    h_flex()
        .h(px(26.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .bg(bar_bg)
        .border_t_1()
        .border_color(border_tinted)
        .child(
            h_flex()
                .gap(px(12.0))
                .child(
                    div()
                        .px(px(6.0))
                        .h(px(18.0))
                        .rounded(px(4.0))
                        .bg(if vps_connected {
                            palette.subtle_bg
                        } else {
                            t.bg_elevated
                        })
                        .border_1()
                        .border_color(if vps_connected {
                            palette.primary
                        } else {
                            t.border_hairline
                        })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(11.0))
                        .text_color(if vps_connected {
                            palette.primary
                        } else {
                            t.text_secondary
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.mode = WorkspaceMode::Editor;
                                this.docks.active_activity = LeftRailActivity::RemoteVps;
                                this.docks.left_visible = true;
                                cx.notify();
                            }),
                        )
                        .child(vps_label),
                )
                .child(
                    h_flex()
                        .gap(px(5.0))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.settings_open = false;
                                this.standalone_page = crate::StandalonePage::None;
                                this.mode = WorkspaceMode::Editor;
                                this.docks.active_activity = LeftRailActivity::SourceControl;
                                this.docks.left_visible = true;
                                this.refresh_git_state();
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/git-branch.svg")
                                .size(px(13.0))
                                .text_color(t.text_primary),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(s.git_branch.clone()),
                        ),
                )
                .child(
                    div()
                        .px(px(4.0))
                        .rounded(px(3.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(12.0))
                        .text_color(t.accent_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.settings_open = false;
                                this.standalone_page = crate::StandalonePage::None;
                                this.mode = WorkspaceMode::Editor;
                                this.docks.active_activity = LeftRailActivity::SourceControl;
                                this.docks.left_visible = true;
                                this.refresh_git_state();
                                cx.notify();
                            }),
                        )
                        .child(format!("● {}", s.dirty_count)),
                )
                .child(
                    h_flex()
                        .gap(px(5.0))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.docks.bottom_visible = true;
                                this.docks.active_bottom_tab = BottomPanelTab::Problems;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(if s.error_count > 0 {
                                    t.accent_danger
                                } else {
                                    t.text_secondary
                                })
                                .child(format!("⊗ {}  ⚠ {}", s.error_count, s.warning_count)),
                        ),
                )
                .children(left_items),
        )
        .child(right)
}
