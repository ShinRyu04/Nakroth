use crate::panels::LeftRailActivity;
use crate::{InputTarget, NakrothRootWindow};
use agent_panel::{ChimeEvent, MascotSkin, VoicePack};
use agent_skills::TodoStatus;
use gpui::{div, prelude::*, px, svg, Context, Div, MouseButton, Rgba};
use i18n::Locale;
use theme_core::ProjectIdentityColor;
use ui::{h_flex, v_flex, AnimatedSceneKind};

enum ScmNode<'a> {
    Folder(std::collections::BTreeMap<String, ScmNode<'a>>),
    File(&'a git_ui::GitStatusEntry),
}

struct ScmRow<'a> {
    name: String,
    path: String,
    depth: usize,
    entry: Option<&'a git_ui::GitStatusEntry>,
}

fn scm_tree_rows<'a>(
    entries: &[&'a git_ui::GitStatusEntry],
    section: &str,
    collapsed: &std::collections::HashSet<String>,
) -> Vec<ScmRow<'a>> {
    let mut root = std::collections::BTreeMap::new();
    for entry in entries {
        let parts: Vec<_> = entry.path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
        let mut dir = &mut root;
        for (i, part) in parts.iter().enumerate() {
            if i + 1 == parts.len() {
                dir.insert((*part).to_string(), ScmNode::File(entry));
            } else {
                dir = match dir.entry((*part).to_string()).or_insert_with(|| ScmNode::Folder(Default::default())) {
                    ScmNode::Folder(children) => children,
                    ScmNode::File(_) => break,
                };
            }
        }
    }
    fn visit<'a>(
        nodes: &std::collections::BTreeMap<String, ScmNode<'a>>,
        prefix: &str,
        section: &str,
        depth: usize,
        collapsed: &std::collections::HashSet<String>,
        rows: &mut Vec<ScmRow<'a>>,
    ) {
        for (name, node) in nodes {
            let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            match node {
                ScmNode::Folder(children) => {
                    rows.push(ScmRow { name: name.clone(), path: path.clone(), depth, entry: None });
                    if !collapsed.contains(&format!("{section}:{path}")) {
                        visit(children, &path, section, depth + 1, collapsed, rows);
                    }
                }
                ScmNode::File(entry) => rows.push(ScmRow { name: name.clone(), path, depth, entry: Some(entry) }),
            }
        }
    }
    let mut rows = Vec::new();
    visit(&root, "", section, 0, collapsed, &mut rows);
    rows
}

/// Renders the active Left Sidebar panel with real data & interactive controls for every activity.
pub fn render_left_sidebar(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let (title, show_refresh) = match ws.docks.active_activity {
        LeftRailActivity::Explorer => (format!("{} › {}", ws.project_name, i18n::t("sidebar.explorer")), true),
        LeftRailActivity::Search => (i18n::t("sidebar.search"), false),
        LeftRailActivity::SourceControl => (i18n::t("sidebar.source_control"), true),
        LeftRailActivity::DebugAndTests => (i18n::t("sidebar.debug_tests"), true),
        LeftRailActivity::TodoBoard => (i18n::t("sidebar.todos"), false),
        LeftRailActivity::Analytics => (i18n::t("sidebar.analytics"), false),
        LeftRailActivity::SkillsAndMcp => (i18n::t("sidebar.skills_mcp"), false),
        LeftRailActivity::RemoteVps => (i18n::t("sidebar.remote_vps"), true),
        LeftRailActivity::Extensions => (i18n::t("sidebar.extensions"), false),
        LeftRailActivity::Inbox => (i18n::t("sidebar.inbox"), false),
        LeftRailActivity::Settings => (i18n::t("sidebar.settings"), false),
        _ => (ws.project_name.clone(), false),
    };

    let mut header = h_flex()
        .h(px(34.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            div()
                .text_size(px(12.5))
                .text_color(palette.primary)
                .child(title),
        );

    let mut actions = h_flex().gap(px(4.0)).items_center();
    if ws.docks.active_activity == LeftRailActivity::Explorer {
        // Exact 3 Explorer view-mode toggle buttons: [List/Tree | Miller Columns | Grid]
        let view_btn = |mode_v: crate::ExplorerViewMode,
                        icon: &'static str,
                        cx: &mut Context<NakrothRootWindow>| {
            let active = ws.explorer_view_mode == mode_v;
            h_flex()
                .size(px(22.0))
                .justify_center()
                .items_center()
                .rounded(px(4.0))
                .bg(if active {
                    t.bg_elevated
                } else {
                    Rgba { a: 0.0, ..t.bg_panel }
                })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.explorer_view_mode = mode_v;
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path(icon)
                        .size(px(13.0))
                        .text_color(if active {
                            t.text_primary
                        } else {
                            t.text_muted
                        }),
                )
        };
        actions = actions
            .child(
                h_flex()
                    .p(px(1.5))
                    .gap(px(2.0))
                    .rounded(px(5.0))
                    .bg(t.bg_void)
                    .border_1()
                    .border_color(t.border_hairline)
                    .child(view_btn(crate::ExplorerViewMode::Tree, "fluxicon/list.svg", cx))
                    .child(view_btn(crate::ExplorerViewMode::Columns, "fluxicon/columns-3.svg", cx))
                    .child(view_btn(crate::ExplorerViewMode::Grid, "fluxicon/layout-grid.svg", cx)),
            )
            .child(
                h_flex()
                    .size(px(22.0))
                    .justify_center()
                    .items_center()
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.new_folder_mode = false;
                            this.new_file_input_open = !this.new_file_input_open;
                            if this.new_file_input_open {
                                this.input_target = InputTarget::NewFileName;
                            }
                            cx.notify();
                        }),
                    )
                    .child(svg().path("fluxicon/plus.svg").size(px(13.0)).text_color(t.text_secondary)),
            )
            .child(
                h_flex()
                    .size(px(22.0))
                    .justify_center()
                    .items_center()
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.new_folder_mode = true;
                            this.new_file_input_open = true;
                            this.input_target = InputTarget::NewFileName;
                            cx.notify();
                        }),
                    )
                    .child(svg().path("fluxicon/folder-plus.svg").size(px(13.0)).text_color(t.text_secondary)),
            );
    }
    if show_refresh {
        actions = actions.child(
            h_flex()
                .size(px(24.0))
                .justify_center()
                .rounded(px(4.0))
                .bg(t.bg_elevated)
                .cursor_pointer()
                .hover(|s| s.border_1().border_color(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.refresh_workspace_files();
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("fluxicon/refresh-cw.svg")
                        .size(px(13.0))
                        .text_color(t.text_secondary),
                ),
        );
    }
    header = header.child(actions);

    let body = match ws.docks.active_activity {
        LeftRailActivity::Explorer => render_explorer_body(ws, cx),
        LeftRailActivity::Search => render_search_body(ws, cx),
        LeftRailActivity::SourceControl => render_git_body(ws, cx),
        LeftRailActivity::DebugAndTests => render_debug_tests_body(ws, cx),
        LeftRailActivity::TodoBoard => render_todo_body(ws, cx),
        LeftRailActivity::Analytics => crate::analytics_views::render_usage_sidebar(ws, cx),
        LeftRailActivity::SkillsAndMcp => render_skills_mcp_body(ws, cx),
        LeftRailActivity::RemoteVps => render_remote_vps_body(ws, cx),
        LeftRailActivity::Extensions => render_extensions_body(ws, cx),
        LeftRailActivity::Inbox => render_inbox_body(ws, cx),
        LeftRailActivity::Settings => render_settings_body(ws, cx),
        _ => render_explorer_body(ws, cx),
    };

    let bg = ws.surface_bg_for(crate::v112_features::GlassSurfaceKind::Sidebar, t.bg_panel);

    let custom_header = matches!(
        ws.docks.active_activity,
        LeftRailActivity::Inbox
            | LeftRailActivity::SourceControl
            | LeftRailActivity::TodoBoard
            | LeftRailActivity::Search
    );

    let mut panel = v_flex()
        .w(px(ws.docks.left_width * ws.left_slide.progress)).min_w_0().overflow_hidden()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .bg(bg)
        .border_r_1()
        .border_color(t.border_hairline);
    if !custom_header {
        panel = panel.child(header);
    }
    panel.child(body)
}

fn render_explorer_body(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let row_h = ws.density_row_h(26.0).max(18.0);
    let visible_rows = (((ws.last_viewport_h - 116.0).max(160.0)) / row_h).floor() as usize;
    let visible_rows = visible_rows.max(4);
    let mut col = v_flex()
        .flex_1()
        .w_full()
        .min_h_0()
        .overflow_hidden()
        .py(px(4.0))
        .on_scroll_wheel(cx.listener(move |this, ev: &gpui::ScrollWheelEvent, _win, cx| {
            let dy = ev.delta.pixel_delta(px(26.0)).y;
            let delta_f: f32 = dy.into();
            let rh = this.density_row_h(26.0).max(18.0);
            let extra_hdr = if this.new_file_input_open { 36.0 } else { 0.0 };
            let vis = ((((this.last_viewport_h - 118.0 - extra_hdr).max(120.0)) / rh).floor() as usize).max(4);
            let max_s = this.explorer.rows().len().saturating_sub(vis);
            if delta_f < 0.0 {
                this.explorer_scroll = (this.explorer_scroll + 2).min(max_s);
            } else if delta_f > 0.0 {
                this.explorer_scroll = this.explorer_scroll.saturating_sub(2).min(max_s);
            }
            cx.notify();
        }));

    if ws.new_file_input_open {
        let focused = ws.input_target == InputTarget::NewFileName;
        col = col.child(
            h_flex()
                .mx(px(8.0))
                .mb(px(6.0))
                .px(px(8.0))
                .h(px(28.0))
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(if focused { t.border_focus } else { t.border_subtle })
                .justify_between()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::NewFileName;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .rounded(px(3.0))
                        .when(focused && ws.input_all_selected && !ws.new_file_draft.is_empty(), |el| {
                            el.px(px(3.0)).bg(gpui::rgba(0xdc262655))
                        })
                        .text_size(px(12.0))
                        .text_color(if ws.new_file_draft.is_empty() {
                            t.text_muted
                        } else {
                            t.text_primary
                        })
                        .child(if ws.new_file_draft.is_empty() {
                            if ws.new_folder_mode {
                                "new_folder/ (Enter to create)".to_string()
                            } else {
                                "new_file.rs (Enter to create)".to_string()
                            }
                        } else {
                            format!("{}│", ws.new_file_draft)
                        }),
                ),
        );
    }

    let rows = ws.explorer.rows();
    match ws.explorer_view_mode {
        crate::ExplorerViewMode::Columns => {
            // 2-column Miller View: Left = Folders, Right = Selected Folder Contents
            let active_dir = if ws.explorer_selected_dir.is_dir() {
                ws.explorer_selected_dir.clone()
            } else {
                std::path::PathBuf::from(&ws.project_path)
            };
            let mut dirs_col = v_flex()
                .w(px(110.0))
                .h_full()
                .border_r_1()
                .border_color(t.border_hairline)
                .overflow_hidden();
            let mut files_col = v_flex().flex_1().min_w_0().h_full().overflow_hidden();

            if let Ok(rd) = std::fs::read_dir(&ws.project_path) {
                let mut root_dirs: Vec<std::path::PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                root_dirs.sort();
                let root_self = std::path::PathBuf::from(&ws.project_path);
                let is_root_sel = active_dir == root_self;
                dirs_col = dirs_col.child(
                    h_flex()
                        .h(px(24.0))
                        .px(px(6.0))
                        .gap(px(5.0))
                        .items_center()
                        .bg(if is_root_sel { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.explorer_selected_dir = root_self.clone();
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/folder-open.svg").size(px(12.0)).text_color(t.accent_secondary))
                        .child(div().text_size(px(11.0)).text_color(t.text_primary).child("/")),
                );
                for d in root_dirs.into_iter().take(24) {
                    let name = d.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                    if matches!(name.as_str(), ".git" | "target" | "node_modules") {
                        continue;
                    }
                    let sel = active_dir == d;
                    let d_click = d.clone();
                    dirs_col = dirs_col.child(
                        h_flex()
                            .h(px(24.0))
                            .px(px(6.0))
                            .gap(px(5.0))
                            .items_center()
                            .bg(if sel { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.explorer_selected_dir = d_click.clone();
                                    cx.notify();
                                }),
                            )
                            .child(ws.render_file_or_folder_icon(&d, true, sel, 14.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(11.0))
                                    .text_color(if sel { t.text_primary } else { t.text_secondary })
                                    .child(name),
                            ),
                    );
                }
            }

            if let Ok(rd) = std::fs::read_dir(&active_dir) {
                let mut entries: Vec<std::path::PathBuf> = rd.flatten().map(|e| e.path()).collect();
                entries.sort_by(|a, b| b.is_dir().cmp(&a.is_dir()).then_with(|| a.file_name().cmp(&b.file_name())));
                for entry in entries.into_iter().take(32) {
                    let is_d = entry.is_dir();
                    let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                    let p_click = entry.clone();
                    files_col = files_col.child(
                        h_flex()
                            .h(px(24.0))
                            .px(px(6.0))
                            .gap(px(5.0))
                            .items_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    if is_d {
                                        this.explorer_selected_dir = p_click.clone();
                                    } else {
                                        this.open_path_in_editor(p_click.clone(), None);
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(ws.render_file_or_folder_icon(&entry, is_d, false, 14.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(11.5))
                                    .text_color(t.text_primary)
                                    .child(name),
                            ),
                    );
                }
            }
            col = col.child(h_flex().flex_1().size_full().min_h_0().child(dirs_col).child(files_col));
        }
        crate::ExplorerViewMode::Grid => {
            let active_dir = if ws.explorer_selected_dir.is_dir() {
                ws.explorer_selected_dir.clone()
            } else {
                std::path::PathBuf::from(&ws.project_path)
            };
            let mut grid = h_flex().w_full().flex_wrap().px(px(8.0)).py(px(6.0)).gap(px(6.0));
            if let Some(parent) = active_dir.parent() {
                if active_dir != std::path::Path::new(&ws.project_path) {
                    let parent_p = parent.to_path_buf();
                    grid = grid.child(
                        v_flex()
                            .w(px(74.0))
                            .h(px(64.0))
                            .p(px(6.0))
                            .rounded(px(6.0))
                            .bg(t.bg_elevated)
                            .items_center()
                            .justify_center()
                            .gap(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_popover))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.explorer_selected_dir = parent_p.clone();
                                    cx.notify();
                                }),
                            )
                            .child(svg().path("fluxicon/folder-open.svg").size(px(20.0)).text_color(t.text_muted))
                            .child(div().text_size(px(10.5)).text_color(t.text_secondary).child("..")),
                    );
                }
            }
            if let Ok(rd) = std::fs::read_dir(&active_dir) {
                let mut entries: Vec<std::path::PathBuf> = rd.flatten().map(|e| e.path()).collect();
                entries.sort_by(|a, b| b.is_dir().cmp(&a.is_dir()).then_with(|| a.file_name().cmp(&b.file_name())));
                for entry in entries.into_iter().take(28) {
                    let is_d = entry.is_dir();
                    let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                    if matches!(name.as_str(), ".git" | "target" | "node_modules") {
                        continue;
                    }
                    let p_click = entry.clone();
                    grid = grid.child(
                        v_flex()
                            .w(px(74.0))
                            .h(px(64.0))
                            .p(px(6.0))
                            .rounded(px(6.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_hairline)
                            .items_center()
                            .justify_center()
                            .gap(px(4.0))
                            .overflow_hidden()
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    if is_d {
                                        this.explorer_selected_dir = p_click.clone();
                                    } else {
                                        this.open_path_in_editor(p_click.clone(), None);
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(ws.render_file_or_folder_icon(&entry, is_d, false, 22.0))
                            .child(
                                div()
                                    .w_full()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(10.0))
                                    .text_color(t.text_primary)
                                    .child(name),
                            ),
                    );
                }
            }
            col = col.child(grid);
        }
        crate::ExplorerViewMode::Tree => {
            let max_s = rows.len().saturating_sub(visible_rows);
            let start = ws.explorer_scroll.min(max_s);
            let visible_slice = &rows[start..rows.len().min(start + visible_rows + 2)];

            for row in visible_slice {
                let path_clone = row.path.clone();
                let is_dir = row.is_dir;
                let is_open_active = ws.active_open_path().is_some_and(|p| p == &row.path);
                let indent_px = 10.0 + (row.depth as f32) * 14.0;
                let text_col = if row.is_ignored {
                    t.text_muted
                } else if is_open_active {
                    t.text_primary
                } else {
                    t.text_secondary
                };
                let row_bg = if is_open_active {
                    palette.subtle_bg
                } else {
                    Rgba { a: 0.0, ..t.bg_panel }
                };

                let decoration = ws.file_decoration(&row.path, is_dir);
                let text_col = decoration.and_then(|badge| crate::editor_decorations::color(&badge.color, t)).unwrap_or(text_col);
                let path_ctx = row.path.clone();
                let mut item = h_flex()
                    .h(px(ws.density_row_h(26.0)))
                    .w_full()
                    .pl(px(indent_px))
                    .pr(px(10.0))
                    .gap(px(6.0))
                    .bg(row_bg)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if is_dir {
                                let _ = this.explorer.toggle_expand(&path_clone);
                            } else {
                                this.drag_explorer_path = Some(path_clone.clone());
                                this.open_path_in_editor(path_clone.clone(), None);
                            }
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                            cx.stop_propagation();
                            let mx: f32 = ev.position.x.into();
                            let my: f32 = ev.position.y.into();
                            this.active_context_menu =
                                Some(crate::context_menus::ActiveContextMenu::Explorer {
                                    x: mx,
                                    y: my,
                                    path: path_ctx.clone(),
                                    is_dir,
                                });
                            cx.notify();
                        }),
                    );

                if is_dir {
                    item = item.child(
                        svg()
                            .path(if row.is_expanded {
                                "fluxicon/chevron-down.svg"
                            } else {
                                "fluxicon/chevron-right.svg"
                            })
                            .size(px(12.0))
                            .text_color(t.text_muted),
                    );
                } else {
                    item = item.child(div().w(px(12.0)));
                }

                item = item
                    .child(ws.render_file_or_folder_icon(&row.path, is_dir, row.is_expanded, 16.0))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_size(px(12.5))
                            .text_color(text_col)
                            .child(row.name.clone()),
                    );

                if let Some(badge) = decoration {
                    let label = div().id(gpui::SharedString::from(format!("file-badge-{}", row.path.display())))
                        .text_color(text_col).text_size(px(11.)).flex_shrink_0()
                        .child(if badge.text.is_empty() { "\u{2022}".to_owned() } else { badge.text.clone() })
                        .when(!badge.tooltip.is_empty(), |el| el.tooltip(ws.extension_tip(badge.tooltip.clone())));
                    item = item.child(label);
                }
                if ws.is_path_dirty_git(&row.path) {
                    item = item.child(div().size(px(6.0)).rounded(px(3.0)).bg(t.accent_secondary));
                }

                col = col.child(item);
            }
        }
    }

    v_flex().flex_1().w_full().overflow_hidden().child(col)
}

fn render_search_body(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let search_focused = ws.input_target == InputTarget::GlobalSearch;
    let replace_focused = ws.input_target == InputTarget::GlobalReplace;
    let inc_focused = ws.input_target == InputTarget::SearchInclude;
    let exc_focused = ws.input_target == InputTarget::SearchExclude;

    let toggle_badge = |active: bool, lbl: &'static str| {
        div()
            .h(px(20.0))
            .px(px(5.0))
            .rounded(px(3.0))
            .bg(if active { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_editor } })
            .border_1()
            .border_color(if active { palette.primary } else { Rgba { a: 0.0, ..t.bg_editor } })
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_elevated))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.5))
            .text_color(if active { palette.primary } else { t.text_muted })
            .child(lbl)
    };

    // Row 1: Action toolbar (Refresh, Collapse/Expand all, Clear, Toggle Files to Include/Exclude)
    let all_collapsed = ws
        .global_search_report
        .as_ref()
        .is_some_and(|r| !r.files.is_empty() && ws.search_collapsed_files.len() >= r.files.len());
    let toolbar = h_flex()
        .w_full()
        .px(px(10.0))
        .pt(px(6.0))
        .justify_between()
        .items_center()
        .child(
            div()
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(i18n::tr("SEARCH & REPLACE")),
        )
        .child(
            h_flex()
                .gap(px(4.0))
                .items_center()
                .child(
                    div()
                        .px(px(5.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.execute_global_search();
                                cx.notify();
                            }),
                        )
                        .child("↻"),
                )
                .child(
                    div()
                        .px(px(5.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                if all_collapsed {
                                    this.search_collapsed_files.clear();
                                } else if let Some(rep) = &this.global_search_report {
                                    this.search_collapsed_files =
                                        rep.files.iter().map(|f| f.path.clone()).collect();
                                }
                                cx.notify();
                            }),
                        )
                        .child(if all_collapsed { "⊞" } else { "⊟" }),
                )
                .child(
                    div()
                        .px(px(5.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated).text_color(t.accent_danger))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.global_search_query.clear();
                                this.search_replace_query.clear();
                                this.global_search_report = None;
                                this.search_status_msg.clear();
                                this.search_collapsed_files.clear();
                                cx.notify();
                            }),
                        )
                        .child("✕"),
                ),
        );

    // Search + optional Replace rows (exact VS Code left-chevron layout)
    let search_input_row = h_flex()
        .w_full()
        .gap(px(4.0))
        .items_start()
        .child(
            // Toggle Replace chevron
            div()
                .w(px(18.0))
                .h(px(28.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.search_replace_open = !this.search_replace_open;
                        cx.notify();
                    }),
                )
                .child(if ws.search_replace_open { "▾" } else { "›" }),
        )
        .child({
            let mut inputs_col = v_flex().flex_1().min_w_0().gap(px(5.0)).child(
                // Search input with inline Aa / ab / .* toggles
                h_flex()
                    .w_full()
                    .h(px(28.0))
                    .px(px(7.0))
                    .gap(px(4.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(if search_focused { palette.primary } else { t.border_subtle })
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .cursor_text()
                            .text_size(px(12.0))
                            .text_color(if ws.global_search_query.is_empty() {
                                t.text_muted
                            } else {
                                t.text_primary
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.input_target = InputTarget::GlobalSearch;
                                    cx.notify();
                                }),
                            )
                            .child(if ws.global_search_query.is_empty() {
                                if search_focused { "│ Search".to_string() } else { "Search".to_string() }
                            } else if search_focused {
                                format!("{}│", ws.global_search_query)
                            } else {
                                ws.global_search_query.clone()
                            }),
                    )
                    .child(
                        toggle_badge(ws.search_case_sensitive, "Aa").on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.search_case_sensitive = !this.search_case_sensitive;
                                this.execute_global_search();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        toggle_badge(ws.search_whole_word, "ab").on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.search_whole_word = !this.search_whole_word;
                                this.execute_global_search();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        toggle_badge(ws.search_use_regex, ".*").on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.search_use_regex = !this.search_use_regex;
                                this.execute_global_search();
                                cx.notify();
                            }),
                        ),
                    ),
            );

            if ws.search_replace_open {
                inputs_col = inputs_col.child(
                    h_flex()
                        .w_full()
                        .gap(px(5.0))
                        .items_center()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .h(px(28.0))
                                .px(px(7.0))
                                .rounded(px(5.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(if replace_focused {
                                    palette.primary
                                } else {
                                    t.border_subtle
                                })
                                .items_center()
                                .cursor_text()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.input_target = InputTarget::GlobalReplace;
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(12.0))
                                        .text_color(if ws.search_replace_query.is_empty() {
                                            t.text_muted
                                        } else {
                                            t.text_primary
                                        })
                                        .child(if ws.search_replace_query.is_empty() {
                                            if replace_focused {
                                                "│ Replace".to_string()
                                            } else {
                                                "Replace".to_string()
                                            }
                                        } else if replace_focused {
                                            format!("{}│", ws.search_replace_query)
                                        } else {
                                            ws.search_replace_query.clone()
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(7.0))
                                .rounded(px(5.0))
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.primary)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.primary).text_color(t.text_on_accent))
                                .flex()
                                .items_center()
                                .text_size(px(10.5))
                                .text_color(palette.primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.execute_replace_all();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("All")),
                        ),
                );
            }
            inputs_col
        });

    // Collapsible `files to include` / `files to exclude` bar
    let mut filter_section = v_flex().w_full().gap(px(4.0)).child(
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .child(
                div()
                    .px(px(5.0))
                    .py(px(1.5))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.search_filters_open = !this.search_filters_open;
                            cx.notify();
                        }),
                    )
                    .child(if ws.search_filters_open {
                        "▾ Files to include / exclude"
                    } else {
                        "… Files to include / exclude"
                    }),
            )
            .child(if !ws.search_replace_undo.is_empty() {
                div()
                    .px(px(6.0))
                    .py(px(1.5))
                    .rounded(px(4.0))
                    .bg(t.bg_elevated)
                    .cursor_pointer()
                    .text_size(px(10.0))
                    .text_color(t.accent_secondary)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.undo_last_replace();
                            cx.notify();
                        }),
                    )
                    .child(i18n::tr("Undo Replace"))
            } else {
                div()
            }),
    );

    if ws.search_filters_open {
        filter_section = filter_section
            .child(div().text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("files to include")))
            .child(
                h_flex()
                    .h(px(24.0))
                    .px(px(7.0))
                    .rounded(px(4.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(if inc_focused { palette.primary } else { t.border_subtle })
                    .items_center()
                    .cursor_text()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.input_target = InputTarget::SearchInclude;
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0))
                            .text_color(if ws.search_include_query.is_empty() {
                                t.text_muted
                            } else {
                                t.text_primary
                            })
                            .child(if ws.search_include_query.is_empty() {
                                if inc_focused { "│ e.g. *.rs, src".to_string() } else { "e.g. *.rs, src".to_string() }
                            } else if inc_focused {
                                format!("{}│", ws.search_include_query)
                            } else {
                                ws.search_include_query.clone()
                            }),
                    ),
            )
            .child(div().text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("files to exclude")))
            .child(
                h_flex()
                    .h(px(24.0))
                    .px(px(7.0))
                    .rounded(px(4.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(if exc_focused { palette.primary } else { t.border_subtle })
                    .items_center()
                    .cursor_text()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.input_target = InputTarget::SearchExclude;
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0))
                            .text_color(if ws.search_exclude_query.is_empty() {
                                t.text_muted
                            } else {
                                t.text_primary
                            })
                            .child(if ws.search_exclude_query.is_empty() {
                                if exc_focused { "│ target, node_modules".to_string() } else { "target, node_modules".to_string() }
                            } else if exc_focused {
                                format!("{}│", ws.search_exclude_query)
                            } else {
                                ws.search_exclude_query.clone()
                            }),
                    ),
            );
    }

    // Scrollable VS Code Grouped Results Tree!
    let mut results_inner = v_flex().w_full().pb(px(24.0)).gap(px(2.0));
    if !ws.search_status_msg.is_empty() {
        results_inner = results_inner.child(
            div()
                .px(px(10.0))
                .py(px(4.0))
                .text_size(px(11.0))
                .text_color(t.accent_secondary)
                .child(ws.search_status_msg.clone()),
        );
    }

    if let Some(report) = &ws.global_search_report {
        results_inner = results_inner.child(
            div()
                .px(px(10.0))
                .py(px(4.0))
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(format!(
                    "{} results in {} files ({}ms)",
                    report.total_matches,
                    report.files.len(),
                    report.elapsed_ms
                )),
        );
        let root_p = std::path::Path::new(&ws.project_path);
        for f in report.files.iter().take(120) {
            let collapsed = ws.search_collapsed_files.contains(&f.path);
            let fpath_toggle = f.path.clone();
            let fname = f
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            let rel_parent = f
                .path
                .strip_prefix(root_p)
                .ok()
                .and_then(|p| p.parent())
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let icon = ui::fluxicon_for_path(&f.path, false);

            results_inner = results_inner.child(
                h_flex()
                    .w_full()
                    .h(px(24.0))
                    .px(px(8.0))
                    .gap(px(5.0))
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if !this.search_collapsed_files.remove(&fpath_toggle) {
                                this.search_collapsed_files.insert(fpath_toggle.clone());
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .w(px(10.0))
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child(if collapsed { "›" } else { "▾" }),
                    )
                    .child(svg().path(icon).size(px(13.0)).text_color(t.text_secondary))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_primary)
                            .whitespace_nowrap()
                            .child(fname),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(rel_parent),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(8.0))
                            .bg(t.bg_elevated)
                            .text_size(px(10.0))
                            .text_color(t.text_secondary)
                            .child(f.matches.len().to_string()),
                    ),
            );

            if !collapsed {
                for m in f.matches.iter().take(25) {
                    let path_c = f.path.clone();
                    let ln = m.line_number;
                    let raw_line = m.line_text.as_str();
                    let lead_ws = raw_line.len() - raw_line.trim_start().len();
                    let trimmed = raw_line.trim();
                    let rel_col = m.column.saturating_sub(1).saturating_sub(lead_ws);
                    let m_end = (rel_col + m.match_len).min(trimmed.len());
                    let (pre, hit, post) = if rel_col <= trimmed.len()
                        && trimmed.is_char_boundary(rel_col)
                        && trimmed.is_char_boundary(m_end)
                    {
                        (
                            trimmed[..rel_col].chars().take(28).collect::<String>(),
                            trimmed[rel_col..m_end].to_string(),
                            trimmed[m_end..].chars().take(48).collect::<String>(),
                        )
                    } else {
                        (trimmed.chars().take(64).collect::<String>(), String::new(), String::new())
                    };

                    results_inner = results_inner.child(
                        h_flex()
                            .w_full()
                            .h(px(22.0))
                            .pl(px(24.0))
                            .pr(px(8.0))
                            .gap(px(4.0))
                            .items_center()
                            .overflow_hidden()
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.open_path_in_editor(path_c.clone(), Some(ln));
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .w(px(28.0))
                                    .flex_shrink_0()
                                    .text_size(px(10.0))
                                    .text_color(t.text_muted)
                                    .child(format!("{ln}")),
                            )
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .items_center()
                                    .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(pre))
                                    .child(if !hit.is_empty() {
                                        div()
                                            .px(px(2.0))
                                            .rounded(px(2.0))
                                            .bg(palette.subtle_bg)
                                            .text_size(px(11.0))
                                            .text_color(palette.primary)
                                            .child(hit)
                                    } else {
                                        div()
                                    })
                                    .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(post)),
                            ),
                    );
                }
            }
        }
    } else if ws.global_search_query.trim().is_empty() {
        results_inner = results_inner.child(
            div()
                .px(px(10.0))
                .py(px(14.0))
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child(i18n::tr("Type a search term and press Enter. Use Aa, ab, .* or include/exclude globs.")),
        );
    }

    v_flex()
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .gap(px(6.0))
        .child(toolbar)
        .child(
            v_flex()
                .w_full()
                .px(px(8.0))
                .gap(px(6.0))
                .child(search_input_row)
                .child(filter_section),
        )
        .child(
            div()
                .id("global-search-results-scroll")
                .flex_1()
                .w_full()
                .min_h_0()
                .overflow_y_scroll()
                .border_t_1()
                .border_color(t.border_hairline)
                .child(results_inner),
        )
}

/// Native Source Control Panel:
/// Header (Source control | branch | PR | + | x), Commit box (Ctrl+Enter), [✨] [✓ Commit] [↑] [↓],
/// Branches & Stash strip, Changes list (D/M/U left badges + stage '+'), and INLINE Visual Git History Graph!
fn render_git_body(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    use std::path::Path;
    let t = &ws.theme;
    let palette = ws.project_palette();
    let focused = ws.input_target == InputTarget::GitCommitMsg;

    let mut col = v_flex().flex_1().w_full().min_h_0().overflow_hidden();

    // 1. Exact Image 3 Header Bar
    col = col.child(
        h_flex()
            .h(px(34.0))
            .w_full()
            .px(px(10.0))
            .justify_between()
            .items_center()
            .border_b_1()
            .border_color(t.border_hairline)
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(t.text_primary)
                    .child(i18n::tr("Source control")),
            )
            .child(
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        div()
                            .px(px(4.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .text_size(px(10.5))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.open_visual_git_graph_tab();
                                    cx.notify();
                                }),
                            )
                            .child("Graph"),
                    )
                    .child(
                        h_flex()
                            .size(px(20.0))
                            .justify_center()
                            .items_center()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.run_terminal_command_async("git add -A -- .".to_string(), cx);
                                    cx.notify();
                                }),
                            )
                            .child(svg().path("fluxicon/plus.svg").size(px(12.0)).text_color(t.text_secondary)),
                    )
                    .child(
                        h_flex()
                            .size(px(20.0))
                            .justify_center()
                            .items_center()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.docks.left_visible = false;
                                    this.persist_docks();
                                    cx.notify();
                                }),
                            )
                            .child(svg().path("fluxicon/x.svg").size(px(12.0)).text_color(t.text_muted)),
                    ),
            ),
    );

    // 1b. VS Code-style multi-repo view: every discovered repo renders its own grouped section
    // (header with branch + change count, then its commit box and change list). The project repo
    // comes first, nested repositories follow.
    for (repo_index, repo) in ws.git_repos.iter().enumerate() {
        let is_project = repo.root == Path::new(&ws.project_path);
        let repo_label = repo.root.file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| repo.root.to_string_lossy().to_string());
        let repo_label_hint = format!("Message ({repo_label})");
        let repo_path = repo.root.clone();
        let staged_n = repo.changes.iter().filter(|e| e.staged.is_some()).count();
        col = col.child(
            h_flex()
                .w_full()
                .px(px(10.0))
                .pt(if repo_index == 0 { px(4.0) } else { px(8.0) })
                .pb(px(2.0))
                .gap(px(6.0))
                .items_center()
                .border_b_1()
                .border_color(t.border_hairline)
                .child(svg().path("fluxicon/git-branch.svg").size(px(11.0)).text_color(t.text_muted))
                .child(div().text_size(px(11.5)).text_color(t.text_primary).child(repo_label.clone()))
                .child(div().text_size(px(10.0)).text_color(t.text_secondary).child(repo.branch.clone()))
                .child(if is_project {
                    div().text_size(px(9.0)).px(px(4.0)).rounded(px(3.0)).bg(palette.subtle_bg)
                        .text_color(palette.primary).child("PROJECT")
                } else {
                    div()
                })
                .child(div().flex_1())
                .child(if repo.changes.is_empty() {
                    div().text_size(px(10.0)).text_color(t.text_muted).child("0")
                } else {
                    div().px(px(5.0)).rounded(px(8.0)).bg(t.accent_secondary).text_size(px(10.0))
                        .text_color(t.bg_void).child(repo.changes.len().to_string())
                }),
        );

        // Commit message box + Commit button scoped to THIS repository (VS Code shows one per repo).
        let is_project_local = is_project;
        let repo_commit_focused = is_project && ws.input_target == InputTarget::GitCommitMsg;
        let repo_draft = if is_project {
            ws.git_commit_draft.clone()
        } else {
            ws.git_repo_commit_drafts.get(&repo.root.to_string_lossy().into_owned()).cloned().unwrap_or_default()
        };
        let repo_busy = ws.committing_repo.as_deref() == Some(repo.root.as_path());
        let repo_draft_empty = repo_draft.trim().is_empty();
        let repo_path_commit = repo_path.clone();
        let repo_path_stage = repo_path.clone();
        let _ = &repo_path;
        let repo_path_local = repo_path.clone();
        col = col.child(
            v_flex()
                .w_full()
                .px(px(10.0))
                .py(px(6.0))
                .gap(px(5.0))
                .child(
                    div()
                        .w_full()
                        .min_h(px(38.0))
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(if repo_commit_focused { palette.primary } else { t.border_subtle })
                        .cursor_text()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                if is_project_local {
                                    this.input_target = InputTarget::GitCommitMsg;
                                } else {
                                    this.input_target = InputTarget::None;
                                }
                                cx.notify();
                            }),
                        )
                        .text_size(px(11.5))
                        .text_color(if repo_draft_empty { t.text_muted } else { t.text_primary })
                        .child(if repo_draft_empty {
                            repo_label_hint
                        } else {
                            repo_draft.clone()
                        }),
                )
                .child(
                    h_flex().gap(px(5.0))
                        .child(
                            h_flex()
                                .flex_1()
                                .h(px(26.0))
                                .justify_center()
                                .items_center()
                                .rounded(px(5.0))
                                .bg(if repo_draft_empty { t.bg_elevated } else { t.accent_button })
                                .border_1()
                                .border_color(if repo_draft_empty { t.border_subtle } else { palette.primary })
                                .text_size(px(11.5))
                                .text_color(if repo_draft_empty { t.text_secondary } else { t.text_on_accent })
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.git_commit_in_repo_async(repo_path_commit.clone(), cx);
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr(if repo_busy { "Committing…" } else if staged_n > 0 { "✓ Commit" } else { "✓ Commit All" })),
                        )
                        .child(
                            h_flex()
                                .h(px(26.0))
                                .px(px(9.0))
                                .justify_center()
                                .items_center()
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_hairline)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .text_size(px(11.5))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.git_stage_all_in(&repo_path_stage);
                                        cx.notify();
                                    }),
                                )
                                .child("+"),
                        ),
                ),
        );

        // Change list for THIS repository (VS Code groups each repo's changes under its header).
        if !repo.changes.is_empty() {
            let mut repo_changes = v_flex().w_full().px(px(10.0)).pb(px(6.0)).gap(px(1.0));
            for entry in &repo.changes {
                let rel_stage = entry.path.clone();
                let rel_unstage = entry.path.clone();
                let rel_click = entry.path.clone();
                let staged_click = entry.staged.is_some();
                let entry_staged_local = entry.staged;
                let repo_changes_root = repo.root.clone();
                let repo_unstage_root = repo.root.clone();
                let repo_stage_root = repo.root.clone();
                let (st_ch, st_col) = match entry.staged.or(entry.working) {
                    Some(git_ui::GitFileStatus::Conflicted) => ("!", t.accent_danger),
                    Some(git_ui::GitFileStatus::Renamed) => ("R", t.accent_secondary),
                    Some(git_ui::GitFileStatus::Deleted) => ("D", t.accent_danger),
                    Some(git_ui::GitFileStatus::Added) => ("A", t.accent_emerald),
                    Some(git_ui::GitFileStatus::Untracked) => ("U", t.text_muted),
                    _ => ("M", t.accent_secondary),
                };
                repo_changes = repo_changes.child(
                    h_flex()
                        .h(px(23.0))
                        .gap(px(6.0))
                        .items_center()
                        .rounded(px(4.0))
                        .hover(|s| s.bg(t.bg_elevated))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.open_git_diff_review_in(&repo_changes_root, &rel_click, staged_click);
                                        cx.notify();
                                    }),
                                )
                                .child(entry.path.clone()),
                        )
                        .child(
                            div()
                                .px(px(4.0))
                                .rounded(px(3.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(t.bg_popover))
                                .text_size(px(12.0))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        if entry_staged_local.is_some() {
                                            this.git_unstage_file_in(&repo_unstage_root, &rel_unstage);
                                        } else {
                                            this.git_stage_file_in(&repo_stage_root, &rel_stage);
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(if entry.staged.is_some() { "−" } else { "+" }),
                        )
                        .child(div().w(px(12.0)).text_size(px(11.0)).text_color(st_col).child(st_ch)),
                );
            }
            col = col.child(repo_changes);
        }
    }

    // 2. Commit Message + [✨] [✓ Commit] [↑] [↓] + [⇄ Review changes] for the ACTIVE repository
    col = col.child(
        v_flex()
            .p(px(10.0))
            .gap(px(7.0))
            .border_b_1()
            .border_color(t.border_hairline)
            .child(
                div()
                    .w_full()
                    .min_h(px(44.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(6.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(if focused { palette.primary } else { t.border_subtle })
                    .cursor_text()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.input_target = InputTarget::GitCommitMsg;
                            cx.notify();
                        }),
                    )
                    .text_size(px(12.0))
                    .text_color(if ws.git_commit_draft.is_empty() {
                        t.text_muted
                    } else {
                        t.text_primary
                    })
                    .child(if ws.git_commit_draft.is_empty() {
                        if focused {
                            "│ Message (Ctrl+Enter to commit)".to_string()
                        } else {
                            "Message (Ctrl+Enter to commit)".to_string()
                        }
                    } else if focused {
                        format!("{}│", ws.git_commit_draft)
                    } else {
                        ws.git_commit_draft.clone()
                    }),
            )
            .child(
                h_flex()
                    .gap(px(5.0))
                    .child(
                        h_flex()
                            .size(px(28.0))
                            .justify_center()
                            .items_center()
                            .rounded(px(6.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(t.accent_secondary))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.git_commit_draft = git_ui::suggest_commit_message_from_repo(
                                        std::path::Path::new(&this.project_path),
                                        &this.git_changes,
                                    );
                                    this.input_target = InputTarget::GitCommitMsg;
                                    cx.notify();
                                }),
                            )
                            .child(
                                svg()
                                    .path("fluxicon/sparkles.svg")
                                    .size(px(14.0))
                                    .text_color(t.accent_secondary),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .h(px(28.0))
                            .justify_center()
                            .items_center()
                            .rounded(px(6.0))
                            .bg(if ws.git_commit_draft.trim().is_empty() {
                                t.bg_elevated
                            } else {
                                t.accent_button
                            })
                            .border_1()
                            .border_color(if ws.git_commit_draft.trim().is_empty() {
                                t.border_subtle
                            } else {
                                palette.primary
                            })
                            .text_size(px(12.0))
                            .text_color(if ws.git_commit_draft.trim().is_empty() {
                                t.text_secondary
                            } else {
                                t.text_on_accent
                            })
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.git_commit_async(cx);
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr(if ws.committing { "Committing…" } else if ws.git_changes.iter().any(|item| item.staged.is_some()) { "✓ Commit" } else { "✓ Commit All" })),
                        ),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap(px(5.0))
                    .child(
                        h_flex()
                            .flex_1()
                            .h(px(26.0))
                            .gap(px(5.0))
                            .justify_center()
                            .items_center()
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_hairline)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary).text_color(t.text_primary))
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.git_pull_or_push_async("pull", cx);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("↓ Pull")),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .h(px(26.0))
                            .gap(px(5.0))
                            .justify_center()
                            .items_center()
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_hairline)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary).text_color(t.text_primary))
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.git_pull_or_push_async("push", cx);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("↑ Push")),
                    )
                    .child(
                        h_flex()
                            .h(px(26.0))
                            .px(px(9.0))
                            .justify_center()
                            .items_center()
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_hairline)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary).text_color(t.text_primary))
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    if let Some((path, staged)) = this.git_changes.iter()
                                        .find_map(|change| change.working.as_ref().map(|_| (change.path.clone(), false))
                                            .or_else(|| change.staged.as_ref().map(|_| (change.path.clone(), true))))
                                    {
                                        this.open_git_diff_review(&path, staged);
                                    } else {
                                        this.open_visual_git_graph_tab();
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("⇄ Diff")),
                    ),
            )
            .child(div().cursor_pointer().text_size(px(11.0)).text_color(palette.primary)
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                    this.run_terminal_command_async("gh pr create --web".to_string(), cx);
                    cx.notify();
                })).child("New pull request"))
            .child({
                let mut row = h_flex().w_full().gap(px(4.0)).items_center();
                for br in std::iter::once(&ws.git_branch)
                    .chain(ws.git_branches.iter().filter(|br| *br != &ws.git_branch))
                    .filter(|br| !br.is_empty())
                    .take(3)
                {
                    let is_cur = br == &ws.git_branch;
                    let br_click = br.clone();
                    row = row.child(
                        div()
                            .h(px(22.0))
                            .px(px(7.0))
                            .rounded(px(4.0))
                            .bg(if is_cur { palette.subtle_bg } else { t.bg_editor })
                            .border_1()
                            .border_color(if is_cur { palette.primary } else { t.border_hairline })
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .text_size(px(10.0))
                            .text_color(if is_cur { palette.primary } else { t.text_muted })
                            .hover(|s| s.border_color(palette.primary).text_color(t.text_primary))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    if this.git_branch != br_click {
                                        this.git_checkout_branch_action(&br_click);
                                        cx.notify();
                                    }
                                }),
                            )
                            .child(br.clone()),
                    );
                }
                row.child(div().flex_1())
                    .child(
                        div()
                            .h(px(22.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .bg(t.bg_editor)
                            .border_1()
                            .border_color(t.border_hairline)
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .text_size(px(10.0))
                            .text_color(t.text_secondary)
                            .hover(|s| s.border_color(t.accent_secondary).text_color(t.text_primary))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.git_stash_action(false);
                                    cx.notify();
                                }),
                            )
                            .child("Stash"),
                    )
                    .child(
                        div()
                            .h(px(22.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .bg(t.bg_editor)
                            .border_1()
                            .border_color(t.border_hairline)
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .text_size(px(10.0))
                            .text_color(t.text_secondary)
                            .hover(|s| s.border_color(t.accent_emerald).text_color(t.text_primary))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.git_stash_action(true);
                                    cx.notify();
                                }),
                            )
                            .child("Pop"),
                    )
            }),
    );

    // 3. VS Code-grade Staged Changes + Working Changes + History inside ONE real scrollable body!
    let mut scroll_body = v_flex()
        .id("source-control-scroll")
        .flex_1()
        .w_full()
        .min_h_0()
        .overflow_y_scroll();

    let staged_entries: Vec<&git_ui::GitStatusEntry> =
        ws.git_changes.iter().filter(|e| e.staged.is_some()).collect();
    let unstaged_entries: Vec<&git_ui::GitStatusEntry> =
        ws.git_changes.iter().filter(|e| e.working.is_some() || e.staged.is_none()).collect();

    if !staged_entries.is_empty() {
        let mut staged_box = v_flex()
            .w_full()
            .flex_shrink_0()
            .px(px(10.0))
            .py(px(5.0))
            .gap(px(2.0))
            .border_b_1()
            .border_color(t.border_hairline)
            .child(
                h_flex()
                    .h(px(22.0))
                    .justify_between()
                    .items_center()
                    .child(
                        h_flex()
                            .gap(px(5.0))
                            .items_center()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.git_staged_open = !this.git_staged_open;
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(if ws.git_staged_open { "▾" } else { "▸" }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child(i18n::tr("STAGED CHANGES")),
                            )
                            .child(
                                div()
                                    .px(px(5.0))
                                    .rounded(px(8.0))
                                    .bg(t.bg_elevated)
                                    .text_size(px(10.0))
                                    .text_color(t.accent_emerald)
                                    .child(format!("{}", staged_entries.len())),
                            ),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .text_size(px(12.0))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.git_unstage_all();
                                    cx.notify();
                                }),
                            )
                            .child("−"),
                    ),
            );
        if ws.git_staged_open {
            for row in scm_tree_rows(&staged_entries, "staged", &ws.git_collapsed_folders) {
                let Some(entry) = row.entry else {
                    let key = format!("staged:{}", row.path);
                    let open = !ws.git_collapsed_folders.contains(&key);
                    staged_box = staged_box.child(
                        h_flex().h(px(24.0)).pl(px(4.0 + 12.0 * row.depth as f32))
                            .gap(px(5.0)).items_center().cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                                if !this.git_collapsed_folders.insert(key.clone()) {
                                    this.git_collapsed_folders.remove(&key);
                                }
                                cx.notify();
                            }))
                            .child(div().text_size(px(11.0)).text_color(t.text_muted).child(if open { "▾" } else { "▸" }))
                            .child(div().text_size(px(12.0)).text_color(t.text_secondary).child(row.name))
                    );
                    continue;
                };
                let rel = entry.path.clone();
                let rel_unstage = entry.path.clone();
                let (st_ch, st_col) = match entry.staged {
                    Some(git_ui::GitFileStatus::Conflicted) => ("!", t.accent_danger),
                    Some(git_ui::GitFileStatus::Renamed) => ("R", t.accent_secondary),
                    Some(git_ui::GitFileStatus::Deleted) => ("D", t.accent_danger),
                    Some(git_ui::GitFileStatus::Added) => ("A", t.accent_emerald),
                    _ => ("M", t.accent_secondary),
                };
                staged_box = staged_box.child(
                    h_flex()
                        .h(px(24.0))
                        .pl(px(16.0 + 12.0 * row.depth as f32))
                        .pr(px(4.0))
                        .gap(px(6.0))
                        .items_center()
                        .rounded(px(4.0))
                        .hover(|s| s.bg(t.bg_elevated))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.open_git_diff_review(&rel, true);
                                        cx.notify();
                                    }),
                                )
                                .child(row.name),
                        )
                        .child(
                            div()
                                .px(px(4.0))
                                .rounded(px(3.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(t.bg_popover))
                                .text_size(px(12.0))
                                .text_color(t.text_muted)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.git_unstage_file(&rel_unstage);
                                        cx.notify();
                                    }),
                                )
                                .child("−"),
                        )
                        .child(div().w(px(12.0)).text_size(px(11.0)).text_color(st_col).child(st_ch)),
                );
            }
        }
        scroll_body = scroll_body.child(staged_box);
    }

    let mut changes_box = v_flex()
        .w_full()
        .flex_shrink_0()
        .px(px(10.0))
        .py(px(6.0))
        .gap(px(2.0))
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .h(px(22.0))
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(5.0))
                        .items_center()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.git_changes_open = !this.git_changes_open;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(if ws.git_changes_open { "▾" } else { "▸" }),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(i18n::tr("CHANGES")),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .rounded(px(8.0))
                                .bg(t.bg_elevated)
                                .text_size(px(10.0))
                                .text_color(t.text_secondary)
                                .child(format!("{}", unstaged_entries.len())),
                        ),
                )
                .child(
                    div()
                        .px(px(5.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(13.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.run_terminal_command_async("git add -A -- .".to_string(), cx);
                                cx.notify();
                            }),
                        )
                        .child("+"),
                ),
        );

    if let Some(pending) = &ws.git_discard_pending {
        let confirmed = pending.clone();
        changes_box = changes_box.child(
            v_flex().p(px(7.0)).gap(px(5.0)).rounded(px(4.0)).bg(t.bg_elevated)
                .child(div().text_size(px(11.0)).text_color(t.text_primary).child(format!("Discard changes in {pending}? This cannot be undone.")))
                .child(h_flex().gap(px(12.0))
                    .child(div().cursor_pointer().text_size(px(11.0)).text_color(t.text_secondary)
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                            this.git_discard_pending = None;
                            cx.notify();
                        })).child("Cancel"))
                    .child(div().cursor_pointer().text_size(px(11.0)).text_color(t.accent_danger)
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                            this.git_discard_file(&confirmed);
                            cx.notify();
                        })).child("Discard")))
        );
    }
    if ws.git_changes_open {
        for row in scm_tree_rows(&unstaged_entries, "working", &ws.git_collapsed_folders) {
            let Some(entry) = row.entry else {
                let key = format!("working:{}", row.path);
                let open = !ws.git_collapsed_folders.contains(&key);
                changes_box = changes_box.child(
                    h_flex().h(px(24.0)).pl(px(4.0 + 12.0 * row.depth as f32))
                        .gap(px(5.0)).items_center().cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                            if !this.git_collapsed_folders.insert(key.clone()) {
                                this.git_collapsed_folders.remove(&key);
                            }
                            cx.notify();
                        }))
                        .child(div().text_size(px(11.0)).text_color(t.text_muted).child(if open { "▾" } else { "▸" }))
                        .child(div().text_size(px(12.0)).text_color(t.text_secondary).child(row.name))
                );
                continue;
            };
            let rel = entry.path.clone();
            let rel_stage = entry.path.clone();
            let rel_discard = entry.path.clone();
            let (st_ch, st_col) = match (entry.staged, entry.working) {
                (Some(git_ui::GitFileStatus::Conflicted), _)
                | (_, Some(git_ui::GitFileStatus::Conflicted)) => ("!", t.accent_danger),
                (Some(git_ui::GitFileStatus::Renamed), _)
                | (_, Some(git_ui::GitFileStatus::Renamed)) => ("R", t.accent_secondary),
                (Some(git_ui::GitFileStatus::Deleted), _)
                | (_, Some(git_ui::GitFileStatus::Deleted)) => ("D", t.accent_danger),
                (_, Some(git_ui::GitFileStatus::Untracked)) => ("U", t.accent_emerald),
                (_, Some(git_ui::GitFileStatus::Added)) => ("A", t.accent_emerald),
                _ => ("M", t.accent_secondary),
            };
            changes_box = changes_box.child(
                h_flex()
                    .h(px(24.0))
                    .pl(px(16.0 + 12.0 * row.depth as f32))
                    .pr(px(4.0))
                    .gap(px(5.0))
                    .items_center()
                    .rounded(px(4.0))
                    .hover(|s| s.bg(t.bg_elevated))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.open_git_diff_review(&rel, false);
                                    cx.notify();
                                }),
                            )
                            .child(row.name),
                    )
                    .child(
                        div()
                            .px(px(4.0))
                            .rounded(px(3.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_popover).text_color(t.accent_danger))
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.git_discard_pending = Some(rel_discard.clone());
                                    cx.notify();
                                }),
                            )
                            .child("↺"),
                    )
                    .child(
                        div()
                            .px(px(4.0))
                            .rounded(px(3.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_popover).text_color(t.text_primary))
                            .text_size(px(12.0))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.git_stage_file(&rel_stage);
                                    cx.notify();
                                }),
                            )
                            .child("+"),
                    )
                    .child(
                        div()
                            .w(px(12.0))
                            .text_size(px(11.0))
                            .text_color(st_col)
                            .child(st_ch),
                    ),
            );
        }
    }
    scroll_body = scroll_body.child(changes_box);

    // 4. INLINE Visual Git Commit Graph (`History`) right inside Source Control sidebar
    let mut history_box = v_flex()
        .w_full()
        .flex_shrink_0()
        .px(px(10.0))
        .py(px(6.0))
        .gap(px(1.0))
        .child(
            div()
                .pb(px(4.0))
                .text_size(px(11.5))
                .text_color(t.text_secondary)
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                    this.git_history_open = !this.git_history_open;
                    cx.notify();
                }))
                .child(format!("{} History ({})", if ws.git_history_open { "▾" } else { "▸" }, ws.git_history_commits.len())),
        );

    let lane_colors = [t.accent_primary, t.accent_emerald, t.accent_secondary];
    let visible_count = if ws.git_history_open { ws.git_history_commits.len().min(8) } else { 0 };
    let visible_commits = &ws.git_history_commits[..visible_count];
    let connections = git_ui::graph::graph_row_connections(visible_commits);
    for (ci, c) in visible_commits.iter().enumerate() {
        let dot_col = theme_core::parse_hex_rgba(&c.color_hex)
            .unwrap_or(lane_colors[c.lane % lane_colors.len()]);
        let is_head = c.refs.iter().any(|reference| reference == &format!("HEAD -> {}", ws.git_branch));
        let sha_click = c.sha.clone();
        let mut rails = div().relative().w(px(50.0)).h(px(24.0)).flex_shrink_0();
        for &lane in &connections[ci].rails {
            if lane >= 3 { continue; }
            let color = theme_core::parse_hex_rgba(git_ui::graph::GRAPH_LANE_HEX[lane % 6])
                .unwrap_or(t.accent_primary);
            rails = rails.child(div().absolute().left(px(lane as f32 * 14.0 + 6.0))
                .top(px(0.0)).w(px(2.0)).h_full().bg(color));
        }
        for &(from, to) in &connections[ci].bridges {
            if from >= 3 || to >= 3 { continue; }
            rails = rails.child(div().absolute().left(px(from.min(to) as f32 * 14.0 + 7.0))
                .top(px(11.0)).w(px(from.abs_diff(to) as f32 * 14.0)).h(px(2.0)).bg(dot_col));
        }
        if c.lane < 3 {
            rails = rails.child(div().absolute().left(px(c.lane as f32 * 14.0 + 2.0))
                .top(px(7.0)).size(px(10.0)).rounded(px(5.0)).bg(dot_col));
        }
        history_box = history_box.child(
            h_flex()
                .h(px(24.0))
                .w_full()
                .gap(px(4.0))
                .items_center()
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.open_git_commit_inspect(&sha_click);
                        cx.notify();
                    }),
                )
                .child(rails)
                .child(if is_head {
                    h_flex()
                        .flex_1()
                        .gap(px(5.0))
                        .overflow_hidden()
                        .items_center()
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(3.0))
                                .bg(palette.subtle_bg)
                                .text_size(px(10.0))
                                .text_color(palette.primary)
                                .child(ws.git_branch.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .child(c.subject.clone()),
                        )
                } else {
                    h_flex().flex_1().overflow_hidden().child(
                        div()
                            .overflow_hidden()
                            .text_size(px(11.0))
                            .text_color(t.text_secondary)
                            .child(c.subject.clone()),
                    )
                })
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .child(c.short_sha.clone()),
                ),
        );
    }
    if ws.git_history_open && ws.git_history_commits.len() > visible_count {
        history_box = history_box.child(div().py(px(5.0)).cursor_pointer()
            .text_size(px(11.0)).text_color(palette.primary)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                this.open_visual_git_graph_tab();
                cx.notify();
            })).child("Open full Git Graph…"));
    }
    scroll_body = scroll_body.child(history_box);
    col.child(scroll_body)
}

/// VS Code-parity Run & Debug Sidebar:
/// Launch configuration selector + green Play button, active Debug Toolbar (Continue/Step/Restart/Stop),
/// collapsible VARIABLES / WATCH / CALL STACK / BREAKPOINTS sections, plus Workspace Tasks & Tests.
fn render_debug_tests_body(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let active_cfg = ws.debug_config_name().to_string();

    let mut col = v_flex()
        .id("debug-sidebar-scroll")
        .flex_1()
        .w_full()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(10.0))
        .gap(px(8.0));

    // 1. Launch bar: [▶] [Config Dropdown]
    col = col.child(
        h_flex()
            .w_full()
            .gap(px(6.0))
            .items_center()
            .child(
                h_flex()
                    .size(px(28.0))
                    .justify_center()
                    .items_center()
                    .rounded(px(5.0))
                    .bg(t.accent_emerald)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.start_real_debug_session(cx);
                            cx.notify();
                        }),
                    )
                    .child(svg().path("fluxicon/play.svg").size(px(13.0)).text_color(t.bg_void)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.0))
                    .px(px(8.0))
                    .justify_between()
                    .items_center()
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.border_subtle)
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            if !this.debug_running {
                                this.debug_config_idx = (this.debug_config_idx + 1) % this.debug_config_count();
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.5))
                            .text_color(t.text_primary)
                            .child(active_cfg.clone()),
                    )
                    .child(
                        svg()
                            .path("fluxicon/chevron-down.svg")
                            .size(px(12.0))
                            .text_color(t.text_muted),
                    ),
            ),
    );

    // 2. VS Code Debug Toolbar (Continue, Step Over, Step Into, Step Out, Restart, Stop)
    if ws.debug_running {
        let dbg_btn = |lbl: &'static str, col_t: Rgba, action: u8, cx: &mut Context<NakrothRootWindow>| {
            div()
                .px(px(6.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .bg(t.bg_elevated)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_popover))
                .text_size(px(11.0))
                .text_color(col_t)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        match action {
                            0..=3 => {
                                if let Some(dap) = &mut this.dap_client {
                                    let request = match action {
                                        0 if this.debug_paused => dap.continue_exec(),
                                        0 => dap.pause(),
                                        1 if this.debug_paused => dap.step_over(),
                                        2 if this.debug_paused => dap.step_into(),
                                        3 if this.debug_paused => dap.step_out(),
                                        _ => {
                                            this.debug_console_lines.push("Pause execution before stepping.".into());
                                            cx.notify();
                                            return;
                                        }
                                    };
                                    if let Err(error) = request {
                                        this.debug_console_lines.push(format!("Debug request failed: {error}"));
                                    }
                                }
                            }
                            4 => {
                                this.stop_real_debug_session();
                                this.start_real_debug_session(cx);
                            }
                            5 => {
                                this.stop_real_debug_session();
                            }
                            _ => {}
                        }
                        cx.notify();
                    }),
                )
                .child(lbl)
        };
        col = col.child(
            h_flex()
                .w_full()
                .p(px(4.0))
                .gap(px(4.0))
                .rounded(px(6.0))
                .bg(t.bg_void)
                .border_1()
                .border_color(t.border_hairline)
                .justify_center()
                .child(dbg_btn(if ws.debug_paused { "▶" } else { "⏸" }, t.accent_emerald, 0, cx))
                .child(dbg_btn("↷", t.text_primary, 1, cx))
                .child(dbg_btn("↓", t.text_primary, 2, cx))
                .child(dbg_btn("↑", t.text_primary, 3, cx))
                .child(dbg_btn("↻", t.accent_secondary, 4, cx))
                .child(dbg_btn("■", t.accent_danger, 5, cx)),
        );
    }

    // Helper for collapsible VS Code Debug sections
    let sec_hdr = |title: &'static str, idx: usize, open: bool, badge: String, cx: &mut Context<NakrothRootWindow>| {
        h_flex()
            .w_full()
            .h(px(24.0))
            .px(px(4.0))
            .justify_between()
            .items_center()
            .border_t_1()
            .border_color(t.border_hairline)
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_elevated))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.debug_sections_open[idx] = !this.debug_sections_open[idx];
                    cx.notify();
                }),
            )
            .child(
                h_flex()
                    .gap(px(5.0))
                    .items_center()
                    .child(div().text_size(px(10.0)).text_color(t.text_muted).child(if open { "▾" } else { "▸" }))
                    .child(div().text_size(px(10.5)).text_color(t.text_secondary).child(title)),
            )
            .child(div().text_size(px(10.0)).text_color(t.text_muted).child(badge))
    };

    // 3. VARIABLES (real DAP locals when attached)
    col = col.child(sec_hdr("VARIABLES", 0, ws.debug_sections_open[0], format!("{}", ws.debug_variables.len()), cx));
    if ws.debug_sections_open[0] {
        let mut vars = v_flex().pl(px(12.0)).gap(px(2.0));
        if ws.debug_variables.is_empty() {
            vars = vars.child(div().text_size(px(11.0)).text_color(t.text_muted).child(if ws.debug_running {
                "Waiting for DAP pause / breakpoint...".to_string()
            } else {
                "Not running".to_string()
            }));
        } else {
            for (k, v) in ws.debug_variables.iter().take(20) {
                vars = vars.child(
                    h_flex()
                        .justify_between()
                        .gap(px(6.0))
                        .child(div().text_size(px(10.5)).text_color(t.text_secondary).child(k.clone()))
                        .child(div().text_size(px(10.5)).text_color(t.text_primary).child(v.clone())),
                );
            }
        }
        col = col.child(vars);
    }

    // 4. WATCH
    col = col.child(sec_hdr("WATCH", 1, ws.debug_sections_open[1], format!("{}", ws.debug_watches.len()), cx));
    if ws.debug_sections_open[1] {
        for (expr, val) in &ws.debug_watches {
            col = col.child(
                h_flex()
                    .pl(px(12.0))
                    .justify_between()
                    .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(expr.clone()))
                    .child(div().text_size(px(11.0)).text_color(t.text_primary).child(val.clone())),
            );
        }
    }

    // 5. CALL STACK (real DAP stack frames when paused)
    col = col.child(sec_hdr("CALL STACK", 2, ws.debug_sections_open[2], format!("{}", ws.debug_call_stack.len()), cx));
    if ws.debug_sections_open[2] {
        let mut frames = v_flex().pl(px(12.0)).gap(px(2.0));
        if ws.debug_call_stack.is_empty() {
            frames = frames.child(div().text_size(px(11.0)).text_color(t.text_muted).child(if ws.debug_running {
                format!("Running — {}", active_cfg)
            } else {
                "No active stack frames".to_string()
            }));
        } else {
            for f in ws.debug_call_stack.iter().take(16) {
                frames = frames.child(div().text_size(px(10.5)).text_color(t.text_primary).child(f.clone()));
            }
        }
        col = col.child(frames);
    }

    // 6. BREAKPOINTS (click + to add breakpoint at active editor line!)
    col = col.child(
        h_flex()
            .w_full()
            .items_center()
            .child(div().flex_1().child(sec_hdr("BREAKPOINTS", 3, ws.debug_sections_open[3], format!("{}", ws.debug_breakpoints.len()), cx)))
            .child(
                div()
                    .px(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .text_size(px(12.0))
                    .text_color(t.text_secondary)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            let (file, ln) = this
                                .active_tab_idx
                                .and_then(|i| this.open_tabs.get(i))
                                .map(|tab| {
                                    let row = match &tab.kind {
                                        crate::OpenDocumentKind::Code(ed) => ed.active_point().row + 1,
                                        _ => 1,
                                    };
                                    (tab.title.clone(), row)
                                })
                                .unwrap_or_else(|| ("main.rs".to_string(), 1));
                            this.debug_breakpoints.push((file, ln, true));
                            cx.notify();
                        }),
                    )
                    .child("+"),
            ),
    );
    if ws.debug_sections_open[3] {
        if ws.debug_breakpoints.is_empty() {
            col = col.child(
                div()
                    .pl(px(12.0))
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child(i18n::tr("Click + to add breakpoint at active editor line")),
            );
        } else {
            for (bp_idx, (file, ln, enabled)) in ws.debug_breakpoints.iter().enumerate() {
                let is_on = *enabled;
                col = col.child(
                    h_flex()
                        .pl(px(12.0))
                        .pr(px(4.0))
                        .h(px(22.0))
                        .justify_between()
                        .items_center()
                        .rounded(px(4.0))
                        .hover(|s| s.bg(t.bg_elevated))
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        if let Some(bp) = this.debug_breakpoints.get_mut(bp_idx) {
                                            bp.2 = !bp.2;
                                            cx.notify();
                                        }
                                    }),
                                )
                                .child(
                                    div()
                                        .w(px(7.0))
                                        .h(px(7.0))
                                        .rounded(px(4.0))
                                        .bg(if is_on { t.accent_danger } else { t.text_muted }),
                                )
                                .child(div().text_size(px(11.5)).text_color(t.text_primary).child(format!("{file}:{ln}"))),
                        )
                        .child(
                            div()
                                .px(px(4.0))
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .hover(|s| s.text_color(t.accent_danger))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        if bp_idx < this.debug_breakpoints.len() {
                                            this.debug_breakpoints.remove(bp_idx);
                                            cx.notify();
                                        }
                                    }),
                                )
                                .child("×"),
                        ),
                );
            }
        }
    }

    // 7. Workspace Tasks & Discovered Tests
    col = col.child(
        div()
            .pt(px(6.0))
            .border_t_1()
            .border_color(t.border_hairline)
            .text_size(px(10.5))
            .text_color(t.text_muted)
            .child(format!("WORKSPACE TASKS ({})", ws.workspace_tasks.len())),
    );
    for task in ws.workspace_tasks.iter().take(5) {
        let cmd_str = format!("{} {}", task.command, task.args.join(" "));
        col = col.child(
            h_flex()
                .h(px(26.0))
                .px(px(8.0))
                .justify_between()
                .items_center()
                .rounded(px(5.0))
                .bg(t.bg_elevated)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_popover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.run_terminal_command_async(cmd_str.clone(), cx);
                        cx.notify();
                    }),
                )
                .child(div().text_size(px(11.5)).text_color(t.text_primary).child(task.label.clone()))
                .child(svg().path("fluxicon/play.svg").size(px(12.0)).text_color(t.accent_emerald)),
        );
    }

    col = col.child(
        div()
            .pt(px(4.0))
            .text_size(px(10.5))
            .text_color(t.text_muted)
            .child(format!("DISCOVERED TESTS ({})", ws.discovered_tests.len())),
    );
    for test in ws.discovered_tests.iter().take(10) {
        let name = test.name.clone();
        col = col.child(
            h_flex()
                .h(px(24.0))
                .px(px(8.0))
                .justify_between()
                .items_center()
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.run_terminal_command_async(format!("cargo test --workspace {name}"), cx);
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(11.5))
                        .text_color(t.text_primary)
                        .child(test.name.clone()),
                )
                .child(div().text_size(px(10.5)).text_color(t.accent_emerald).child("▶")),
        );
    }

    div()
        .flex_1()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .child(col)
}

/// Live AI Agent Todos Panel: synced directly with AI `TodoWrite` tool events when the agent works!
fn render_todo_body(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let focused = ws.input_target == InputTarget::TodoInput;
    let (done, total) = ws.todo_board.progress_counts();

    let mut col = v_flex().flex_1().w_full().min_h_0().overflow_hidden();

    col = col.child(
        h_flex()
            .h(px(34.0))
            .w_full()
            .px(px(12.0))
            .justify_between()
            .items_center()
            .border_b_1()
            .border_color(t.border_hairline)
            .child(
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_primary)
                            .child(i18n::tr("AI Todos")),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .rounded(px(8.0))
                            .bg(t.bg_elevated)
                            .text_size(px(10.5))
                            .text_color(t.text_secondary)
                            .child(format!("{done}/{total}")),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        h_flex()
                            .px(px(6.0))
                            .py(px(2.5))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.clear_completed_todos();
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Clear completed")),
                    )
                    .child(
                        h_flex()
                            .size(px(22.0))
                            .justify_center()
                            .items_center()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.todo_input_open = !this.todo_input_open;
                                    if this.todo_input_open {
                                        this.input_target = InputTarget::TodoInput;
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(
                                svg()
                                    .path("fluxicon/plus.svg")
                                    .size(px(14.0))
                                    .text_color(t.text_secondary),
                            ),
                    ),
            ),
    );

    let mut body = v_flex().id("shared-todo-list").flex_1().w_full().min_h_0().p(px(12.0)).gap(px(8.0)).overflow_y_scroll();
    if !ws.todo_error.is_empty() {
        body = body.child(div().text_size(px(12.0)).text_color(t.accent_danger).child(ws.todo_error.clone()));
    }
    body = body.child(div().text_size(px(11.0)).text_color(t.text_muted)
        .child(i18n::tr("Shared with all agents through .nakroth/todos.md")));

    if total > 0 {
        let pct = ((done as f32 / total as f32) * 100.0).clamp(0.0, 100.0);
        body = body.child(
            div()
                .w_full()
                .h(px(4.0))
                .rounded(px(2.0))
                .bg(t.bg_elevated)
                .overflow_hidden()
                .child(div().h_full().w(gpui::relative(pct / 100.0)).bg(t.accent_emerald)),
        );
    }

    if ws.todo_input_open {
        body = body.child(
            h_flex()
                .px(px(10.0))
                .h(px(30.0))
                .rounded(px(6.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(if focused { palette.primary } else { t.border_subtle })
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::TodoInput;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(if ws.todo_draft.is_empty() {
                            t.text_muted
                        } else {
                            t.text_primary
                        })
                        .child(if ws.todo_draft.is_empty() {
                            "+ Add AI task (Enter)...".to_string()
                        } else if focused {
                            format!("{}│", ws.todo_draft)
                        } else {
                            ws.todo_draft.clone()
                        }),
                ),
        );
    }

    if ws.todo_board.items.is_empty() {
        body = body.child(
            v_flex()
                .p(px(12.0))
                .rounded(px(7.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_hairline)
                .gap(px(5.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .child(i18n::tr("Waiting for AI Agent Todos")),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Agents can read and update .nakroth/todos.md. Add a task, send it to the selected agent, or insert it into the active terminal.")),
                ),
        );
    } else {
        for item in &ws.todo_board.items {
            let id_c = item.id.clone();
            let send_id = item.id.clone();
            let terminal_id = item.id.clone();
            let (glyph, col_badge, st_txt) = match item.status {
                TodoStatus::Pending => ("○", t.text_muted, "Pending"),
                TodoStatus::InProgress => ("◉", t.accent_secondary, "Working"),
                TodoStatus::Completed => ("✓", t.accent_emerald, "Done"),
                TodoStatus::Blocked => ("!", t.accent_danger, "Blocked"),
            };
            body = body.child(
                v_flex()
                    .w_full()
                    .p(px(8.0))
                    .gap(px(3.0))
                    .rounded(px(6.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_hairline)
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.toggle_shared_todo(&id_c);
                            cx.notify();
                        }),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(7.0))
                            .items_start()
                            .child(div().text_size(px(12.5)).text_color(col_badge).child(glyph))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.0))
                                    .text_color(if item.status == TodoStatus::Completed {
                                        t.text_muted
                                    } else {
                                        t.text_primary
                                    })
                                    .child(item.title.clone()),
                            )
                            .child(div().text_size(px(10.0)).text_color(col_badge).child(i18n::tr(st_txt))),
                    )
                    .child(h_flex().gap(px(10.0))
                        .child(div().text_size(px(11.0)).text_color(palette.primary).cursor_pointer()
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.prepare_todo_prompt(&send_id, false, cx);
                                cx.notify();
                            })).child(i18n::tr("Send to agent")))
                        .child(div().text_size(px(11.0)).text_color(t.text_secondary).cursor_pointer()
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.prepare_todo_prompt(&terminal_id, true, cx);
                                cx.notify();
                            })).child(i18n::tr("Insert in terminal")))),
            );
        }
    }
    col.child(body)
}

fn render_skills_mcp_body(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let mcp_on = ws.mcp_broker.stdio_bridge_enabled;
    let mut col = v_flex().flex_1().w_full().p(px(10.0)).gap(px(8.0)).overflow_hidden();

    col = col
        .child(
            h_flex()
                .h(px(34.0))
                .px(px(10.0))
                .justify_between()
                .rounded(px(6.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(if mcp_on { t.accent_emerald } else { t.border_subtle })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.toggle_mcp_stdio_bridge();
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .child(i18n::tr("MCP Client Broker (stdio)")),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(if mcp_on { t.accent_emerald } else { t.text_muted })
                        .child(if mcp_on { "ACTIVE" } else { "OFF" }),
                ),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(t.text_secondary)
                .child(i18n::tr("Prompt Recipes (click to run)")),
        );

    for r in agent_skills::builtin_recipes() {
        let tmpl = r.template.clone();
        col = col.child(
            h_flex()
                .h(px(30.0))
                .px(px(10.0))
                .justify_between()
                .rounded(px(5.0))
                .bg(t.bg_elevated)
                .cursor_pointer()
                .hover(|s| s.border_1().border_color(t.accent_primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.active_thread.draft_input = tmpl.clone();
                        this.send_ai_prompt(cx);
                        cx.notify();
                    }),
                )
                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(r.title))
                .child(div().text_size(px(11.0)).text_color(t.accent_primary).child(r.slash_command)),
        );
    }

    col = col.child(
        div()
            .mt(px(4.0))
            .text_size(px(12.0))
            .text_color(t.text_secondary)
            .child(format!("Discovered SKILL.md ({})", ws.loaded_skills.len())),
    );
    for sk in ws.loaded_skills.iter().take(10) {
        col = col.child(
            div()
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(4.0))
                .bg(t.bg_editor)
                .text_size(px(11.5))
                .text_color(t.text_primary)
                .child(sk.name.clone()),
        );
    }
    v_flex().flex_1().w_full().min_h_0().overflow_hidden().child(col)
}

pub fn render_extensions_body(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let focused = ws.input_target == InputTarget::ExtensionSearch;
    let q = ws.extension_search_query.trim().to_ascii_lowercase();

    // FluxCode-grade VS Code Marketplace + Real Official Logos (`gpui::img`) + Detail Preview + Real VSIX Install!
    let mut col = v_flex()
        .flex_1()
        .w_full()
        .h_full()
        .min_h_0()
        .py(px(8.0))
        .gap(px(6.0))
        .overflow_hidden();

    // Row 1: Search Marketplace input + Search trigger
    col = col
        .child(
            h_flex()
                .mx(px(10.0))
                .h(px(28.0))
                .px(px(8.0))
                .gap(px(6.0))
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(if focused { palette.primary } else { t.border_subtle })
                .items_center()
                .child(
                    svg()
                        .path("fluxicon/search.svg")
                        .size(px(13.0))
                        .text_color(t.text_muted),
                )
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .cursor_text()
                        .text_size(px(12.0))
                        .text_color(if ws.extension_search_query.is_empty() {
                            t.text_muted
                        } else {
                            t.text_primary
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.input_target = InputTarget::ExtensionSearch;
                                cx.notify();
                            }),
                        )
                        .child(if ws.extension_search_query.is_empty() {
                            if focused {
                                "│ Search VS Code Marketplace (Enter)…".to_string()
                            } else {
                                "Search VS Code Marketplace…".to_string()
                            }
                        } else if focused {
                            format!("{}│", ws.extension_search_query)
                        } else {
                            ws.extension_search_query.clone()
                        }),
                )
                .child(
                    div()
                        .px(px(5.0))
                        .py(px(1.5))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_popover))
                        .text_size(px(10.0))
                        .text_color(palette.primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.ext_tab_installed = false;
                                this.fetch_marketplace_async(cx);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Go")),
                ),
        )
        // Row 1b: 1-Click Curated Marketplace Category Chips
        .child({
            let mut cat_row = h_flex().mx(px(10.0)).gap(px(4.0)).flex_wrap().items_center();
            for (lbl, q_str, cat_opt) in [
                ("Popular", "", None),
                ("Themes", "", Some("Themes")),
                ("Icons", "icon theme", None),
                ("Web/TS", "prettier eslint tailwind", None),
                ("Rust", "rust-analyzer", None),
                ("Python", "python", None),
                ("Git", "gitlens", None),
                ("Formatters", "", Some("Formatters")),
            ] {
                let is_act = ws.ext_category.as_deref() == cat_opt
                    && ws.extension_search_query.eq_ignore_ascii_case(q_str);
                let q_s = q_str.to_string();
                let c_o = cat_opt.map(str::to_string);
                cat_row = cat_row.child(
                    div()
                        .h(px(20.0))
                        .px(px(6.0))
                        .rounded(px(4.0))
                        .bg(if is_act { gpui::rgba(0x23232cff) } else { t.bg_editor })
                        .border_1()
                        .border_color(if is_act { t.accent_emerald } else { t.border_hairline })
                        .cursor_pointer()
                        .hover(|s| s.border_color(t.border_subtle))
                        .flex()
                        .items_center()
                        .text_size(px(9.5))
                        .text_color(if is_act { t.text_primary } else { t.text_muted })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.ext_tab_installed = false;
                                this.extension_search_query = q_s.clone();
                                this.ext_category = c_o.clone();
                                this.fetch_marketplace_async(cx);
                                cx.notify();
                            }),
                        )
                        .child(lbl),
                );
            }
            cat_row
        })
        // Row 2: [Marketplace] [Installed N]  |  [+ .vsix]
        .child(
            h_flex()
                .mx(px(10.0))
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .items_center()
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(2.5))
                                .rounded(px(4.0))
                                .bg(if !ws.ext_tab_installed {
                                    t.bg_elevated
                                } else {
                                    Rgba { a: 0.0, ..t.bg_panel }
                                })
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(if !ws.ext_tab_installed {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.ext_tab_installed = false;
                                        this.ext_scroll = 0;
                                        if this.marketplace_items.is_empty() && !this.ext_loading {
                                            this.fetch_marketplace_async(cx);
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Marketplace")),
                        )
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(2.5))
                                .rounded(px(4.0))
                                .bg(if ws.ext_tab_installed {
                                    t.bg_elevated
                                } else {
                                    Rgba { a: 0.0, ..t.bg_panel }
                                })
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(if ws.ext_tab_installed {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.ext_tab_installed = true;
                                        this.ext_scroll = 0;
                                        this.refresh_extension_catalog();
                                        cx.notify();
                                    }),
                                )
                                .child(format!("{} ({})",crate::extension_ui::extension_label("Installed"), ws.installed_ext_infos.len())),
                        ),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.5))
                        .rounded(px(4.0))
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.primary)
                        .cursor_pointer()
                        .hover(|s| s.bg(palette.primary).text_color(t.text_on_accent))
                        .text_size(px(10.5))
                        .text_color(palette.primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.install_vsix_via_dialog(cx);
                                cx.notify();
                            }),
                        )
                        .child("+ .vsix"),
                ),
        );

    if !ws.ext_tab_installed {
        // Row 3: Exact Sort + Category Filter Dropdown trigger (matching Image 3!)
        let sort_lbl = match ws.ext_sort {
            vsix_ext::MarketplaceSortBy::InstallCount => "Installs",
            vsix_ext::MarketplaceSortBy::Rating => "Rating",
            vsix_ext::MarketplaceSortBy::UpdatedDate => "Updated",
            vsix_ext::MarketplaceSortBy::Name => "Name",
            vsix_ext::MarketplaceSortBy::Relevance => "Relevance",
        };
        let cat_lbl = ws
            .ext_category
            .as_deref()
            .filter(|c| !c.is_empty())
            .unwrap_or("All categories");
        let fmt_total = |n: u64| -> String {
            let s = n.to_string();
            let mut out = String::new();
            for (i, ch) in s.chars().rev().enumerate() {
                if i > 0 && i % 3 == 0 {
                    out.push(',');
                }
                out.push(ch);
            }
            out.chars().rev().collect()
        };
        col = col.child(
            h_flex()
                .mx(px(10.0))
                .justify_between()
                .items_center()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .h(px(24.0))
                        .px(px(8.0))
                        .gap(px(6.0))
                        .rounded(px(5.0))
                        .bg(if ws.ext_filter_dropdown_open {
                            t.bg_popover
                        } else {
                            t.bg_elevated
                        })
                        .border_1()
                        .border_color(if ws.ext_filter_dropdown_open {
                            palette.primary
                        } else {
                            t.border_subtle
                        })
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.ext_filter_dropdown_open = !this.ext_filter_dropdown_open;
                                cx.notify();
                            }),
                        )
                        .child(div().text_size(px(11.0)).text_color(t.text_secondary).child("☰"))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .child(if cat_lbl == "All categories" {
                                    sort_lbl.to_string()
                                } else {
                                    format!("{sort_lbl} · {cat_lbl}")
                                }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/chevron-down.svg")
                                .size(px(11.0))
                                .text_color(t.text_muted),
                        ),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(if ws.ext_total_results > 0 {
                            format!("{} results", fmt_total(ws.ext_total_results))
                        } else {
                            String::new()
                        }),
                ),
        );

        if ws.ext_filter_dropdown_open {
            let mut menu = v_flex()
                .id("ext-filter-dropdown-scroll")
                .mx(px(10.0))
                .p(px(6.0))
                .max_h(px(330.0))
                .overflow_y_scroll()
                .rounded(px(7.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(t.border_subtle)
                .gap(px(2.0))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Sort by")),
                );
            for (sort_val, lbl) in [
                (vsix_ext::MarketplaceSortBy::InstallCount, "Installs"),
                (vsix_ext::MarketplaceSortBy::Rating, "Rating"),
                (vsix_ext::MarketplaceSortBy::UpdatedDate, "Updated"),
                (vsix_ext::MarketplaceSortBy::Name, "Name"),
            ] {
                let active = ws.ext_sort == sort_val;
                menu = menu.child(
                    h_flex()
                        .h(px(24.0))
                        .flex_shrink_0()
                        .px(px(8.0))
                        .gap(px(8.0))
                        .rounded(px(4.0))
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.ext_sort = sort_val;
                                this.ext_scroll = 0;
                                this.ext_filter_dropdown_open = false;
                                this.fetch_marketplace_async(cx);
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .w(px(12.0))
                                .text_size(px(11.0))
                                .text_color(palette.primary)
                                .child(if active { "✓" } else { "" }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(if active { t.text_primary } else { t.text_secondary })
                                .child(lbl),
                        ),
                );
            }
            menu = menu.child(div().my(px(4.0)).h(px(1.0)).w_full().flex_shrink_0().bg(t.border_hairline)).child(
                div()
                    .px(px(8.0))
                    .py(px(3.0))
                    .flex_shrink_0()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(i18n::tr("Category (22 VS Code Categories — Scrollable)")),
            );
            for cat in [
                "All categories",
                "Programming Languages",
                "Themes",
                "Icon Themes",
                "Snippets",
                "Linters",
                "Formatters",
                "Debuggers",
                "Keymaps",
                "AI",
                "Chat",
                "Data Science",
                "Machine Learning",
                "Notebooks",
                "Testing",
                "SCM Providers",
                "Extension Packs",
                "Language Packs",
                "Visualization",
                "Education",
                "Azure",
                "Other",
            ] {
                let active = (cat == "All categories" && ws.ext_category.is_none())
                    || ws.ext_category.as_deref() == Some(cat);
                menu = menu.child(
                    h_flex()
                        .h(px(24.0))
                        .flex_shrink_0()
                        .px(px(8.0))
                        .gap(px(8.0))
                        .rounded(px(4.0))
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.ext_category = if cat == "All categories" {
                                    None
                                } else {
                                    Some(cat.to_string())
                                };
                                this.ext_scroll = 0;
                                this.ext_filter_dropdown_open = false;
                                this.fetch_marketplace_async(cx);
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .w(px(12.0))
                                .text_size(px(11.0))
                                .text_color(palette.primary)
                                .child(if active { "✓" } else { "" }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(if active { t.text_primary } else { t.text_secondary })
                                .child(cat),
                        ),
                );
            }
            col = col.child(menu);
        }

        let mut list_inner = v_flex().w_full().pb(px(28.0));
        if ws.ext_loading && ws.marketplace_items.is_empty() {
            list_inner = list_inner.child(
                div()
                    .mx(px(10.0))
                    .py(px(14.0))
                    .text_size(px(11.5))
                    .text_color(t.text_muted)
                    .child(i18n::tr("Loading VS Code Marketplace extensions & logos…")),
            );
        } else if let Some(err) = &ws.ext_error {
            list_inner = list_inner.child(
                v_flex()
                    .mx(px(10.0))
                    .p(px(8.0))
                    .gap(px(6.0))
                    .rounded(px(6.0))
                    .bg(t.bg_elevated)
                    .child(div().text_size(px(11.0)).text_color(t.accent_danger).child(err.clone()))
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(5.0))
                            .bg(palette.subtle_bg)
                            .border_1()
                            .border_color(palette.primary)
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_panel))
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.fetch_marketplace_async(cx);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Retry Marketplace")),
                    ),
            );
        } else {
            for item in &ws.marketplace_items {
                let is_installed = ws
                    .installed_ext_infos
                    .iter()
                    .any(|ins| ins.id.eq_ignore_ascii_case(&item.id));
                let is_busy = ws.ext_installing_id.as_deref() == Some(item.id.as_str());
                let offline_unavailable = item.version == "latest" && item.vsix_url.is_none();
                let item_open = item.clone();
                let item_dl = item.clone();
                let id_uninst = item.id.clone();
                let installs_s = vsix_ext::market::format_install_count(item.installs);
                let ver_badge = if item.verified { " ✓" } else { "" };
                let meta_line = format!(
                    "{}{ver_badge}{}{}",
                    item.publisher_display,
                    if item.installs > 0 { format!(" · ↓ {installs_s}") } else { String::new() },
                    item.rating.map_or_else(String::new, |rating| {
                        let count = vsix_ext::market::format_install_count(item.rating_count);
                        format!(" · ★ {rating:.1} ({count})")
                    }),
                );

                let icon_el = if let Some(icon_p) = &item.local_icon_path {
                    gpui::img(icon_p.clone())
                        .size(px(36.0))
                        .rounded(px(6.0))
                        .object_fit(gpui::ObjectFit::Contain)
                        .into_any_element()
                } else {
                    h_flex()
                        .size(px(36.0))
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .justify_center()
                        .items_center()
                        .child(
                            svg()
                                .path("fluxicon/extensions.svg")
                                .size(px(16.0))
                                .text_color(t.text_secondary),
                        )
                        .into_any_element()
                };

                list_inner = list_inner.child(
                    h_flex()
                        .w_full()
                        .px(px(10.0))
                        .py(px(7.0))
                        .gap(px(9.0))
                        .items_start()
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.open_extension_detail_tab(item_open.clone(), cx);
                            }),
                        )
                        .child(icon_el)
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.0))
                                .overflow_hidden()
                                .child(
                                    h_flex()
                                        .w_full()
                                        .justify_between()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_size(px(12.0))
                                                .text_color(t.text_primary)
                                                .child(item.display_name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .px(px(8.0))
                                                .py(px(2.0))
                                                .rounded(px(4.0))
                                                .bg(if is_installed {
                                                    Rgba { a: 0.0, ..t.bg_panel }
                                                } else if is_busy {
                                                    t.bg_popover
                                                } else {
                                                    t.accent_secondary
                                                })
                                                .border_1()
                                                .border_color(if is_installed {
                                                    t.border_hairline
                                                } else {
                                                    t.accent_secondary
                                                })
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.88))
                                                .text_size(px(10.0))
                                                .text_color(if is_installed {
                                                    t.accent_emerald
                                                } else {
                                                    t.bg_void
                                                })
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _ev, _win, cx| {
                                                        cx.stop_propagation();
                                                        if is_installed {
                                                            this.uninstall_extension_id(&id_uninst);
                                                        } else if offline_unavailable {
                                                            this.fetch_marketplace_async(cx);
                                                        } else if !is_busy {
                                                            this.install_marketplace_item_async(
                                                                item_dl.clone(),
                                                                cx,
                                                            );
                                                        }
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(if is_busy {
                                                    "Installing…"
                                                } else if is_installed {
                                                    "Installed"
                                                } else if offline_unavailable {
                                                    "Retry"
                                                } else {
                                                    "Install"
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(10.5))
                                        .text_color(t.text_secondary)
                                        .child(item.description.clone()),
                                )
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(meta_line),
                                )
                                .child(
                                    h_flex()
                                        .w_full()
                                        .gap(px(4.0))
                                        .overflow_hidden()
                                        .children(item.categories.iter().take(3).map(|category| {
                                            div()
                                                .flex_shrink_0()
                                                .px(px(5.0))
                                                .py(px(1.0))
                                                .rounded(px(3.0))
                                                .bg(t.bg_elevated)
                                                .border_1()
                                                .border_color(t.border_hairline)
                                                .text_size(px(9.5))
                                                .text_color(t.text_secondary)
                                                .child(category.clone())
                                        })),
                                ),
                        ),
                );
            }
            if !ws.marketplace_items.is_empty()
                && (ws.marketplace_items.len() as u64) < ws.ext_total_results
            {
                list_inner = list_inner.child(
                    h_flex()
                        .w_full()
                        .px(px(10.0))
                        .pt(px(8.0))
                        .justify_center()
                        .child(
                            div()
                                .w_full()
                                .h(px(28.0))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .flex()
                                .justify_center()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.fetch_marketplace_next_page_async(cx);
                                    }),
                                )
                                .child(if ws.ext_loading {
                                    "Loading more (+100)…".to_string()
                                } else {
                                    format!(
                                        "Load more (+100) · {} / {}",
                                        ws.marketplace_items.len(),
                                        ws.ext_total_results
                                    )
                                }),
                        ),
                );
            }
        }
        col = col.child(
            div()
                .id("ext-marketplace-scroll")
                .flex_1()
                .w_full()
                .min_h_0()
                .overflow_y_scroll()
                .child(list_inner),
        );
    } else {
        let filtered: Vec<_> = ws
            .installed_ext_infos
            .iter()
            .filter(|e| {
                q.is_empty()
                    || e.display_name.to_ascii_lowercase().contains(&q)
                    || e.id.to_ascii_lowercase().contains(&q)
                    || e.publisher.to_ascii_lowercase().contains(&q)
            })
            .collect();

        let state = &ws.extension_updates;
        let busy = state.checking || state.installing || ws.ext_installing_id.is_some();
        let button = |label: String| {
            div().px(px(6.0)).py(px(3.0)).rounded(px(4.0)).text_size(px(11.0))
                .text_color(t.text_primary).bg(t.bg_elevated).border_1().border_color(t.border_subtle)
                .cursor_pointer().hover(|s| s.border_color(palette.primary)).child(label)
        };
        let mut actions = h_flex().flex_wrap().gap(px(5.0)).items_center();
        if !busy {
            actions = actions.child(button(crate::extension_ui::extension_label("Check updates")).on_mouse_down(
                MouseButton::Left, cx.listener(|this, _, _, cx| {
                    this.check_installed_updates(false, cx);
                    cx.notify();
                }),
            ));
            if state.available.iter().any(|u| ws.installed_ext_infos.iter().any(|ext| ext.id == u.id && ext.version == u.installed_version)) {
                actions = actions.child(button(crate::extension_ui::extension_label("Update all")).on_mouse_down(
                    MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.apply_extension_updates(None, cx);
                        cx.notify();
                    }),
                ));
            }
        }
        let enabled = if ws.settings.auto_update_extensions { "On" } else { "Off" };
        actions = actions.child(button(format!("{} · {enabled}",crate::extension_ui::extension_label("Auto-update"))).on_mouse_down(
            MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.toggle_extension_auto_update();
                cx.notify();
            }),
        ));
        let mut summary = v_flex().mx(px(10.0)).gap(px(4.0)).text_size(px(11.0))
            .text_color(t.text_secondary).child(actions);
        if !state.status.is_empty() {
            summary = summary.child(state.status.clone());
        }
        if state.available.iter().any(|u| !u.automatic) {
            summary = summary.child("Older installs require a manual update from Marketplace before auto-update applies.");
        }
        for error in &state.errors {
            summary = summary.child(div().text_color(t.accent_danger).child(error.clone()));
        }
        let mut inst_inner = v_flex().w_full().pb(px(24.0)).child(summary);
        if filtered.is_empty() {
            inst_inner = inst_inner.child(
                div()
                    .mx(px(10.0))
                    .py(px(14.0))
                    .text_size(px(11.5))
                    .text_color(t.text_muted)
                    .child(i18n::tr("No installed extensions yet. Install from Marketplace or click `+ .vsix`.")),
            );
        } else {
            for ext in filtered {
                let id_c = ext.folder_name.clone();
                let open_item = vsix_ext::market::MarketplaceExtensionItem {
                    id: ext.id.clone(),
                    publisher: ext.publisher.clone(),
                    publisher_display: ext.publisher.clone(),
                    verified: false,
                    name: ext.folder_name.clone(),
                    display_name: ext.display_name.clone(),
                    description: ext.description.clone(),
                    version: ext.version.clone(),
                    last_updated: String::new(),
                    installs: 0,
                    rating: None,
                    rating_count: 0,
                    icon_url: None,
                    vsix_url: None,
                    readme_url: None,
                    marketplace_url: format!(
                        "https://marketplace.visualstudio.com/items?itemName={}",
                        ext.id
                    ),
                    local_icon_path: ext.icon_path.clone(),
                    categories: vec!["Installed".to_string()],
                };
                let icon_el = if let Some(icon_p) = &ext.icon_path {
                    gpui::img(icon_p.clone())
                        .size(px(34.0))
                        .rounded(px(6.0))
                        .object_fit(gpui::ObjectFit::Contain)
                        .into_any_element()
                } else {
                    h_flex()
                        .size(px(34.0))
                        .rounded(px(6.0))
                        .bg(palette.subtle_bg)
                        .justify_center()
                        .items_center()
                        .child(
                            svg()
                                .path("fluxicon/tool-config.svg")
                                .size(px(16.0))
                                .text_color(palette.primary),
                        )
                        .into_any_element()
                };
                let first_theme = ext.contributed_themes.first().cloned();
                let first_icon_theme = ext.contributed_icon_themes.first().cloned();
                let has_webview_view = ws
                    .vsix_runtime
                    .installed_metas
                    .iter()
                    .find(|m| m.id.eq_ignore_ascii_case(&ext.id))
                    .is_some_and(|m| !m.js_disabled && !m.webview_views.is_empty());
                let mut action_btns = v_flex().gap(px(4.0)).items_end().flex_shrink_0();
                if !busy {
                    if let Some(update) = state.available.iter().find(|u| u.id == ext.id && u.installed_version == ext.version) {
                        let id = update.id.clone();
                        action_btns = action_btns.child(button(format!("{} {}",crate::extension_ui::extension_label("Update"), update.version))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.apply_extension_updates(Some(&id), cx);
                                cx.notify();
                            })));
                    }
                }
                if has_webview_view {
                    let ext_id_v = ext.id.clone();
                    action_btns = action_btns.child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(gpui::rgba(0x11241dff))
                            .border_1()
                            .border_color(t.accent_emerald)
                            .cursor_pointer()
                            .text_size(px(9.5))
                            .text_color(t.accent_emerald)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.open_extension_webview_for_ext(&ext_id_v);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("View ▶")),
                    );
                }
                if let Some((th_lbl, th_path)) = first_theme {
                    action_btns = action_btns.child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(palette.subtle_bg)
                            .border_1()
                            .border_color(palette.primary)
                            .cursor_pointer()
                            .text_size(px(10.0))
                            .text_color(palette.primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    if let Ok(raw) = crate::extension_ui::read_extension_theme(&th_path) {
                                        if let Ok(mut parsed) = theme_core::parse_external_theme_jsonc(&raw) {
                                            if parsed.name.trim().is_empty() {
                                                parsed.name = th_lbl.clone();
                                            }
                                            let tid = parsed.id.clone();
                                            this.themes.register(parsed);
                                            this.switch_theme(&tid);
                                        }
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Use Theme")),
                    );
                }
                if let Some((ith_id, _, _)) = first_icon_theme {
                    let is_active_icons = ws.settings.icon_pack == ith_id;
                    action_btns = action_btns.child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(if is_active_icons {
                                gpui::rgba(0x10b98124)
                            } else {
                                palette.subtle_bg
                            })
                            .border_1()
                            .border_color(if is_active_icons {
                                t.accent_emerald
                            } else {
                                palette.primary
                            })
                            .cursor_pointer()
                            .text_size(px(10.0))
                            .text_color(if is_active_icons {
                                t.accent_emerald
                            } else {
                                palette.primary
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.activate_icon_pack(&ith_id);
                                    cx.notify();
                                }),
                            )
                            .child(if is_active_icons { "Icons Active" } else { "Use Icons" }),
                    );
                }
                if vsix_ext::is_builtin(&ext.install_dir) {
                    action_btns=action_btns.child(div().text_size(px(11.)).text_color(t.text_secondary).child(crate::extension_ui::extension_label("Built-in")));
                } else {
                action_btns = action_btns.child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_popover).text_color(t.accent_danger))
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.uninstall_extension_id(&id_c);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Uninstall")),
                );
                }

                let contrib_meta = if !ext.contributed_icon_themes.is_empty() {
                    format!(
                        "{} · v{} · {} icon pack(s)",
                        ext.publisher,
                        ext.version,
                        ext.contributed_icon_themes.len()
                    )
                } else if !ext.contributed_themes.is_empty() {
                    format!("{} · v{} · {} theme(s)", ext.publisher, ext.version, ext.contributed_themes.len())
                } else if ext.contributed_grammars > 0 || ext.contributed_snippets > 0 {
                    format!(
                        "{} · v{} · {}g/{}s",
                        ext.publisher, ext.version, ext.contributed_grammars, ext.contributed_snippets
                    )
                } else {
                    format!("{} · v{}", ext.publisher, ext.version)
                };

                inst_inner = inst_inner.child(
                    h_flex()
                        .w_full()
                        .px(px(10.0))
                        .py(px(6.0))
                        .gap(px(9.0))
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.open_extension_detail_tab(open_item.clone(), cx);
                            }),
                        )
                        .child(icon_el)
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(1.5))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(12.0))
                                        .text_color(t.text_primary)
                                        .child(ext.display_name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.accent_emerald)
                                        .child(contrib_meta),
                                )
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(10.5))
                                        .text_color(t.text_secondary)
                                        .child(ext.description.clone()),
                                ),
                        )
                        .child(action_btns),
                );
            }
        }
        col = col.child(
            div()
                .id("ext-installed-scroll")
                .flex_1()
                .w_full()
                .min_h_0()
                .overflow_y_scroll()
                .child(inst_inner),
        );
    }
    v_flex().flex_1().w_full().min_h_0().overflow_hidden().child(col)
}

/// Clean Flat Linear/Cursor-Style `Threads` + Past Sessions Panel with 3-level hide/collapse:
/// - 1-click hide entire panel (`«`), per-project collapse (`▾`/`▸`), and collapsible `Past sessions`.
fn render_inbox_body(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let project_groups = ws.grouped_project_threads();
    let all_n: usize = project_groups.iter().map(|(_, _, _, ths, _, _)| ths.len()).sum();
    let to_check_n = ws.total_attention_threads();
    let to_check_threads: Vec<usize> = ws
        .ai_threads
        .iter()
        .enumerate()
        .filter(|(_, th)| th.needs_attention())
        .map(|(i, _)| i)
        .collect();

    let mut col = v_flex().flex_1().w_full().min_h_0().overflow_hidden();

    // Header: Threads | [All N] [To check M] + Refresh + Hide panel button
    col = col.child(
        h_flex()
            .h(px(34.0))
            .w_full()
            .px(px(10.0))
            .justify_between()
            .items_center()
            .border_b_1()
            .border_color(t.border_hairline)
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(t.text_primary)
                    .child(i18n::tr("Threads")),
            )
            .child(
                h_flex()
                    .gap(px(4.0))
                    .items_center()
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .bg(if !ws.threads_filter_to_check {
                                t.bg_elevated
                            } else {
                                Rgba { a: 0.0, ..t.bg_panel }
                            })
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .text_size(px(10.5))
                            .text_color(if !ws.threads_filter_to_check {
                                t.text_primary
                            } else {
                                t.text_muted
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.threads_filter_to_check = false;
                                    cx.notify();
                                }),
                            )
                            .child(format!("All {all_n}")),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .bg(if ws.threads_filter_to_check {
                                t.bg_elevated
                            } else {
                                Rgba { a: 0.0, ..t.bg_panel }
                            })
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .text_size(px(10.5))
                            .text_color(if ws.threads_filter_to_check {
                                t.text_primary
                            } else if to_check_n > 0 {
                                t.accent_secondary
                            } else {
                                t.text_muted
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.threads_filter_to_check = true;
                                    cx.notify();
                                }),
                            )
                            .child(format!("To check {to_check_n}")),
                    )
                    .child(
                        h_flex()
                            .size(px(22.0))
                            .justify_center()
                            .items_center()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.refresh_synced_sessions();
                                    cx.notify();
                                }),
                            )
                            .child(
                                svg()
                                    .path("fluxicon/refresh-cw.svg")
                                    .size(px(11.5))
                                    .text_color(t.text_muted),
                            ),
                    )
                    .child(
                        h_flex()
                            .size(px(22.0))
                            .justify_center()
                            .items_center()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.docks.left_visible = false;
                                    this.persist_docks();
                                    cx.notify();
                                }),
                            )
                            .child(
                                svg()
                                    .path("fluxicon/panel-left.svg")
                                    .size(px(12.0))
                                    .text_color(t.text_muted),
                            ),
                    ),
            ),
    );

    let mut body = v_flex()
        .flex_1()
        .w_full()
        .px(px(8.0))
        .py(px(8.0))
        .gap(px(8.0))
        .overflow_hidden();

    if !ws.threads_filter_to_check {
        // 1. Clean Flat Collapsible Project Groups (zero red/green box clutter!)
        for (p_path, p_name, p_col_id, p_threads, p_active_idx, is_cur_proj) in project_groups {
            let p_pal = theme_core::ProjectColorPalette::from_kind(p_col_id);
            let is_collapsed = ws.collapsed_thread_projects.contains(&p_path);
            let p_path_toggle = p_path.clone();
            let p_path_plus = p_path.clone();

            let mut proj_group = v_flex().w_full().gap(px(2.0)).child(
                h_flex()
                    .h(px(26.0))
                    .w_full()
                    .px(px(6.0))
                    .rounded(px(5.0))
                    .justify_between()
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(Rgba { a: 0.55, ..t.bg_elevated }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if !this.collapsed_thread_projects.remove(&p_path_toggle) {
                                this.collapsed_thread_projects.insert(p_path_toggle.clone());
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        h_flex()
                            .gap(px(5.0))
                            .items_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .w(px(10.0))
                                    .text_size(px(10.0))
                                    .text_color(t.text_muted)
                                    .child(if is_collapsed { "▸" } else { "▾" }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(if is_cur_proj {
                                        t.text_primary
                                    } else {
                                        t.text_secondary
                                    })
                                    .whitespace_nowrap()
                                    .child(p_name.clone()),
                            )
                            .when(is_cur_proj, |d| {
                                d.child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .whitespace_nowrap()
                                        .child(ws.git_branch.clone()),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .gap(px(5.0))
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(t.text_muted)
                                    .child(format!("{}", p_threads.len())),
                            )
                            .child(
                                h_flex()
                                    .size(px(18.0))
                                    .justify_center()
                                    .items_center()
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(t.bg_popover).text_color(t.text_primary))
                                    .text_size(px(12.0))
                                    .text_color(t.text_muted)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            this.collapsed_thread_projects.remove(&p_path_plus);
                                            if p_path_plus != this.project_path {
                                                this.switch_workspace_root(std::path::PathBuf::from(&p_path_plus));
                                            }
                                            this.create_new_ai_thread(None);
                                            this.docks.right_visible = true;
                                            cx.notify();
                                        }),
                                    )
                                    .child("+"),
                            ),
                    ),
            );

            if !is_collapsed {
                for (ti, th) in p_threads.iter().enumerate() {
                    let active = is_cur_proj && ti == p_active_idx;
                    let is_hovered = is_cur_proj && ws.hovered_thread_row.is_some_and(|(idx, _)| idx == ti);
                    let age_str = acp_client::sync::format_relative_age(th.last_input_epoch_secs);
                    let click_path = p_path.clone();

                    // Show status dot ONLY when actively working / waiting / unread (zero visual spam on idle rows)
                    let status_dot: Option<Rgba> = match th.attention {
                        _ if ws.thread_running(&p_path, false, &th.id) => Some(t.accent_emerald),
                        agent_panel::chat::ThreadAttentionState::WaitingForUser => Some(t.accent_secondary),
                        agent_panel::chat::ThreadAttentionState::Unread => Some(p_pal.primary),
                        _ => {
                            if th.to_check {
                                Some(t.accent_secondary)
                            } else {
                                None
                            }
                        }
                    };

                    let row_bg = if active {
                        t.bg_elevated
                    } else if is_hovered {
                        Rgba { a: 0.60, ..t.bg_elevated }
                    } else {
                        Rgba { a: 0.0, ..t.bg_panel }
                    };

                    let mut row = h_flex()
                        .h(px(28.0))
                        .w_full()
                        .pl(px(8.0))
                        .pr(px(6.0))
                        .gap(px(7.0))
                        .rounded(px(6.0))
                        .items_center()
                        .bg(row_bg)
                        .when(is_cur_proj, |d| {
                            d.on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, cx| {
                                let y: f32 = ev.position.y.into();
                                let changed = match this.hovered_thread_row {
                                    Some((prev_i, prev_y)) => prev_i != ti || (prev_y - y).abs() > 14.0,
                                    None => true,
                                };
                                if changed {
                                    this.hovered_thread_row = Some((ti, y));
                                    this.hovered_past_row = None;
                                    cx.notify();
                                }
                            }))
                        })
                        .child(
                            h_flex()
                                .flex_1()
                                .h_full()
                                .gap(px(7.0))
                                .items_center()
                                .overflow_hidden()
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.switch_to_project_thread(&click_path, ti);
                                        this.docks.right_visible = true;
                                        this.input_target = InputTarget::AiComposer;
                                        cx.notify();
                                    }),
                                )
                                .child(crate::settings_agents::render_colored_agent_logo(
                                    &th.provider,
                                    16.0,
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(12.0))
                                        .text_color(if active || is_hovered || th.needs_attention() {
                                            t.text_primary
                                        } else {
                                            t.text_secondary
                                        })
                                        .child(th.title.clone()),
                                )
                                .when_some(status_dot, |d, dot| {
                                    d.child(
                                        div()
                                            .w(px(5.5))
                                            .h(px(5.5))
                                            .rounded(px(3.0))
                                            .flex_shrink_0()
                                            .bg(dot),
                                    )
                                }),
                        );

                    if is_hovered {
                        row = row.child(
                            h_flex()
                                .gap(px(3.0))
                                .items_center()
                                .child(
                                    h_flex()
                                        .size(px(19.0))
                                        .justify_center()
                                        .items_center()
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(t.bg_popover))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.toggle_thread_to_check(ti);
                                                cx.notify();
                                            }),
                                        )
                                        .child(
                                            svg()
                                                .path("fluxicon/bell.svg")
                                                .size(px(11.5))
                                                .text_color(if th.needs_attention() {
                                                    p_pal.primary
                                                } else {
                                                    t.text_muted
                                                }),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .size(px(19.0))
                                        .justify_center()
                                        .items_center()
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(t.bg_popover))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.delete_or_close_thread(ti);
                                                cx.notify();
                                            }),
                                        )
                                        .child(
                                            svg()
                                                .path("fluxicon/x.svg")
                                                .size(px(11.5))
                                                .text_color(t.text_muted),
                                        ),
                                ),
                        );
                    } else {
                        row = row.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .whitespace_nowrap()
                                .child(age_str),
                        );
                    }
                    proj_group = proj_group.child(row);
                }
            }
            body = body.child(proj_group);
        }

        // 2. Collapsible Flat `Past sessions` Section (default compact 5 rows, 1-click hide total!)
        let total_past = ws.synced_past_sessions.len();
        let mut past_section = v_flex()
            .flex_1()
            .w_full()
            .pt(px(6.0))
            .gap(px(2.0))
            .border_t_1()
            .border_color(t.border_hairline)
            .overflow_hidden()
            .child(
                h_flex()
                    .h(px(26.0))
                    .w_full()
                    .px(px(6.0))
                    .rounded(px(5.0))
                    .justify_between()
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(Rgba { a: 0.55, ..t.bg_elevated }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.past_sessions_collapsed = !this.past_sessions_collapsed;
                            cx.notify();
                        }),
                    )
                    .child(
                        h_flex()
                            .gap(px(5.0))
                            .items_center()
                            .child(
                                div()
                                    .w(px(10.0))
                                    .text_size(px(10.0))
                                    .text_color(t.text_muted)
                                    .child(if ws.past_sessions_collapsed { "▸" } else { "▾" }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(t.text_secondary)
                                    .child(i18n::tr("Past sessions")),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child(format!("{total_past}")),
                    ),
            );

        if !ws.past_sessions_collapsed {
            if ws.synced_past_sessions.is_empty() {
                past_section = past_section.child(
                    div()
                        .px(px(10.0))
                        .py(px(6.0))
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("No local CLI conversations detected yet.")),
                );
            } else {
                let show_limit = if ws.past_sessions_show_all { 24 } else { 5 };
                for (pi, sess) in ws.synced_past_sessions.iter().take(show_limit).enumerate() {
                    let is_hovered = ws.hovered_past_row.is_some_and(|(idx, _)| idx == pi);
                    let sess_open = sess.clone();
                    let sid_del = sess.session_id.clone();

                    let mut prow = h_flex()
                        .h(px(26.0))
                        .w_full()
                        .px(px(8.0))
                        .gap(px(7.0))
                        .rounded(px(5.0))
                        .items_center()
                        .bg(if is_hovered {
                            Rgba { a: 0.65, ..t.bg_elevated }
                        } else {
                            Rgba { a: 0.0, ..t.bg_panel }
                        })
                        .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, cx| {
                            let y: f32 = ev.position.y.into();
                            let changed = match this.hovered_past_row {
                                Some((prev_i, prev_y)) => prev_i != pi || (prev_y - y).abs() > 14.0,
                                None => true,
                            };
                            if changed {
                                this.hovered_past_row = Some((pi, y));
                                this.hovered_thread_row = None;
                                cx.notify();
                            }
                        }))
                        .child(
                            h_flex()
                                .flex_1()
                                .h_full()
                                .gap(px(6.0))
                                .items_center()
                                .overflow_hidden()
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.resume_past_session(sess_open.clone());
                                        cx.notify();
                                    }),
                                )
                                .child(crate::settings_agents::render_colored_agent_logo(
                                    &sess.provider,
                                    15.0,
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(11.5))
                                        .text_color(if is_hovered {
                                            t.text_primary
                                        } else {
                                            t.text_secondary
                                        })
                                        .child(sess.title.clone()),
                                ),
                        );

                    if is_hovered {
                        prow = prow.child(
                            h_flex()
                                .size(px(19.0))
                                .justify_center()
                                .items_center()
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(t.bg_popover))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.delete_past_session(&sid_del);
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    svg()
                                        .path("fluxicon/x.svg")
                                        .size(px(11.5))
                                        .text_color(t.accent_primary),
                                ),
                        );
                    } else {
                        prow = prow.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .whitespace_nowrap()
                                .child(sess.relative_age.clone()),
                        );
                    }
                    past_section = past_section.child(prow);
                }

                if total_past > 5 {
                    let show_all = ws.past_sessions_show_all;
                    past_section = past_section.child(
                        div()
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(Rgba { a: 0.45, ..t.bg_elevated }).text_color(t.text_primary))
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.past_sessions_show_all = !this.past_sessions_show_all;
                                    cx.notify();
                                }),
                            )
                            .child(if show_all {
                                "Show less".to_string()
                            } else {
                                format!("Show more ({total_past})…")
                            }),
                    );
                }
            }
        }
        body = body.child(past_section);
    } else if to_check_threads.is_empty() && ws.inbox.items.is_empty() {
        body = body.child(
            div()
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .child(i18n::tr("0 threads waiting for your review or approval.")),
        );
    } else {
        for ti in to_check_threads {
            if let Some(th) = ws.ai_threads.get(ti) {
                body = body.child(
                    h_flex()
                        .h(px(32.0))
                        .w_full()
                        .px(px(10.0))
                        .gap(px(7.0))
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(palette.primary)
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.switch_ai_thread(ti);
                                        this.docks.right_visible = true;
                                        cx.notify();
                                    }),
                                )
                                .child(th.title.clone()),
                        )
                        .child(
                            h_flex()
                                .size(px(20.0))
                                .justify_center()
                                .items_center()
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(t.bg_popover))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.toggle_thread_to_check(ti);
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    svg()
                                        .path("fluxicon/bell-off.svg")
                                        .size(px(12.0))
                                        .text_color(t.text_muted),
                                ),
                        ),
                );
            }
        }
        for item in ws.inbox.items.iter().take(12) {
            let id_c = item.id.clone();
            body = body.child(
                v_flex()
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_subtle)
                    .gap(px(4.0))
                    .child(div().text_size(px(12.0)).text_color(t.text_primary).child(item.title.clone()))
                    .child(div().text_size(px(11.0)).text_color(t.text_muted).child(item.detail.clone()))
                    .child(
                        h_flex()
                            .h(px(22.0))
                            .px(px(8.0))
                            .rounded(px(4.0))
                            .bg(t.accent_button)
                            .text_size(px(11.0))
                            .text_color(t.text_on_accent)
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.inbox.mark_resolved(&id_c);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Resolve")),
                    ),
            );
        }
    }
    col.child(body)
}

/// Live 1-Frame Settings Panel: Theme, Project Identity Color, Animated Scene, Liquid Glass,
/// Mascot Skin, Voice Pack, Language (ID/EN/JA), and Code Font Size!
fn render_settings_body(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let mut col = v_flex().flex_1().w_full().p(px(10.0)).gap(px(10.0)).overflow_hidden();

    // 1. Live Theme Switcher (5 Zero-Blue themes)
    col = col.child(div().text_size(px(12.0)).text_color(t.text_secondary).child(i18n::tr("Theme (Zero-Blue)")));
    let mut theme_list = v_flex().gap(px(4.0));
    for (id, label) in [
        ("nakroth-abyssal-crimson", "Nakroth Abyssal Crimson"),
        ("nakroth-hellfire-gold", "Nakroth Hellfire Gold"),
        ("gruvbox-material-dark", "Gruvbox Material Dark"),
        ("catppuccin-mocha-warm", "Catppuccin Mocha Warm"),
        ("alabaster-warm-light", "Alabaster Warm Light"),
    ] {
        let active = ws.theme.id == id;
        theme_list = theme_list.child(
            h_flex()
                .h(px(28.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_subtle })
                .text_size(px(12.0))
                .text_color(t.text_primary)
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.switch_theme(id);
                        cx.notify();
                    }),
                )
                .child(label),
        );
    }
    col = col.child(theme_list);

    // 2. Project Identity Color Swatches (8 Non-Blue)
    col = col.child(div().text_size(px(12.0)).text_color(t.text_secondary).child(i18n::tr("Project Identity Color")));
    let mut swatches = h_flex().gap(px(6.0));
    for &c in ProjectIdentityColor::all() {
        let selected = ws.project_color == c;
        swatches = swatches.child(
            div()
                .size(px(22.0))
                .rounded(px(6.0))
                .bg(c.primary_rgba())
                .border_2()
                .border_color(if selected { t.text_primary } else { t.bg_panel })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.project_color = c;
                        cx.notify();
                    }),
                ),
        );
    }
    col = col.child(swatches);

    // 3. Mascot Skin & Voice Pack
    col = col.child(div().text_size(px(12.0)).text_color(t.text_secondary).child(i18n::tr("Companion Mascot & Voice")));
    let mut skins = h_flex().gap(px(5.0));
    for (skin, lbl) in [
        (MascotSkin::NakrothDefaultExecutioner, "Nakroth"),
        (MascotSkin::NakrothDimensionBreaker, "Dim.Breaker"),
        (MascotSkin::NakrothAbyssalEmblem, "Emblem"),
    ] {
        let active = ws.mascot_animator.skin == skin;
        skins = skins.child(
            h_flex()
                .px(px(8.0))
                .h(px(26.0))
                .rounded(px(5.0))
                .bg(if active { t.accent_button } else { t.bg_elevated })
                .text_size(px(11.5))
                .text_color(if active { t.text_on_accent } else { t.text_primary })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.mascot_animator.skin = skin;
                        if skin == MascotSkin::NakrothDimensionBreaker {
                            this.voice_pack = VoicePack::NakrothDimensionBreakerJp;
                        } else {
                            this.voice_pack = VoicePack::NakrothExecutioner;
                        }
                        this.play_mascot_chime(ChimeEvent::TurnDone);
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }
    col = col.child(skins);

    // 4. Animated Scene & Liquid Glass toggle
    let next_scene = match ws.backdrop.kind {
        AnimatedSceneKind::StaticNone => AnimatedSceneKind::NakrothAbyssalHellfire,
        AnimatedSceneKind::NakrothAbyssalHellfire => AnimatedSceneKind::Aurora,
        AnimatedSceneKind::Aurora => AnimatedSceneKind::Galaxy,
        AnimatedSceneKind::Galaxy => AnimatedSceneKind::Rain,
        _ => AnimatedSceneKind::StaticNone,
    };
    col = col.child(
        h_flex()
            .gap(px(6.0))
            .child(
                h_flex()
                    .flex_1()
                    .h(px(28.0))
                    .px(px(8.0))
                    .rounded(px(5.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_subtle)
                    .text_size(px(11.5))
                    .text_color(t.text_primary)
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.backdrop.kind = next_scene;
                            cx.notify();
                        }),
                    )
                    .child(format!("Scene: {}", ws.backdrop.kind.label())),
            )
            .child(
                h_flex()
                    .h(px(28.0))
                    .px(px(8.0))
                    .rounded(px(5.0))
                    .bg(if ws.settings.liquid_glass_enabled {
                        t.accent_button
                    } else {
                        t.bg_elevated
                    })
                    .text_size(px(11.5))
                    .text_color(t.text_primary)
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.settings.liquid_glass_enabled = !this.settings.liquid_glass_enabled;
                            let _ = this.settings.save_to(&paths::settings_file());
                            cx.notify();
                        }),
                    )
                    .child(i18n::tr("Glass")),
            ),
    );

    // 5. Language (ID / EN / ZH / VI / TH / JA) & Font Size
    let mut langs = h_flex().gap(px(4.0)).flex_wrap();
    for (loc, lbl) in [
        (Locale::Id, "ID"),
        (Locale::En, "EN"),
        (Locale::Zh, "ZH"),
        (Locale::Vi, "VI"),
        (Locale::Th, "TH"),
        (Locale::Ja, "JA"),
        (Locale::Nb, "NB"),
    ] {
        let active = i18n::current_locale() == loc;
        langs = langs.child(
            h_flex()
                .px(px(8.0))
                .h(px(26.0))
                .rounded(px(5.0))
                .bg(if active { t.accent_button } else { t.bg_elevated })
                .text_size(px(11.0))
                .text_color(if active { t.text_on_accent } else { t.text_primary })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.settings.locale = loc.code().to_string();
                        i18n::set_locale(loc);
                        let _ = this.settings.save_to(&paths::settings_file());
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }
    col = col.child(
        h_flex()
            .justify_between()
            .child(langs)
            .child(
                h_flex()
                    .gap(px(4.0))
                    .child(
                        h_flex()
                            .size(px(26.0))
                            .justify_center()
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .text_size(px(13.0))
                            .text_color(t.text_primary)
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.settings.editor_font_size =
                                        (this.settings.editor_font_size - 1.0).max(11.0);
                                    let _ = this.settings.save_to(&paths::settings_file());
                                    cx.notify();
                                }),
                            )
                            .child("A−"),
                    )
                    .child(
                        h_flex()
                            .size(px(26.0))
                            .justify_center()
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .text_size(px(13.0))
                            .text_color(t.text_primary)
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.settings.editor_font_size =
                                        (this.settings.editor_font_size + 1.0).min(22.0);
                                    let _ = this.settings.save_to(&paths::settings_file());
                                    cx.notify();
                                }),
                            )
                            .child("A+"),
                    ),
            ),
    );
    v_flex().flex_1().w_full().min_h_0().overflow_hidden().child(col)
}

/// Dedicated Left Sidebar Panel for Remote VPS / SSH & WSL2 Connections:
/// Add/Save VPS servers to `~/.ssh/config`, quick-connect `user@ip:port`, browse remote files,
/// open remote files directly in Editor, or launch an interactive SSH shell in Terminal!
fn render_remote_vps_body(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let field_box = |label: &'static str,
                     val: &str,
                     placeholder: &'static str,
                     target: InputTarget,
                     cx: &mut Context<NakrothRootWindow>| {
        let focused = ws.input_target == target;
        v_flex()
            .w_full()
            .gap(px(2.0))
            .child(div().text_size(px(10.0)).text_color(t.text_muted).child(label))
            .child(
                div()
                    .w_full()
                    .h(px(26.0))
                    .px(px(8.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(if focused { palette.primary } else { t.border_subtle })
                    .flex()
                    .items_center()
                    .cursor_text()
                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                    .text_size(px(11.0))
                    .text_color(if val.is_empty() { t.text_muted } else { t.text_primary })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.input_target = target;
                            cx.notify();
                        }),
                    )
                    .child(if focused {
                        format!("{val}│")
                    } else if val.is_empty() {
                        placeholder.to_string()
                    } else {
                        val.to_string()
                    }),
            )
    };

    let mut col = v_flex()
        .id("remote-vps-sidebar-scroll")
        .flex_1()
        .w_full()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(10.0))
        .gap(px(10.0))
        .child(
            h_flex()
                .w_full()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .h(px(28.0))
                        .rounded(px(5.0))
                        .bg(if ws.ssh_add_form_open {
                            t.bg_popover
                        } else {
                            palette.subtle_bg
                        })
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.0))
                        .text_color(if ws.ssh_add_form_open {
                            t.text_on_accent
                        } else {
                            palette.primary
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.ssh_add_form_open = !this.ssh_add_form_open;
                                this.ssh_manual_uri_open = false;
                                if this.ssh_add_form_open {
                                    this.input_target = InputTarget::SshFormName;
                                }
                                cx.notify();
                            }),
                        )
                        .child(i18n::t("action.add_vps")),
                )
                .child(
                    div()
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(5.0))
                        .bg(if ws.ssh_manual_uri_open {
                            t.bg_elevated
                        } else {
                            t.bg_editor
                        })
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .hover(|s| s.text_color(t.text_primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.ssh_manual_uri_open = !this.ssh_manual_uri_open;
                                this.ssh_add_form_open = false;
                                if this.ssh_manual_uri_open {
                                    this.input_target = InputTarget::SshManualUri;
                                }
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Quick URI")),
                ),
        );

    if ws.ssh_add_form_open {
        col = col.child(
            v_flex()
                .w_full()
                .p(px(10.0))
                .gap(px(6.0))
                .rounded(px(7.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(palette.primary)
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_primary)
                        .child(i18n::tr("Add Remote VPS (~/.ssh/config)")),
                )
                .child(field_box("Alias / Name", &ws.ssh_form_name, "prod-vps", InputTarget::SshFormName, cx))
                .child(field_box("Host / IP Address", &ws.ssh_form_host, "203.0.113.10", InputTarget::SshFormHost, cx))
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(6.0))
                        .child(div().flex_1().child(field_box("User", &ws.ssh_form_user, "root", InputTarget::SshFormUser, cx)))
                        .child(div().w(px(68.0)).child(field_box("Port", &ws.ssh_form_port, "22", InputTarget::SshFormPort, cx))),
                )
                .child(field_box(
                    "SSH Key Path (optional)",
                    &ws.ssh_form_key,
                    "~/.ssh/id_ed25519",
                    InputTarget::SshFormKey,
                    cx,
                ))
                .child(
                    h_flex()
                        .w_full()
                        .pt(px(4.0))
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .h(px(26.0))
                                .rounded(px(5.0))
                                .bg(palette.primary)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.0))
                                .text_color(t.text_on_accent)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.submit_ssh_add_host();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::t("action.save_vps")),
                        )
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.ssh_add_form_open = false;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::t("action.cancel")),
                        ),
                ),
        );
    }

    if ws.ssh_manual_uri_open {
        let uri_target = ws.ssh_manual_uri.trim().to_string();
        let uri_for_shell = uri_target.clone();
        col = col.child(
            v_flex()
                .w_full()
                .p(px(10.0))
                .gap(px(6.0))
                .rounded(px(7.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .child(field_box(
                    "SSH Target (user@ip)",
                    &ws.ssh_manual_uri,
                    "root@192.168.1.50",
                    InputTarget::SshManualUri,
                    cx,
                ))
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .h(px(26.0))
                                .rounded(px(5.0))
                                .bg(palette.primary)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.0))
                                .text_color(t.text_on_accent)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        if !uri_target.is_empty() {
                                            this.browse_ssh_remote_dir(uri_target.clone(), "~".into(), cx);
                                            cx.notify();
                                        }
                                    }),
                                )
                                .child(i18n::t("action.connect")),
                        )
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(8.0))
                                .rounded(px(5.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        if !uri_for_shell.is_empty() {
                                            this.start_interactive_pty_shell(
                                                &format!("ssh {uri_for_shell}"),
                                                None,
                                            );
                                            cx.notify();
                                        }
                                    }),
                                )
                                .child(i18n::t("action.shell")),
                        ),
                ),
        );
    }

    if !ws.ssh_status_msg.is_empty() {
        col = col.child(
            div()
                .w_full()
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .text_size(px(10.5))
                .text_color(t.accent_emerald)
                .child(ws.ssh_status_msg.clone()),
        );
    }

    col = col.child(
        div()
            .text_size(px(10.5))
            .text_color(t.text_muted)
            .child(format!("SAVED VPS / SSH HOSTS ({})", ws.ssh_hosts.len())),
    );

    if ws.ssh_hosts.is_empty() {
        col = col.child(
            div()
                .p(px(10.0))
                .rounded(px(6.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(i18n::tr("No VPS hosts yet. Click `+ Add VPS` above to add your server IP, user & SSH key.")),
        );
    } else {
        for h in ws.ssh_hosts.iter().take(24) {
            let alias = h.alias.clone();
            let alias_browse = alias.clone();
            let alias_shell = alias.clone();
            let alias_del = alias.clone();
            let is_connected = ws.ssh_active_host.as_deref() == Some(alias.as_str());
            let sub = format!(
                "{}@{}:{}",
                h.user.as_deref().unwrap_or("root"),
                h.hostname.as_deref().unwrap_or(&h.alias),
                h.port.unwrap_or(22)
            );
            col = col.child(
                v_flex()
                    .w_full()
                    .p(px(8.0))
                    .gap(px(5.0))
                    .rounded(px(6.0))
                    .bg(if is_connected { palette.subtle_bg } else { t.bg_editor })
                    .border_1()
                    .border_color(if is_connected { palette.primary } else { t.border_hairline })
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .items_center()
                                    .child(svg().path("fluxicon/server.svg").size(px(13.0)).text_color(palette.primary))
                                    .child(div().text_size(px(12.0)).text_color(t.text_primary).child(alias)),
                            )
                            .child(
                                div()
                                    .px(px(5.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .hover(|s| s.text_color(t.accent_danger))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            this.delete_ssh_host(&alias_del);
                                            cx.notify();
                                        }),
                                    )
                                    .child("×"),
                            ),
                    )
                    .child(
                        div()
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(sub),
                    )
                    .child(
                        h_flex()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(23.0))
                                    .rounded(px(4.0))
                                    .bg(palette.primary)
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(10.5))
                                    .text_color(t.text_on_accent)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            this.browse_ssh_remote_dir(alias_browse.clone(), "~".into(), cx);
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::t("action.connect")),
                            )
                            .child(
                                div()
                                    .h(px(23.0))
                                    .px(px(8.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .text_size(px(10.5))
                                    .text_color(t.text_primary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            this.start_interactive_pty_shell(
                                                &format!("ssh {alias_shell}"),
                                                None,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::t("action.shell")),
                            ),
                    ),
            );
        }
    }

    if let Some(active_host) = ws.ssh_active_host.clone() {
        let up_host = active_host.clone();
        let cur_path = ws.ssh_remote_path.clone();
        let mut remote_box = v_flex()
            .w_full()
            .p(px(8.0))
            .gap(px(3.0))
            .rounded(px(6.0))
            .bg(t.bg_editor)
            .border_1()
            .border_color(palette.primary)
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(10.5))
                            .text_color(palette.primary)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(format!("{active_host}:{cur_path}")),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.5))
                            .rounded(px(4.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(10.0))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    let parent = host::parent_remote_posix_path(&cur_path);
                                    this.browse_ssh_remote_dir(up_host.clone(), parent, cx);
                                    cx.notify();
                                }),
                            )
                            .child(".. Up"),
                    ),
            );
        for (name, is_dir) in ws.ssh_remote_entries.iter().take(28) {
            let entry_host = active_host.clone();
            let full_remote = host::join_remote_posix_path(&ws.ssh_remote_path, name);
            let d_flag = *is_dir;
            remote_box = remote_box.child(
                h_flex()
                    .h(px(23.0))
                    .w_full()
                    .px(px(5.0))
                    .gap(px(6.0))
                    .rounded(px(4.0))
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if d_flag {
                                this.browse_ssh_remote_dir(entry_host.clone(), full_remote.clone(), cx);
                            } else {
                                this.open_ssh_remote_file(entry_host.clone(), full_remote.clone(), cx);
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        svg()
                            .path(if d_flag { "fluxicon/folder.svg" } else { "fluxicon/file-code.svg" })
                            .size(px(12.5))
                            .text_color(if d_flag { t.accent_secondary } else { t.text_muted }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .child(name.clone()),
                    ),
            );
        }
        col = col.child(remote_box);
    }

    if !ws.wsl_distros.is_empty() {
        col = col.child(
            div()
                .pt(px(4.0))
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(format!("WSL2 DISTROS ({})", ws.wsl_distros.len())),
        );
        for d in ws.wsl_distros.iter().take(8) {
            let distro = d.clone();
            col = col.child(
                h_flex()
                    .h(px(28.0))
                    .w_full()
                    .px(px(8.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.border_hairline)
                    .justify_between()
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.terminal_shell_profile = format!("wsl -d {distro}");
                            this.start_interactive_pty_shell(&format!("wsl -d {distro}"), None);
                            cx.notify();
                        }),
                    )
                    .child(div().text_size(px(11.5)).text_color(t.text_primary).child(d.clone()))
                    .child(div().text_size(px(10.0)).text_color(palette.primary).child("WSL →")),
            );
        }
    }

    v_flex().flex_1().w_full().min_h_0().overflow_hidden().child(col)
}
