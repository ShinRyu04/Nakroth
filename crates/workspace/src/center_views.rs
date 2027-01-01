use crate::panels::BottomPanelTab;
use crate::{InputTarget, NakrothRootWindow, OpenDocumentKind};
use editor_view::overlays::compute_breadcrumbs;
use gpui::{div, img, prelude::*, px, svg, Context, Div, MouseButton, Rgba};
use lang::{highlight_line, LanguageId};
use ui::{h_flex, kbd_badge, v_flex};

/// Renders the Center Editor Stage (Tabs + Breadcrumbs + Inline Find + Syntax-Highlighted Code Editor
/// OR Native Specialized Viewers: SQLite Studio, CSV Table, Hex Inspector, ZIP Explorer, Image, FluxDoc, Git Graph).
pub fn render_editor_center(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    if ws.open_tabs.is_empty() {
        return render_empty_welcome(ws, cx);
    }

    // 1. Comfortable 36px Tab Bar
    let mut tab_strip = h_flex()
        .h(px(36.0))
        .w_full()
        .min_w_0()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .overflow_hidden();
    let mut tab_list = h_flex()
        .id("editor-tab-list")
        .h_full()
        .flex_1()
        .min_w_0()
        .overflow_scroll();

    for (idx, tab) in ws.open_tabs.iter().enumerate() {
        let active = ws.active_tab_idx == Some(idx);
        let bg = if active { t.bg_editor } else { t.bg_panel };
        let border_b = if active {
            palette.primary
        } else {
            Rgba { a: 0.0, ..t.bg_panel }
        };

        let tab_icon_el = if matches!(tab.kind, OpenDocumentKind::ExtensionDetail { .. }) {
            let logo = match &tab.kind {
                OpenDocumentKind::ExtensionDetail { item, .. } => item.local_icon_path.as_ref(),
                _ => None,
            };
            if let Some(icon_p) = logo {
                img(icon_p.clone())
                    .size(px(15.0))
                    .rounded(px(3.0))
                    .object_fit(gpui::ObjectFit::Contain)
                    .into_any_element()
            } else {
                svg()
                    .path("fluxicon/extensions.svg")
                    .size(px(14.0))
                    .text_color(t.text_secondary)
                    .into_any_element()
            }
        } else if matches!(tab.kind, OpenDocumentKind::ExtensionWebview { .. }) {
            let owner = match &tab.kind {
                OpenDocumentKind::ExtensionWebview { owner, .. } => owner.as_str(),
                _ => "",
            };
            let logo = ws.installed_ext_infos.iter()
                .find(|ext| !owner.is_empty() && ext.id.eq_ignore_ascii_case(owner))
                .and_then(|ext| ext.icon_path.as_ref());
            if let Some(icon_p) = logo {
                img(icon_p.clone())
                    .size(px(15.0))
                    .rounded(px(3.0))
                    .object_fit(gpui::ObjectFit::Contain)
                    .into_any_element()
            } else {
                svg()
                    .path("fluxicon/extensions.svg")
                    .size(px(14.0))
                    .text_color(palette.primary)
                    .into_any_element()
            }
        } else if matches!(tab.kind, OpenDocumentKind::UpdateCenter) {
            svg()
                .path("fluxicon/extensions.svg")
                .size(px(14.0))
                .text_color(palette.primary)
                .into_any_element()
        } else if matches!(tab.kind, OpenDocumentKind::Analytics) {
            svg()
                .path("fluxicon/bar-chart-2.svg")
                .size(px(14.0))
                .text_color(palette.primary)
                .into_any_element()
        } else {
            ws.render_file_or_folder_icon(&tab.path, false, false, 14.0)
        };
        let mut tab_el = h_flex()
            .h_full()
            .flex_shrink_0()
            .px(px(12.0))
            .gap(px(7.0))
            .bg(bg)
            .border_r_1()
            .border_color(t.border_hairline)
            .border_1()
            .border_color(border_b)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.drag_tab_idx = Some(idx);
                    if this.split_focused_right && this.split_tab_idx.is_some()
                        && matches!(this.open_tabs[idx].kind, OpenDocumentKind::Code(_)) {
                        this.split_tab_idx = Some(idx);
                    } else if this.split_tab_idx.is_some() {
                        this.primary_tab_idx = Some(idx);
                        this.split_focused_right = false;
                    }
                    this.active_tab_idx = Some(idx);
                    this.sync_status_from_active_tab();
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    if let Some(from) = this.drag_tab_idx.take() {
                        let len = this.open_tabs.len();
                        if from < len && idx < len && from != idx {
                            let moved = this.open_tabs.remove(from);
                            this.open_tabs.insert(idx, moved);
                            let remap = |position: usize| {
                                if position == from { idx }
                                else if from < idx && position > from && position <= idx { position - 1 }
                                else if idx < from && position >= idx && position < from { position + 1 }
                                else { position }
                            };
                            this.primary_tab_idx = this.primary_tab_idx.map(remap);
                            this.split_tab_idx = this.split_tab_idx.map(remap);
                            this.active_tab_idx = Some(idx);
                            this.sync_status_from_active_tab();
                            cx.notify();
                        }
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _ev, _win, cx| {
                    cx.stop_propagation();
                    this.close_tab_at(idx);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                    cx.stop_propagation();
                    let mx: f32 = ev.position.x.into();
                    let my: f32 = ev.position.y.into();
                    this.active_context_menu = Some(crate::context_menus::ActiveContextMenu::Tab {
                        x: mx,
                        y: my,
                        tab_idx: idx,
                    });
                    cx.notify();
                }),
            )
            .child(tab_icon_el)
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(if active { t.text_primary } else { t.text_secondary })
                    .child(tab.title.clone()),
            );

        if tab.is_dirty {
            tab_el = tab_el.child(div().size(px(7.0)).rounded(px(4.0)).bg(t.accent_secondary));
        }

        if active && ws.open_tabs.len() > 1 {
            if idx > 0 {
                tab_el = tab_el.child(
                    h_flex()
                        .size(px(16.0))
                        .justify_center()
                        .rounded(px(3.0))
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(9.5))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.reorder_open_tab(idx, idx - 1);
                                cx.notify();
                            }),
                        )
                        .child("◀"),
                );
            }
            if idx + 1 < ws.open_tabs.len() {
                tab_el = tab_el.child(
                    h_flex()
                        .size(px(16.0))
                        .justify_center()
                        .rounded(px(3.0))
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(9.5))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.reorder_open_tab(idx, idx + 1);
                                cx.notify();
                            }),
                        )
                        .child("▶"),
                );
            }
        }

        tab_el = tab_el.child(
            h_flex()
                .size(px(20.0))
                .justify_center()
                .rounded(px(4.0))
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.drag_tab_idx = None;
                        this.close_tab_at(idx);
                        cx.notify();
                    }),
                )
                .child(svg().path("fluxicon/x.svg").size(px(12.0)).text_color(t.text_muted)),
        );
        tab_list = tab_list.child(tab_el);
    }

    // Check if the active tab supports Preview | Source toggle (Markdown, HTML, SVG, JSON)
    let active_tab_previewable_path = ws.active_tab_idx.and_then(|i| ws.open_tabs.get(i)).and_then(|tab| {
        if matches!(tab.kind, OpenDocumentKind::Code(_)) {
            let ext = tab
                .path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "md" | "markdown" | "html" | "htm" | "svg" | "json") {
                return Some(tab.path.clone());
            }
        }
        None
    });

    // Clean VS Code-style Tab Bar Right Cluster: Web Preview + optional [Preview | Source] + Split icon
    let mut tab_actions = h_flex()
        .flex_shrink_0()
        .pr(px(8.0))
        .gap(px(6.0))
        .items_center()
        .child(
            div()
                .h(px(22.0))
                .px(px(7.0))
                .rounded(px(4.0))
                .bg(if ws.web_preview_split.open { palette.primary } else { t.bg_elevated })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(10.5))
                .text_color(if ws.web_preview_split.open { t.text_on_accent } else { t.text_secondary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        cx.stop_propagation();
                        if this.web_preview_split.open {
                            this.web_preview_split.open = false;
                        } else {
                            if let Some(url) = this.live_preview_url(false) {
                                this.toggle_embedded_web_preview(Some(url), cx);
                            }
                        }
                        cx.notify();
                    }),
                )
                .child(i18n::tr("Web Preview")),
        );

    if let Some(prev_path) = active_tab_previewable_path {
        let is_preview = ws.preview_mode_tabs.contains(&prev_path);
        let p_preview = prev_path.clone();
        let p_source = prev_path;
        tab_actions = tab_actions.child(
            h_flex()
                .p(px(2.0))
                .gap(px(2.0))
                .rounded(px(6.0))
                .bg(t.bg_void)
                .border_1()
                .border_color(t.border_hairline)
                .child(
                    h_flex()
                        .h(px(22.0))
                        .px(px(8.0))
                        .gap(px(5.0))
                        .rounded(px(4.0))
                        .items_center()
                        .bg(if is_preview {
                            t.bg_elevated
                        } else {
                            Rgba { a: 0.0, ..t.bg_void }
                        })
                        .cursor_pointer()
                        .hover(|s| s.text_color(t.text_primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.preview_mode_tabs.insert(p_preview.clone());
                                this.v114.doc_preview_page = 0;
                                this.doc_preview_scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/eye.svg")
                                .size(px(12.5))
                                .text_color(if is_preview {
                                    t.text_primary
                                } else {
                                    t.text_secondary
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(if is_preview {
                                    t.text_primary
                                } else {
                                    t.text_secondary
                                })
                                .child(i18n::tr("Preview")),
                        ),
                )
                .child(
                    h_flex()
                        .h(px(22.0))
                        .px(px(8.0))
                        .gap(px(5.0))
                        .rounded(px(4.0))
                        .items_center()
                        .bg(if !is_preview {
                            t.bg_elevated
                        } else {
                            Rgba { a: 0.0, ..t.bg_void }
                        })
                        .cursor_pointer()
                        .hover(|s| s.text_color(t.text_primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.preview_mode_tabs.remove(&p_source);
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/code-xml.svg")
                                .size(px(12.5))
                                .text_color(if !is_preview {
                                    t.text_primary
                                } else {
                                    t.text_secondary
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(if !is_preview {
                                    t.text_primary
                                } else {
                                    t.text_secondary
                                })
                                .child(i18n::tr("Source")),
                        ),
                ),
        );
    }

    if let Some(active_code_tab) = ws
        .active_tab_idx
        .and_then(|i| ws.open_tabs.get(i))
        .filter(|tab| matches!(tab.kind, OpenDocumentKind::Code(_)))
    {
        let root_for_run = std::path::PathBuf::from(&ws.project_path);
        let run_spec = vsix_ext::tasks_runner::resolve_run_or_compile_command(
            &active_code_tab.path,
            &root_for_run,
            false,
        );
        let ext_low = active_code_tab
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_html = matches!(ext_low.as_str(), "html" | "htm");
        if run_spec.is_some() || is_html {
            let lang_tag = if is_html {
                "HTML".to_string()
            } else {
                run_spec
                    .as_ref()
                    .map(|s| s.language_label.to_string())
                    .unwrap_or_default()
            };
            let run_label = if is_html { "Preview" } else { "Run" };
            tab_actions = tab_actions
                .child(
                    h_flex()
                        .h(px(22.0))
                        .px(px(7.0))
                        .gap(px(4.0))
                        .rounded(px(4.0))
                        .items_center()
                        .bg(Rgba { a: 0.14, ..t.accent_emerald })
                        .border_1()
                        .border_color(Rgba { a: 0.28, ..t.accent_emerald })
                        .cursor_pointer()
                        .hover(|s| s.bg(Rgba { a: 0.24, ..t.accent_emerald }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.run_active_file(false, cx);
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.accent_emerald)
                                .child("▶"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(t.text_primary)
                                .child(format!("{run_label} {lang_tag}")),
                        ),
                );
            if !is_html {
                tab_actions = tab_actions.child(
                    h_flex()
                        .h(px(22.0))
                        .px(px(7.0))
                        .gap(px(4.0))
                        .rounded(px(4.0))
                        .items_center()
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_hairline)
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_popover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.run_active_file(true, cx);
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child("Build"),
                        ),
                );
            }
        }
    }

    tab_actions = tab_actions.child(
        h_flex()
            .size(px(24.0))
            .justify_center()
            .items_center()
            .rounded(px(4.0))
            .bg(if ws.split_tab_idx.is_some() {
                palette.subtle_bg
            } else {
                Rgba { a: 0.0, ..t.bg_panel }
            })
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_elevated))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _win, cx| {
                    cx.stop_propagation();
                    this.toggle_split_editor();
                    cx.notify();
                }),
            )
            .child(
                svg()
                    .path("fluxicon/columns-2.svg")
                    .size(px(14.0))
                    .text_color(if ws.split_tab_idx.is_some() {
                        palette.primary
                    } else {
                        t.text_secondary
                    }),
            ),
    );
    tab_strip = tab_strip.child(tab_list).child(tab_actions);

    let Some(displayed_idx) = crate::displayed_editor_tab_idx(ws.active_tab_idx, ws.primary_tab_idx, ws.split_tab_idx) else {
        return render_empty_welcome(ws, cx);
    };
    let Some(tab) = ws.open_tabs.get(displayed_idx) else {
        return render_empty_welcome(ws, cx);
    };

    // 2. Breadcrumbs Bar (26px)
    let crumbs_text = match &tab.kind {
        OpenDocumentKind::Code(ed) => {
            let rel = tab
                .path
                .strip_prefix(&ws.project_path)
                .unwrap_or(&tab.path)
                .to_string_lossy()
                .into_owned();
            let active_row = ed.active_point().row;
            compute_breadcrumbs(&rel, &ed.buffer, active_row).join("  ›  ")
        }
        OpenDocumentKind::UpdateCenter => "Nakroth  ›  Update Center".into(),
        _ => tab.path.display().to_string(),
    };
    let breadcrumbs = h_flex()
        .h(px(26.0))
        .w_full()
        .px(px(12.0))
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .text_size(px(11.5))
        .text_color(t.text_secondary)
        .child(crumbs_text);

    // 3. Content Area (Dispatched to Code Editor, Live Document Preview, OR Native Specialized Viewer)
    let content = match &tab.kind {
        OpenDocumentKind::Code(ed) => {
            if ws.preview_mode_tabs.contains(&tab.path) {
                render_code_document_preview(ws, ed, &tab.path, cx)
            } else {
                render_code_editor(ws, ed, &tab.path, displayed_idx, false, cx)
            }
        }
        OpenDocumentKind::Sqlite { tables, selected_table, headers, rows } => {
            render_sqlite_viewer(ws, tables, selected_table, headers, rows, cx)
        }
        OpenDocumentKind::CsvTable { headers, rows } => {
            render_table_grid(ws, headers, rows)
        }
        OpenDocumentKind::HexBinary { format_label, rows } => {
            render_hex_viewer(ws, format_label, rows, cx)
        }
        OpenDocumentKind::ZipArchive { entries } => {
            render_zip_viewer(ws, entries)
        }
        OpenDocumentKind::ImagePreview { path, width, height } => {
            v_flex()
                .flex_1()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .bg(t.bg_editor)
                .child(img(path.clone()).max_w(px(640.0)).max_h(px(420.0)))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_secondary)
                        .child(format!("{} × {} px · {}", width, height, path.display())),
                )
        }
        OpenDocumentKind::GitGraph { commits } => render_git_graph_viewer(ws, commits, cx),
        OpenDocumentKind::Settings(active_settings) => {
            crate::settings_and_viewers::render_settings_center_tab(ws, *active_settings, cx)
        }
        OpenDocumentKind::FluxDoc(doc) => {
            crate::settings_and_viewers::render_fluxdoc_viewer(ws, doc)
        }
        OpenDocumentKind::Notebook(nb, _) => {
            crate::settings_and_viewers::render_notebook_viewer(ws, nb, cx)
        }
        OpenDocumentKind::DiffReview(sess) => {
            crate::settings_and_viewers::render_diff_review_viewer(ws, sess, cx)
        }
        OpenDocumentKind::ExtensionDetail {
            item,
            readme,
            animated_frames,
            anim_tick,
            loading,
        } => render_extension_detail_viewer(ws, item, readme, animated_frames, *anim_tick, *loading, cx),
        OpenDocumentKind::ExtensionWebview {
            panel_id,
            title,
            url,
            html_preview,
            edge_launched,
            ..
        } => render_extension_webview_viewer(
            ws,
            panel_id,
            title,
            url,
            html_preview,
            *edge_launched,
            cx,
        ),
        OpenDocumentKind::UpdateCenter => crate::update_ui::render_update_center_tab(ws, cx),
        OpenDocumentKind::Analytics => crate::analytics_views::render_analytics_dashboard(ws, cx),
        OpenDocumentKind::PowerStudio(kind) => crate::studios_host::render_power_studio_tab(ws, *kind, cx),
    };

    // Optional Inline Find Bar (Ctrl+F)
    let mut stage = v_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .bg(t.bg_editor)
        .child(tab_strip)
        .when(!matches!(tab.kind, OpenDocumentKind::ExtensionWebview { .. }), |s| s.child(breadcrumbs));

    if ws.editor_find_open {
        let find_focused = ws.input_target == InputTarget::EditorFind;
        stage = stage.child(
            h_flex()
                .h(px(34.0))
                .w_full()
                .px(px(12.0))
                .gap(px(8.0))
                .items_center()
                .bg(t.bg_panel)
                .border_b_1()
                .border_color(t.border_hairline)
                .child(
                    h_flex()
                        .w(px(260.0))
                        .h(px(24.0))
                        .px(px(8.0))
                        .rounded(px(5.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(if find_focused { palette.primary } else { t.border_subtle })
                        .items_center()
                        .cursor_text()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.input_target = InputTarget::EditorFind;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .rounded(px(3.0))
                                .when(find_focused && ws.input_all_selected && !ws.editor_find_query.is_empty(), |el| {
                                    el.px(px(3.0)).bg(gpui::rgba(0xdc262655))
                                })
                                .text_size(px(12.0))
                                .text_color(if ws.editor_find_query.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .child(if ws.editor_find_query.is_empty() {
                                    if find_focused { "│ Find in file...".to_string() } else { "Find in file (Enter)...".to_string() }
                                } else if find_focused {
                                    format!("{}│", ws.editor_find_query)
                                } else {
                                    ws.editor_find_query.clone()
                                }),
                        ),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_popover))
                        .text_size(px(11.0))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.editor_find_next(false);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Prev")),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_popover))
                        .text_size(px(11.0))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.editor_find_next(true);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Next")),
                )
                .child(
                    h_flex()
                        .ml_auto()
                        .size(px(22.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.editor_find_open = false;
                                this.input_target = InputTarget::Editor;
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/x.svg").size(px(12.0)).text_color(t.text_secondary)),
                ),
        );
    }

    // Optional Side-by-Side Split Editor Pane
    if let Some(split_idx) = ws.split_tab_idx {
        let split_width = ((ws.last_viewport_w - 50.0
            - if ws.docks.left_visible { ws.docks.left_width } else { 0.0 }
            - if ws.docks.right_visible { ws.docks.right_width } else { 0.0 }) / 2.0).max(200.0);
        if let Some(split_tab) = ws.open_tabs.get(split_idx) {
            if let OpenDocumentKind::Code(split_ed) = &split_tab.kind {
                let split_pane = v_flex()
                    .w(px(split_width))
                    .min_w_0()
                    .flex_shrink_0()
                    .h_full()
                    .border_l_1()
                    .border_color(t.border_hairline)
                    .child(
                        h_flex()
                            .h(px(26.0))
                            .w_full()
                            .px(px(10.0))
                            .justify_between()
                            .items_center()
                            .bg(t.bg_panel)
                            .border_b_1()
                            .border_color(t.border_hairline)
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(palette.primary)
                                    .child(format!("Split · {}", split_tab.title)),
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
                                            this.split_tab_idx = None;
                                            this.primary_tab_idx = None;
                                            this.split_focused_right = false;
                                            cx.notify();
                                        }),
                                    )
                                    .child(svg().path("fluxicon/x.svg").size(px(11.0)).text_color(t.text_muted)),
                            ),
                    )
                    .child(render_code_editor(ws, split_ed, &split_tab.path, split_idx, true, cx));
                return stage.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .size_full()
                        .overflow_hidden()
                        .child(div().w(px(split_width)).h_full().min_w_0().flex_shrink_0()
                            .overflow_hidden().child(content))
                        .child(split_pane),
                );
            }
        }
    }

    if ws.web_preview_split.open {
        return stage.child(
            div()
                .flex()
                .flex_row()
                .flex_1()
                .size_full()
                .min_h_0()
                .overflow_hidden()
                .child(content)
                .child(crate::v112_features::render_embedded_web_preview_pane(ws, cx)),
        );
    }

    stage.child(content)
}

fn vsix_token_color(kind: vsix_ext::runtime::VsixTokenKind, s: &theme_core::SyntaxTheme) -> Rgba {
    match kind {
        vsix_ext::runtime::VsixTokenKind::Comment => s.comment,
        vsix_ext::runtime::VsixTokenKind::String => s.string,
        vsix_ext::runtime::VsixTokenKind::Keyword => s.keyword,
        vsix_ext::runtime::VsixTokenKind::Function => s.function,
        vsix_ext::runtime::VsixTokenKind::TypeName => s.type_name,
        vsix_ext::runtime::VsixTokenKind::Number => s.number,
        vsix_ext::runtime::VsixTokenKind::Operator => s.operator,
    }
}

fn render_highlighted_preview_code_line(
    ws: &NakrothRootWindow,
    line: &str,
    lang: LanguageId,
    lang_hint: &str,
    font_sz: f32,
) -> Div {
    let t = &ws.theme;
    let display = if line.is_empty() { " " } else { line };
    let mut highlights: Vec<(std::ops::Range<usize>, gpui::HighlightStyle)> = Vec::new();

    let spans = highlight_line(display, lang);
    if !spans.is_empty() {
        for sp in spans {
            let s = sp.byte_range.start;
            let e = sp.byte_range.end;
            if s < e
                && e <= display.len()
                && display.is_char_boundary(s)
                && display.is_char_boundary(e)
            {
                highlights.push((
                    s..e,
                    gpui::HighlightStyle {
                        color: Some(sp.capture.color(&t.syntax).into()),
                        ..Default::default()
                    },
                ));
            }
        }
    } else {
        let vsix_spans = ws.vsix_runtime.highlight_line(lang_hint, display);
        for (range, kind) in vsix_spans {
            let s = range.start;
            let e = range.end;
            if s < e
                && e <= display.len()
                && display.is_char_boundary(s)
                && display.is_char_boundary(e)
            {
                highlights.push((
                    s..e,
                    gpui::HighlightStyle {
                        color: Some(vsix_token_color(kind, &t.syntax).into()),
                        ..Default::default()
                    },
                ));
            }
        }
    }

    let styled = if highlights.is_empty() {
        gpui::StyledText::new(display.to_string())
    } else {
        gpui::StyledText::new(display.to_string()).with_highlights(highlights)
    };

    div()
        .w_full()
        .min_w_0()
        .font_family(crate::resolved_mono_font(&ws.settings.editor_font_family))
        .text_size(px(font_sz))
        .line_height(px((font_sz * 1.55).round()))
        .text_color(t.text_primary)
        .child(styled)
}

fn render_md_inline_styled(
    parsed: &crate::v114_features::ParsedInlineText,
    t: &theme_core::NakrothTheme,
    palette: &theme_core::ProjectColorPalette,
) -> gpui::StyledText {
    use crate::v114_features::InlineStyleKind;
    let text = if parsed.plain.is_empty() {
        " ".to_string()
    } else {
        parsed.plain.clone()
    };
    if parsed.spans.is_empty() {
        return gpui::StyledText::new(text);
    }
    let mut highlights: Vec<(std::ops::Range<usize>, gpui::HighlightStyle)> =
        Vec::with_capacity(parsed.spans.len());
    for (range, kind) in &parsed.spans {
        if range.start >= range.end
            || range.end > text.len()
            || !text.is_char_boundary(range.start)
            || !text.is_char_boundary(range.end)
        {
            continue;
        }
        let style = match kind {
            InlineStyleKind::Bold => gpui::HighlightStyle {
                color: Some(t.text_primary.into()),
                font_weight: Some(gpui::FontWeight::SEMIBOLD),
                ..Default::default()
            },
            InlineStyleKind::Italic => gpui::HighlightStyle {
                font_style: Some(gpui::FontStyle::Italic),
                ..Default::default()
            },
            InlineStyleKind::Code => gpui::HighlightStyle {
                color: Some(t.text_primary.into()),
                background_color: Some(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.10 }.into()),
                ..Default::default()
            },
            InlineStyleKind::Strikethrough => gpui::HighlightStyle {
                color: Some(t.text_muted.into()),
                strikethrough: Some(gpui::StrikethroughStyle {
                    thickness: px(1.0),
                    color: Some(t.text_muted.into()),
                }),
                ..Default::default()
            },
            InlineStyleKind::Link => gpui::HighlightStyle {
                color: Some(palette.primary.into()),
                underline: Some(gpui::UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(palette.primary.into()),
                    wavy: false,
                }),
                ..Default::default()
            },
        };
        highlights.push((range.clone(), style));
    }
    gpui::StyledText::new(text).with_highlights(highlights)
}

std::thread_local! {
    static MD_PREVIEW_CACHE: std::cell::RefCell<
        Option<(std::path::PathBuf, u64, usize, std::sync::Arc<crate::v114_features::ParsedMarkdownDoc>)>
    > = const { std::cell::RefCell::new(None) };
    static JSON_PREVIEW_CACHE: std::cell::RefCell<
        Option<(std::path::PathBuf, u64, usize, std::sync::Arc<Vec<String>>)>
    > = const { std::cell::RefCell::new(None) };
}

pub(super) fn release_document_preview_cache() {
    MD_PREVIEW_CACHE.with(|cache| { cache.borrow_mut().take(); });
    JSON_PREVIEW_CACHE.with(|cache| { cache.borrow_mut().take(); });
}

fn get_cached_markdown_doc(
    path: &std::path::Path,
    ed: &editor_view::EditorViewState,
) -> std::sync::Arc<crate::v114_features::ParsedMarkdownDoc> {
    let ver = ed.buffer.version;
    let len = ed.buffer.len_bytes();
    MD_PREVIEW_CACHE.with(|cell| {
        if let Ok(guard) = cell.try_borrow() {
            if let Some((ref cp, cv, cl, ref doc)) = *guard {
                if cp == path && cv == ver && cl == len {
                    return std::sync::Arc::clone(doc);
                }
            }
        }
        let total_lines = ed.buffer.len_lines();
        let mut full_text = String::with_capacity(len.min(512 * 1024));
        for r in 0..total_lines {
            full_text.push_str(&ed.buffer.line_text(r));
            full_text.push('\n');
        }
        let doc = std::sync::Arc::new(crate::v114_features::parse_markdown_document(&full_text));
        if let Ok(mut guard) = cell.try_borrow_mut() {
            *guard = Some((path.to_path_buf(), ver, len, std::sync::Arc::clone(&doc)));
        }
        doc
    })
}

fn get_cached_json_lines(
    path: &std::path::Path,
    ed: &editor_view::EditorViewState,
) -> std::sync::Arc<Vec<String>> {
    let ver = ed.buffer.version;
    let len = ed.buffer.len_bytes();
    JSON_PREVIEW_CACHE.with(|cell| {
        if let Ok(guard) = cell.try_borrow() {
            if let Some((ref cp, cv, cl, ref lines)) = *guard {
                if cp == path && cv == ver && cl == len {
                    return std::sync::Arc::clone(lines);
                }
            }
        }
        let total_lines = ed.buffer.len_lines();
        let mut full_text = String::with_capacity(len.min(512 * 1024));
        for r in 0..total_lines {
            full_text.push_str(&ed.buffer.line_text(r));
            full_text.push('\n');
        }
        let pretty = serde_json::from_str::<serde_json::Value>(&full_text)
            .ok()
            .and_then(|v| serde_json::to_string_pretty(&v).ok())
            .unwrap_or(full_text);
        let vec_lines: Vec<String> = pretty.lines().map(|l| l.to_string()).collect();
        let arc = std::sync::Arc::new(vec_lines);
        if let Ok(mut guard) = cell.try_borrow_mut() {
            *guard = Some((path.to_path_buf(), ver, len, std::sync::Arc::clone(&arc)));
        }
        arc
    })
}

fn render_code_document_preview(
    ws: &NakrothRootWindow,
    ed: &editor_view::EditorViewState,
    path: &std::path::Path,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    use crate::v114_features::{MdBlock, MdCalloutKind};
    let t = &ws.theme;
    let palette = ws.project_palette();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let toc_open = ws.v114.doc_preview_toc_open;

    // Show full normal docs (<= 240 blocks) continuously without Prev/Next section boxes;
    // only massive specs (> 240 blocks) auto-window to keep RAM flat.
    const MD_BLOCKS_PER_PAGE: usize = 240;
    const JSON_LINES_PER_PAGE: usize = 240;

    let (total_lines, word_count, tasks_done, tasks_total, md_doc_opt, json_lines_opt) =
        if ext == "svg" {
            (ed.buffer.len_lines(), 0usize, 0usize, 0usize, None, None)
        } else if ext == "json" {
            let jl = get_cached_json_lines(path, ed);
            (jl.len(), 0usize, 0usize, 0usize, None, Some(jl))
        } else {
            let doc = get_cached_markdown_doc(path, ed);
            (
                doc.total_lines,
                doc.word_count,
                doc.tasks_done,
                doc.tasks_total,
                Some(doc),
                None,
            )
        };

    let read_mins = ((word_count + 199) / 200).max(1);
    let stats_label = if ext == "md" || ext == "markdown" || md_doc_opt.is_some() {
        format!("{total_lines} lines · {word_count} words · ~{read_mins}m")
    } else {
        format!("{total_lines} lines")
    };

    // Flush-left, 100% full-width reading canvas (works cleanly in both single-pane and split-pane!)
    let mut inner = v_flex()
        .w_full()
        .flex_shrink_0()
        .min_w_0()
        .px(px(28.0))
        .pt(px(12.0))
        .pb(px(72.0))
        .gap(px(8.0));

    // Clean minimal micro-bar (zero duplicate Rendered/Raw toggle — tab bar already has Preview/Source!)
    let top_strip = h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(stats_label),
        )
        .when(
            md_doc_opt
                .as_ref()
                .map(|d| !d.toc.is_empty())
                .unwrap_or(false),
            |el| {
                el.child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(5.0))
                        .bg(if toc_open { palette.subtle_bg } else { t.bg_panel })
                        .border_1()
                        .border_color(if toc_open { palette.primary } else { t.border_hairline })
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(if toc_open { t.text_primary } else { t.text_secondary })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.v114.doc_preview_toc_open =
                                    !this.v114.doc_preview_toc_open;
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Outline")),
                )
            },
        );
    inner = inner.child(top_strip);

    if tasks_total > 0 {
        let pct = ((tasks_done * 100) / tasks_total.max(1)).min(100);
        let pct_f = (tasks_done as f32 / tasks_total.max(1) as f32).clamp(0.0, 1.0);
        inner = inner.child(
            h_flex()
                .w_full()
                .gap(px(10.0))
                .items_center()
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.accent_emerald)
                        .child(format!("✓ {tasks_done}/{tasks_total} tasks ({pct}%)")),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(4.0))
                        .rounded(px(99.0))
                        .bg(t.bg_panel)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(pct_f))
                                .rounded(px(99.0))
                                .bg(t.accent_emerald),
                        ),
                ),
        );
    }

    let make_section_nav = |cur_page: usize,
                            total_pages: usize,
                            start_idx: usize,
                            end_idx: usize,
                            total_items: usize,
                            unit_label: &'static str,
                            cx: &mut Context<NakrothRootWindow>|
     -> Div {
        let can_prev = cur_page > 0;
        let can_next = cur_page + 1 < total_pages;
        h_flex()
            .w_full()
            .px(px(12.0))
            .py(px(7.0))
            .rounded(px(7.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_hairline)
            .justify_between()
            .items_center()
            .child(
                div()
                    .px(px(9.0))
                    .py(px(3.5))
                    .rounded(px(5.0))
                    .bg(if can_prev { t.bg_elevated } else { t.bg_editor })
                    .border_1()
                    .border_color(if can_prev { t.border_subtle } else { t.border_hairline })
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .text_color(if can_prev { t.text_primary } else { t.text_muted })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if this.v114.doc_preview_page > 0 {
                                this.v114.doc_preview_page -= 1;
                                this.doc_preview_scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
                                cx.notify();
                            }
                        }),
                    )
                    .child("‹ Prev Section"),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child(format!(
                        "Section {} / {}  ·  {} {}-{} of {}  (Low-RAM Windowed)",
                        cur_page + 1,
                        total_pages,
                        unit_label,
                        start_idx + 1,
                        end_idx,
                        total_items
                    )),
            )
            .child(
                div()
                    .px(px(9.0))
                    .py(px(3.5))
                    .rounded(px(5.0))
                    .bg(if can_next { t.bg_elevated } else { t.bg_editor })
                    .border_1()
                    .border_color(if can_next { t.border_subtle } else { t.border_hairline })
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .text_color(if can_next { t.text_primary } else { t.text_muted })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if cur_page + 1 < total_pages {
                                this.v114.doc_preview_page = cur_page + 1;
                                this.doc_preview_scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
                                cx.notify();
                            }
                        }),
                    )
                    .child("Next Section ›"),
            )
    };

    let mut toc_sidebar_opt: Option<Div> = None;

    if ext == "svg" {
        inner = inner.child(
            h_flex()
                .w_full()
                .min_h(px(260.0))
                .p(px(24.0))
                .rounded(px(10.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_hairline)
                .justify_center()
                .items_center()
                .child(
                    img(path.to_path_buf())
                        .max_w(px(540.0))
                        .max_h(px(420.0))
                        .with_fallback(|| {
                            div().child(i18n::tr("Unable to display this SVG. Check the markup and image dimensions in Source."))
                                .into_any_element()
                        }),
                ),
        );
    } else if let Some(json_lines) = json_lines_opt {
        let total_pages = (json_lines.len() + JSON_LINES_PER_PAGE - 1).max(1) / JSON_LINES_PER_PAGE;
        let cur_page = ws.v114.doc_preview_page.min(total_pages.saturating_sub(1));
        let start = cur_page * JSON_LINES_PER_PAGE;
        let end = (start + JSON_LINES_PER_PAGE).min(json_lines.len());
        if total_pages > 1 {
            inner = inner.child(make_section_nav(cur_page, total_pages, start, end, json_lines.len(), "Lines", cx));
        }
        let mut json_card = v_flex()
            .w_full()
            .p(px(16.0))
            .rounded(px(8.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_hairline)
            .gap(px(1.5));
        for ln in &json_lines[start..end] {
            json_card = json_card.child(render_highlighted_preview_code_line(
                ws,
                ln,
                LanguageId::Json,
                "json",
                12.5,
            ));
        }
        inner = inner.child(json_card);
        if total_pages > 1 {
            inner = inner.child(make_section_nav(cur_page, total_pages, start, end, json_lines.len(), "Lines", cx));
        }
    } else if let Some(doc) = md_doc_opt {
        let total_blocks = doc.blocks.len();
        let total_pages = (total_blocks + MD_BLOCKS_PER_PAGE - 1).max(1) / MD_BLOCKS_PER_PAGE;
        let cur_page = ws.v114.doc_preview_page.min(total_pages.saturating_sub(1));
        let start = cur_page * MD_BLOCKS_PER_PAGE;
        let end = (start + MD_BLOCKS_PER_PAGE).min(total_blocks);

        // Optional Collapsible Table of Contents (Outline) Sidebar
        if toc_open && !doc.toc.is_empty() {
            let mut toc_panel = v_flex()
                .id("doc-preview-toc-rail")
                .w(px(230.0))
                .h_full()
                .flex_shrink_0()
                .overflow_y_scroll()
                .bg(t.bg_panel)
                .border_r_1()
                .border_color(t.border_hairline)
                .p(px(12.0))
                .gap(px(3.0))
                .child(
                    div()
                        .pb(px(6.0))
                        .mb(px(4.0))
                        .border_b_1()
                        .border_color(t.border_hairline)
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(format!("OUTLINE ({})", doc.toc.len())),
                );
            for item in &doc.toc {
                let target_page = item.block_idx / MD_BLOCKS_PER_PAGE;
                let active_sec = target_page == cur_page;
                let pl_px = match item.level {
                    1 => 6.0,
                    2 => 14.0,
                    _ => 22.0,
                };
                toc_panel = toc_panel.child(
                    div()
                        .w_full()
                        .pl(px(pl_px))
                        .pr(px(6.0))
                        .py(px(4.0))
                        .rounded(px(5.0))
                        .bg(if active_sec { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(if item.level == 1 { 11.5 } else { 10.5 }))
                        .text_color(if active_sec { t.text_primary } else { t.text_secondary })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.v114.doc_preview_page = target_page;
                                this.doc_preview_scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
                                cx.notify();
                            }),
                        )
                        .child(item.title.clone()),
                );
            }
            toc_sidebar_opt = Some(div().h_full().flex_shrink_0().child(toc_panel));
        }

        if total_pages > 1 {
            inner = inner.child(make_section_nav(cur_page, total_pages, start, end, total_blocks, "Blocks", cx));
        }

        let base_dir = path.parent().map(|p| p.to_path_buf());
        for blk in &doc.blocks[start..end] {
            match blk {
                MdBlock::Heading { level, text } => {
                    let (sz, lh, pt, pb, has_rule, weight, col) = match level {
                        1 => (24.0, 32.0, 4.0, 8.0, true, gpui::FontWeight::BOLD, t.text_primary),
                        2 => (18.0, 26.0, 14.0, 4.0, false, gpui::FontWeight::SEMIBOLD, t.text_primary),
                        3 => (15.0, 22.0, 10.0, 2.0, false, gpui::FontWeight::SEMIBOLD, t.text_primary),
                        _ => (13.5, 20.0, 6.0, 0.0, false, gpui::FontWeight::MEDIUM, palette.primary),
                    };
                    let mut h_div = div()
                        .w_full()
                        .pt(px(pt))
                        .pb(px(pb))
                        .text_size(px(sz))
                        .font_weight(weight)
                        .line_height(px(lh))
                        .text_color(col)
                        .child(render_md_inline_styled(text, t, &palette));
                    if has_rule {
                        h_div = h_div.border_b_1().border_color(t.border_hairline);
                    }
                    inner = inner.child(h_div);
                }
                MdBlock::Paragraph(text) => {
                    inner = inner.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_size(px(14.0))
                            .line_height(px(23.5))
                            .text_color(t.text_secondary)
                            .child(render_md_inline_styled(text, t, &palette)),
                    );
                }
                MdBlock::Callout { kind, body } => {
                    let (label, accent) = match kind {
                        MdCalloutKind::Note => ("NOTE", t.text_secondary),
                        MdCalloutKind::Tip => ("TIP", t.accent_emerald),
                        MdCalloutKind::Important => ("IMPORTANT", palette.primary),
                        MdCalloutKind::Warning => ("WARNING", gpui::rgba(0xf59e0bff)),
                        MdCalloutKind::Caution => ("CAUTION", t.accent_danger),
                    };
                    inner = inner.child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .my(px(4.0))
                            .rounded(px(8.0))
                            .bg(t.bg_panel)
                            .border_1()
                            .border_color(Rgba { a: 0.35, ..accent })
                            .overflow_hidden()
                            .child(div().w(px(4.0)).h_full().bg(accent))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(14.0))
                                    .py(px(10.0))
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(accent)
                                            .child(label),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .line_height(px(21.0))
                                            .text_color(t.text_primary)
                                            .child(render_md_inline_styled(body, t, &palette)),
                                    ),
                            ),
                    );
                }
                MdBlock::Blockquote(text) => {
                    inner = inner.child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .my(px(3.0))
                            .rounded(px(6.0))
                            .bg(t.bg_panel)
                            .border_1()
                            .border_color(t.border_hairline)
                            .overflow_hidden()
                            .child(div().w(px(3.5)).h_full().bg(palette.primary))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(14.0))
                                    .py(px(9.0))
                                    .text_size(px(13.5))
                                    .line_height(px(21.0))
                                    .text_color(t.text_secondary)
                                    .child(render_md_inline_styled(text, t, &palette)),
                            ),
                    );
                }
                MdBlock::TaskItem { checked, text } => {
                    inner = inner.child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .pl(px(8.0))
                            .py(px(2.0))
                            .gap(px(9.0))
                            .items_start()
                            .child(if *checked {
                                div()
                                    .mt(px(3.0))
                                    .size(px(15.0))
                                    .rounded(px(3.5))
                                    .bg(t.accent_emerald)
                                    .flex()
                                    .justify_center()
                                    .items_center()
                                    .flex_shrink_0()
                                    .text_size(px(10.5))
                                    .text_color(t.bg_void)
                                    .child("✓")
                            } else {
                                div()
                                    .mt(px(3.0))
                                    .size(px(15.0))
                                    .rounded(px(3.5))
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .bg(t.bg_panel)
                                    .flex_shrink_0()
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.5))
                                    .line_height(px(22.0))
                                    .text_color(if *checked { t.text_primary } else { t.text_secondary })
                                    .child(render_md_inline_styled(text, t, &palette)),
                            ),
                    );
                }
                MdBlock::Bullet { indent, text } => {
                    let extra_pl = (*indent as f32) * 14.0;
                    inner = inner.child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .pl(px(10.0 + extra_pl))
                            .gap(px(9.0))
                            .items_start()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(22.0))
                                    .text_color(palette.primary)
                                    .child("•"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.5))
                                    .line_height(px(22.0))
                                    .text_color(t.text_secondary)
                                    .child(render_md_inline_styled(text, t, &palette)),
                            ),
                    );
                }
                MdBlock::Numbered { num, text } => {
                    inner = inner.child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .pl(px(10.0))
                            .gap(px(8.0))
                            .items_start()
                            .child(
                                div()
                                    .min_w(px(18.0))
                                    .text_size(px(13.0))
                                    .line_height(px(22.0))
                                    .text_color(palette.primary)
                                    .child(format!("{num}.")),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.5))
                                    .line_height(px(22.0))
                                    .text_color(t.text_secondary)
                                    .child(render_md_inline_styled(text, t, &palette)),
                            ),
                    );
                }
                MdBlock::CodeBlock { lang, code, line_count } => {
                    let code_lang = LanguageId::from_ext(lang);
                    let copy_text = code.clone();
                    let lang_badge = if lang.is_empty() {
                        format!("CODE · {line_count}L")
                    } else {
                        format!("{} · {line_count}L", lang.to_ascii_uppercase())
                    };
                    let mut code_body = v_flex()
                        .w_full()
                        .min_w_0()
                        .px(px(14.0))
                        .py(px(10.0))
                        .gap(px(1.5));
                    let cap = 120usize;
                    for cl in code.lines().take(cap) {
                        code_body = code_body.child(render_highlighted_preview_code_line(
                            ws,
                            cl,
                            code_lang,
                            lang,
                            12.5,
                        ));
                    }
                    if *line_count > cap {
                        code_body = code_body.child(
                            div()
                                .pt(px(6.0))
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(format!(
                                    "… {} more lines (switch to Edit Source or Copy to view full block)",
                                    line_count - cap
                                )),
                        );
                    }
                    inner = inner.child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .my(px(4.0))
                            .rounded(px(8.0))
                            .bg(t.bg_panel)
                            .border_1()
                            .border_color(t.border_subtle)
                            .overflow_hidden()
                            .child(
                                h_flex()
                                    .w_full()
                                    .h(px(30.0))
                                    .px(px(12.0))
                                    .bg(t.bg_elevated)
                                    .border_b_1()
                                    .border_color(t.border_hairline)
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .child(lang_badge),
                                    )
                                    .child(
                                        div()
                                            .px(px(8.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(t.bg_panel)
                                            .border_1()
                                            .border_color(t.border_hairline)
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(palette.primary))
                                            .text_size(px(10.5))
                                            .text_color(t.text_secondary)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, _win, cx| {
                                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                                        copy_text.clone(),
                                                    ));
                                                    this.settings_status_toast =
                                                        "Copied code block to clipboard".to_string();
                                                    cx.notify();
                                                }),
                                            )
                                            .child(i18n::tr("Copy")),
                                    ),
                            )
                            .child(code_body),
                    );
                }
                MdBlock::Table { headers, rows } => {
                    let mut tbl = v_flex()
                        .w_full()
                        .min_w_0()
                        .my(px(4.0))
                        .rounded(px(8.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(t.border_subtle)
                        .overflow_hidden();
                    let mut hdr_row = h_flex()
                        .w_full()
                        .bg(t.bg_elevated)
                        .border_b_1()
                        .border_color(t.border_subtle);
                    for hcell in headers {
                        hdr_row = hdr_row.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px(px(12.0))
                                .py(px(8.0))
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(hcell.clone()),
                        );
                    }
                    tbl = tbl.child(hdr_row);
                    for (r_idx, r_cells) in rows.iter().take(80).enumerate() {
                        let row_bg = if r_idx % 2 == 1 {
                            Rgba { a: 0.35, ..t.bg_elevated }
                        } else {
                            t.bg_panel
                        };
                        let mut tr = h_flex()
                            .w_full()
                            .bg(row_bg)
                            .border_b_1()
                            .border_color(t.border_hairline);
                        let col_n = headers.len().max(r_cells.len());
                        for ci in 0..col_n {
                            let cell_txt = r_cells.get(ci).cloned().unwrap_or_default();
                            tr = tr.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(12.0))
                                    .py(px(7.0))
                                    .text_size(px(12.0))
                                    .line_height(px(19.0))
                                    .text_color(t.text_secondary)
                                    .child(cell_txt),
                            );
                        }
                        tbl = tbl.child(tr);
                    }
                    inner = inner.child(tbl);
                }
                MdBlock::HtmlCardGrid(cards) => {
                    let mut grid = v_flex().w_full().min_w_0().my(px(4.0)).gap(px(10.0));
                    for row_pair in cards.chunks(2) {
                        let mut row_el = h_flex().w_full().min_w_0().gap(px(10.0)).items_start();
                        for card in row_pair {
                            let img_resolved = card.image_src.as_ref().and_then(|src| {
                                let cand = std::path::PathBuf::from(src);
                                let full = if cand.is_absolute() {
                                    cand
                                } else if let Some(ref bd) = base_dir {
                                    bd.join(src)
                                } else {
                                    cand
                                };
                                if full.is_file() { Some(full) } else { None }
                            });
                            let mut c_div = v_flex()
                                .flex_1()
                                .min_w_0()
                                .p(px(14.0))
                                .gap(px(8.0))
                                .rounded(px(8.0))
                                .bg(t.bg_panel)
                                .border_1()
                                .border_color(t.border_hairline);
                            if !card.title.plain.is_empty() {
                                c_div = c_div.child(
                                    div()
                                        .w_full()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(render_md_inline_styled(&card.title, t, &palette)),
                                );
                            }
                            if !card.body.plain.is_empty() {
                                c_div = c_div.child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .text_size(px(12.5))
                                        .line_height(px(20.0))
                                        .text_color(t.text_secondary)
                                        .child(render_md_inline_styled(&card.body, t, &palette)),
                                );
                            }
                            if let Some(img_path) = img_resolved {
                                c_div = c_div.child(
                                    img(img_path)
                                        .w_full()
                                        .max_h(px(240.0))
                                        .rounded(px(6.0))
                                        .object_fit(gpui::ObjectFit::Contain),
                                );
                            }
                            row_el = row_el.child(c_div);
                        }
                        grid = grid.child(row_el);
                    }
                    inner = inner.child(grid);
                }
                MdBlock::Image { alt, src } => {
                    let cand = std::path::PathBuf::from(src);
                    let resolved = if cand.is_absolute() {
                        cand
                    } else if let Some(ref bd) = base_dir {
                        bd.join(src)
                    } else {
                        cand
                    };
                    if resolved.is_file() {
                        inner = inner.child(
                            v_flex()
                                .w_full()
                                .p(px(10.0))
                                .gap(px(6.0))
                                .rounded(px(8.0))
                                .bg(t.bg_panel)
                                .border_1()
                                .border_color(t.border_hairline)
                                .items_center()
                                .child(
                                    img(resolved)
                                        .max_w(px(680.0))
                                        .max_h(px(380.0))
                                        .object_fit(gpui::ObjectFit::Contain),
                                )
                                .when(!alt.is_empty(), |el| {
                                    el.child(div().text_size(px(10.5)).text_color(t.text_muted).child(alt.clone()))
                                }),
                        );
                    } else {
                        inner = inner.child(
                            div()
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.bg_panel)
                                .border_1()
                                .border_color(t.border_hairline)
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(format!("Image: {} ({})", if alt.is_empty() { src } else { alt }, src)),
                        );
                    }
                }
                MdBlock::HorizontalRule => {
                    inner = inner.child(div().w_full().my(px(8.0)).h(px(1.0)).bg(t.border_subtle));
                }
            }
        }

        if total_pages > 1 {
            inner = inner.child(make_section_nav(cur_page, total_pages, start, end, total_blocks, "Blocks", cx));
        }
    }

    let scroll_pane = div()
        .id("editor-doc-preview-scroll")
        .flex_1()
        .size_full()
        .min_h_0()
        .min_w_0()
        .overflow_y_scroll()
        .track_scroll(&ws.doc_preview_scroll_handle)
        .child(inner);

    let mut stage = h_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .bg(ws.surface_bg_for(crate::v112_features::GlassSurfaceKind::Content, t.bg_editor));
    if let Some(toc_rail) = toc_sidebar_opt {
        stage = stage.child(toc_rail);
    }
    stage.child(scroll_pane)
}

fn styled_code_segment(
    line: &str, range: std::ops::Range<usize>, colors: &[(std::ops::Range<usize>, Rgba)], tab: usize,
    marks: &[crate::editor_decorations::Mark<'_>],
    labels: &[(std::ops::Range<usize>, gpui::HighlightStyle)],
) -> (gpui::StyledText, usize) {
    use editor_view::wrap::display_width;
    let segment = &line[range.clone()];
    let mut expanded = String::with_capacity(segment.len());
    let mut tabs = Vec::new();
    let mut last = 0;
    let mut cells = 0;
    for (i,_) in segment.match_indices('\t') {
        let run = &segment[last..i];
        expanded.push_str(run);
        cells += display_width(run,tab);
        let pad = tab - cells % tab;
        expanded.extend(std::iter::repeat_n(' ',pad));
        cells += pad;
        last = i+1;
        tabs.push((last,expanded.len()-last));
    }
    expanded.push_str(&segment[last..]);
    cells += display_width(&segment[last..],tab);
    let index = |byte: usize| {
        let at = byte - range.start;
        let count = tabs.partition_point(|(end,_)| *end <= at);
        at + if count==0 {0} else {tabs[count-1].1}
    };
    let first = colors.partition_point(|(span,_)| span.end <= range.start);
    let mut runs = Vec::new();
    let mut previous = range.start;
    for (span, color) in &colors[first..] {
        if span.start >= range.end { break; }
        let a = span.start.max(previous);
        let b = span.end.min(range.end);
        if a < b && line.get(a..b).is_some() {
            runs.push((index(a)..index(b), gpui::HighlightStyle {color:Some((*color).into()), ..Default::default()}));
            previous = b;
        }
    }
    if !marks.is_empty() {
        let overlays = marks.iter().map(|m| (&m.span, m.highlight))
            .chain(labels.iter().map(|(r, style)| (r, *style))).filter_map(|(span, style)| {
            let a = span.start.max(range.start);
            let b = span.end.min(range.end);
            (a < b).then(|| (index(a)..index(b), style))
        }).collect::<Vec<_>>();
        runs = gpui::combine_highlights(runs, overlays.iter().cloned()).map(|(span, mut style)| {
            if let Some(color) = overlays.iter().rev().find_map(|(r, mark)| mark.color.filter(|_| r.contains(&span.start))) {
                style.color = Some(color);
            }
            (span, style)
        }).collect();
    }
    if expanded.is_empty() { expanded.push(' '); }
    (gpui::StyledText::new(expanded).with_highlights(runs),cells)
}

const MINIMAP_COLS: usize = 76;
const MINIMAP_MAX_HEIGHT: usize = 1536;

type SyntaxRuns = Vec<(std::ops::Range<usize>, Rgba)>;

#[derive(PartialEq)]
struct MinimapKey {
    decoration_generation: u64,
    buffer: editor_core::BufferId,
    version: u64,
    cols: usize,
    tab: usize,
    height: usize,
    language: LanguageId,
    ext: String,
    palette: [Rgba; 15],
}

pub(super) struct MinimapCache {
    key: MinimapKey,
    image: std::sync::Arc<gpui::RenderImage>,
}

fn minimap_height(pane: f32, total: usize) -> f32 {
    pane.min(total as f32 * 3.).max(1.)
}

fn minimap_thumb(top: usize, visible: usize, total: usize, height: f32) -> (f32, f32) {
    let scale = height / total.max(1) as f32;
    let h = (visible.min(total.saturating_sub(top)) as f32 * scale).max(8.).min(height);
    ((top as f32 * scale).min(height - h), h)
}

fn minimap_raster(
    buffer: &editor_core::TextBuffer, layout: &editor_view::wrap::Layout, height: usize,
    foreground: Rgba, highlight: impl Fn(&str) -> SyntaxRuns,
) -> image::RgbaImage {
    let mut image = image::RgbaImage::new(MINIMAP_COLS as u32, height as u32);
    let samples = layout.total.min(height);
    let mut sample = 0;
    let visual_at = |i: usize| minimap_row(i as f32, samples as f32, layout.total);
    while sample < samples {
        let row = layout.source_row(visual_at(sample));
        let start = layout.top(row);
        let end = layout.top(row + 1);
        let source = buffer.rope.line(row);
        // Bound the work for minified lines. Only sample a prefix when wrapping is off.
        let limit = if layout.cols == 0 { MINIMAP_COLS * 4 } else { 2048 };
        let mut text = match layout.projection(row) {
            Some(line) => line.text.chars().take(limit).collect(),
            None => source.slice(..source.len_chars().min(limit)).to_string(),
        };
        if text.ends_with('\n') { text.pop(); }
        let mut colors = highlight(&text);
        let line = layout.segments(&text);
        while sample < samples && visual_at(sample) < end {
            let part = visual_at(sample) - start;
            let range = match line.wrap_ranges().get(part) {
                Some(range) => range.clone(),
                None => {
                    // Sample deep continuations of exceptionally long lines without allocating the full line.
                    let offset = source.len_chars() * part / (end - start);
                    text = source.slice(offset..(offset + MINIMAP_COLS).min(source.len_chars())).to_string();
                    colors = highlight(&text);
                    0..text.len()
                }
            };
            let y = sample * height / samples;
            sample += 1;
            let pitch = sample * height / samples - y;
            let baseline = y + usize::from(pitch >= 3);
            let mut token = colors.partition_point(|(span, _)| span.end <= range.start);
            for (byte, glyph, cells) in editor_view::wrap::grapheme_cells(&text[range.clone()], layout.tab) {
                if cells.start >= MINIMAP_COLS { break; }
                if glyph.trim().is_empty() { continue; }
                let at = range.start + byte;
                while token < colors.len() && colors[token].0.end <= at { token += 1; }
                let color = colors.get(token).filter(|(r, _)| r.contains(&at)).map_or(foreground, |(_, c)| *c);
                let [r, g, b, a] = u32::from(color).to_be_bytes();
                let ch = glyph.as_bytes()[0];
                let tall = ch.is_ascii_uppercase() || ch.is_ascii_digit() || matches!(ch, b'b'|b'd'|b'f'|b'h'|b'k'|b'l'|b't'|b'('|b')'|b'{'|b'}');
                let ink = if tall { 0.92 } else if ch.is_ascii_punctuation() { 0.54 } else { 0.76 };
                for x in cells.take_while(|&x| x < MINIMAP_COLS) {
                    image.put_pixel(x as u32, baseline as u32, image::Rgba([r,g,b,(a as f32 * ink) as u8]));
                    if pitch >= 3 && (tall || matches!(ch, b'g'|b'j'|b'p'|b'q'|b'y')) {
                        let extra = if tall { y } else { baseline + 1 };
                        image.put_pixel(x as u32, extra as u32, image::Rgba([r,g,b,a / 2]));
                    }
                }
            }
        }
    }
    image
}

fn minimap_row(y: f32, height: f32, total: usize) -> usize {
    let fraction = (y / (height - 1.).max(1.)).clamp(0., 1.);
    (fraction * total.saturating_sub(1) as f32).round() as usize
}

fn minimap_scroll(row: usize, grab: usize, total: usize, visible: usize, beyond: bool) -> usize {
    row.saturating_sub(grab).min(editor_view::ViewportMetrics::last_top_row(total, visible, beyond))
}

impl NakrothRootWindow {
    pub fn minimap_cache_bytes(&self) -> usize {
        self.minimap_cache.iter().filter_map(|slot| {
            slot.borrow().as_ref().map(|map| map.key.height * MINIMAP_COLS * 4)
        }).sum()
    }

    pub(super) fn release_minimap(&mut self, pane: usize) {
        if let Some(old) = self.minimap_cache[pane].get_mut().take() {
            self.retired_previews.push(old.image);
        }
    }

    fn code_colors(&self, text: &str, lang: LanguageId, ext: &str) -> SyntaxRuns {
        let syntax = &self.theme.syntax;
        let spans = highlight_line(text, lang);
        if spans.is_empty() {
            self.vsix_runtime.highlight_line(ext, text).into_iter()
                .map(|(range, kind)| (range, vsix_token_color(kind, syntax))).collect()
        } else {
            spans.into_iter().map(|s| (s.byte_range, s.capture.color(syntax))).collect()
        }
    }

    pub(super) fn scroll_minimap(&mut self, tab: usize, right: bool, y: f32, grab: Option<(f32, usize)>) {
        let Some(bounds) = self.editor_bounds[right as usize].get() else { return };
        let Some(crate::OpenTab { kind: OpenDocumentKind::Code(ed), .. }) = self.open_tabs.get(tab) else { return };
        let total = self.editor_layout(ed, right).0.total;
        let visible = self.pane_rows(right);
        let line_h = self.editor_line_height_px();
        let height = minimap_height(bounds.size.height.into(), total);
        let y = y - f32::from(bounds.origin.y);
        let anchor = ed.scroll_anchor();
        let viewport = if right && self.primary_tab_idx == self.split_tab_idx { &mut self.split_viewport }
            else if let OpenDocumentKind::Code(ed) = &mut self.open_tabs[tab].kind { &mut ed.viewport }
            else { return };
        let beyond = self.settings.scroll_beyond_last_line;
        let top = minimap_scroll((viewport.scroll_offset_y / line_h).floor() as usize, 0, total, visible, beyond);
        let (thumb, size) = minimap_thumb(top, visible, total, height);
        let (origin, first) = grab.unwrap_or_else(|| {
            let row = if (thumb..thumb + size).contains(&y) { top } else { minimap_row(y, height, total) };
            (y.clamp(0., height), minimap_scroll(row, 0, total, visible, beyond))
        });
        self.minimap_drag = Some((tab, right, (origin, first)));
        let delta = ((y - origin) * total as f32 / height).round() as isize;
        let row = if y < 0. { 0 } else if y >= height { total } else { first.saturating_add_signed(delta) };
        let target = minimap_scroll(row, 0, total, visible, beyond);
        viewport.scroll_manually(target as f32 * line_h, anchor);
    }
}

fn place_context_caret(selections: &mut Vec<editor_core::Selection>, byte: usize) {
    if !selections.iter().any(|s| s.range().contains(&byte)) {
        selections.clear();
        selections.push(editor_core::Selection::caret(byte));
    }
}

#[cfg(test)]
mod editor_pointer_tests {
    use super::*;
    use editor_core::Selection;
    use editor_view::EditorViewState;

    #[test]
    fn nk18_minimap_preserves_token_colors_indent_and_empty_rows() {
        let ed = EditorViewState::from_text(1, "\tfn a()\n   \n\n\u{754c} x");
        let layout = ed.layout_for(0, 4);
        let syntax = theme_core::SyntaxTheme::default();
        let image = minimap_raster(&ed.buffer, &layout, 12, gpui::rgb(0xffffff), |text| {
            highlight_line(text, LanguageId::Rust).into_iter()
                .map(|span| (span.byte_range, span.capture.color(&syntax))).collect()
        });
        let alpha = |x, y| image.get_pixel(x, y).0[3];
        assert_eq!(alpha(3, 1), 0);
        assert_eq!(&image.get_pixel(4, 1).0[..3], &u32::from(syntax.keyword).to_be_bytes()[..3]);
        assert_eq!(alpha(6, 1), 0);
        assert!(alpha(7, 1) > 0);
        assert!((3..9).all(|y| (0..image.width()).all(|x| alpha(x, y) == 0)));
        assert!(alpha(1, 10) > 0 && alpha(2, 10) == 0 && alpha(3, 10) > 0);
    }

    #[test]
    fn nk18_minimap_samples_wrapped_rows_and_document_endpoints() {
        let ed = EditorViewState::from_text(1, "abcd efgh\n\n\n  z");
        let layout = ed.layout_for(5, 4);
        assert_eq!(layout.total, 5);
        let paint = |h| minimap_raster(&ed.buffer, &layout, h, gpui::rgb(0xffffff), |_| Vec::new());
        let image = paint(5);
        assert!(image.get_pixel(0, 1)[3] > 0);
        assert_eq!(image.get_pixel(0, 2)[3], 0);
        let compressed = paint(2);
        assert!(compressed.get_pixel(0, 0)[3] > 0);
        assert_eq!(compressed.get_pixel(0, 1)[3], 0);
        assert!(compressed.get_pixel(2, 1)[3] > 0);
        assert_eq!(minimap_height(800., 5), 15.);
        assert_eq!(minimap_height(800., 500_000), 800.);
        assert_eq!(minimap_thumb(499_999, 36, 500_000, 800.), (792., 8.));
    }

    #[test]
    fn nk08_minimap_maps_full_track_and_clamps_drag() {
        for total in [1, 3, 60, 61, 119, 2000, 500_000] {
            let last = total - 1;
            assert_eq!(minimap_row(-12., 501., total), 0);
            assert_eq!(minimap_row(500., 501., total), last);
            assert_eq!(minimap_row(550., 501., total), last);
            assert_eq!(minimap_row(250., 501., total), total / 2);
        }
        assert_eq!(minimap_row(0., 0., 0), 0);
        assert_eq!(minimap_scroll(118, 0, 119, 10, false), 109);
        assert_eq!(minimap_scroll(118, 0, 119, 10, true), 118);
        assert_eq!(minimap_scroll(60, 4, 119, 10, false), 56);
        assert_eq!(minimap_scroll(2, 4, 119, 10, false), 0);
        assert_eq!(minimap_scroll(2, 0, 3, 10, false), 0);
    }

    #[test]
    fn nk08_minimap_retains_wrapped_scroll_until_caret_moves() {
        let text = format!("title\n\n{}\nend", "\tlet x = '\u{754c}'; ".repeat(80));
        let mut ed = EditorViewState::from_text(1, &text);
        let layout = ed.layout_for(16, 4);
        let row = minimap_row(50., 101., layout.total);
        assert_eq!(layout.source_row(row), 2);
        assert!(row > layout.top(2));
        let mut split = ed.viewport.clone();
        let target = minimap_scroll(row, 0, layout.total, 8, false);
        split.scroll_manually(target as f32 * 20., ed.scroll_anchor());
        assert_eq!(split.scroll_offset_y, row as f32 * 20.);
        assert_eq!(split.manual_scroll_at, Some((ed.buffer.version, 0)));
        assert_ne!(ed.viewport.manual_scroll_at, Some(ed.scroll_anchor()));
        assert_eq!(ed.viewport.scroll_offset_y, 0.);
        ed.selections = vec![Selection::caret(1)];
        assert_ne!(split.manual_scroll_at, Some(ed.scroll_anchor()));
        ed.selections = vec![Selection::caret(0)];
        ed.buffer.version += 1;
        assert_ne!(split.manual_scroll_at, Some(ed.scroll_anchor()));
    }

    #[test]
    fn nk09_context_click_preserves_selected_bytes_and_moves_outside() {
        for text in ["abc", "\tname", "\u{754c}\u{1f642}", "first\n\nlast"] {
            let end = 1 + text.len();
            let selection = Selection { anchor: end, head: 1, goal_column: None };
            let mut selections = vec![Selection::caret(0), selection];
            place_context_caret(&mut selections, 1 + text.chars().next().unwrap().len_utf8());
            assert_eq!(selections, [Selection::caret(0), selection]);
            place_context_caret(&mut selections, end);
            assert_eq!(selections, [Selection::caret(end)]);
            place_context_caret(&mut selections, 0);
            assert_eq!(selections, [Selection::caret(0)]);
        }
    }
}

fn render_code_editor(
    ws: &NakrothRootWindow,
    ed: &editor_view::EditorViewState,
    path: &std::path::Path,
    tab_idx: usize,
    right_pane: bool,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let split_same_tab = right_pane && ws.primary_tab_idx == ws.split_tab_idx;
    let viewport = if split_same_tab { &ws.split_viewport } else { &ed.viewport };
    let t = &ws.theme;
    let palette = ws.project_palette();
    let lang = LanguageId::from_path(path);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let is_large_file = ed.buffer.len_bytes() >= crate::v112_features::LARGE_FILE_GUARD_BYTES;
    let active_pt = ed.active_point();
    let sel = ed
        .selections
        .first()
        .copied()
        .unwrap_or(editor_core::Selection::caret(0));
    let has_selection = !sel.is_empty();
    let (sel_start_pt, sel_end_pt) = if has_selection {
        let r = sel.range();
        let a = ed.buffer.byte_to_point(r.start);
        let b = ed.buffer.byte_to_point(r.end);
        if (a.row, a.column) <= (b.row, b.column) {
            (a, b)
        } else {
            (b, a)
        }
    } else {
        (
            editor_core::Point { row: usize::MAX, column: 0 },
            editor_core::Point { row: 0, column: 0 },
        )
    };
    let (sel_start_row, sel_end_row) = (sel_start_pt.row, sel_end_pt.row);
    let font_sz = ws.settings.editor_font_size;
    let line_h = ws.editor_line_height_px();
    let editor_font = crate::resolved_mono_font(&ws.settings.editor_font_family);
    let cursor_style = match ed.extension_cursor_style {
        Some(1 | 4) => "line", Some(2 | 5) => "block", Some(3 | 6) => "underline",
        _ => ws.settings.editor_cursor_style.as_str(),
    };
    let line_numbers = ed.show_line_numbers(ws.settings.line_numbers);
    let visible_rows = ws.pane_rows(right_pane);
    let (layout,editor_width) = ws.editor_layout(ed,right_pane);
    let char_w = ws.editor_cell_width();
    let projected_width = layout.projected_width;
    let wrap_enabled = layout.cols > 0;
    let scroll_x = if wrap_enabled {0.} else {viewport.scroll_offset_x};
    let total_visual_lines = layout.total;
    let (active_visual_row, active_visual_col) = layout.position(&ed.buffer,active_pt);
    let max_y = editor_view::ViewportMetrics::last_top_row(layout.total,visible_rows,ws.settings.scroll_beyond_last_line) as f32 * line_h;
    let visual_row_start = ((viewport.scroll_offset_y.min(max_y) / line_h).floor() as usize).min(layout.total.saturating_sub(1));
    let visual_end = (visual_row_start + visible_rows + 3).min(layout.total);
    let first_row = layout.source_row(visual_row_start);
    let end_row = layout.source_row(visual_end.saturating_sub(1)) + 1;
    let focused_editor = ws.input_target == InputTarget::Editor && ws.active_tab_idx == Some(tab_idx)
        && (ws.split_tab_idx.is_none() || ws.split_focused_right == right_pane);
    let bounds_slot = ws.editor_bounds[right_pane as usize].clone();
    let tab_size = layout.tab;
    let mut lines_col = v_flex()
        .relative()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .h_full()
        .bg(ws.surface_bg_for(crate::v112_features::GlassSurfaceKind::Content, t.bg_editor))
        .font_family(editor_font)
        .overflow_hidden()
        .child(gpui::canvas(|_,_,_| (), move |bounds,(),window,_| {
            if bounds_slot.replace(Some(bounds)).is_none_or(|old| old.size != bounds.size) { window.refresh(); }
        }).absolute().inset_0())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, _win, cx| {
                this.focus_editor_pane(tab_idx, right_pane);
                this.input_target = InputTarget::Editor;
                this.input_all_selected = false;
                this.active_context_menu = None;
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                cx.stop_propagation();
                this.focus_editor_pane(tab_idx, right_pane);
                this.editor_mouse_selecting = false;
                this.input_all_selected = false;
                this.input_target = InputTarget::Editor;
                let mx: f32 = ev.position.x.into();
                let my: f32 = ev.position.y.into();
                this.active_context_menu =
                    Some(crate::context_menus::ActiveContextMenu::Editor { x: mx, y: my });
                cx.notify();
            }),
        );

    // Sticky Scroll Scope Header (Fase 50 / Settings -> Editor: Sticky Scroll)
    if ws.settings.sticky_scroll_enabled && first_row > 0 {
        let mut scope_hit: Option<(usize, String)> = None;
        let scan_start = first_row.saturating_sub(120);
        for r in (scan_start..first_row).rev() {
            let l = ed.buffer.line_text(r);
            let tr = l.trim();
            if tr.starts_with("pub fn ")
                || tr.starts_with("fn ")
                || tr.starts_with("pub async fn ")
                || tr.starts_with("async fn ")
                || tr.starts_with("pub struct ")
                || tr.starts_with("struct ")
                || tr.starts_with("impl ")
                || tr.starts_with("class ")
                || tr.starts_with("def ")
                || tr.starts_with("function ")
                || tr.starts_with("export function ")
            {
                scope_hit = Some((r, tr.chars().take(90).collect()));
                break;
            }
        }
        if let Some((scope_row, scope_txt)) = scope_hit {
            lines_col = lines_col.child(
                h_flex()
                    .h(px(22.0))
                    .w_full()
                    .px(px(12.0))
                    .gap(px(8.0))
                    .items_center()
                    .bg(t.bg_panel)
                    .border_b_1()
                    .border_color(t.border_hairline)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.scroll_editor_to_row(scope_row);
                            this.move_editor_cursor_to_row(scope_row);
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(palette.primary)
                            .child(format!("L{}", scope_row + 1)),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_secondary)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(scope_txt),
                    ),
            );
        }
    }

    if is_large_file {
        let mb = ed.buffer.len_bytes() as f64 / (1024.0 * 1024.0);
        lines_col = lines_col.child(
            h_flex()
                .h(px(24.0))
                .w_full()
                .px(px(12.0))
                .gap(px(8.0))
                .items_center()
                .bg(Rgba { a: 0.14, ..palette.primary })
                .border_b_1()
                .border_color(palette.primary)
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(palette.primary)
                        .child(format!(
                            "Large File Guard ({mb:.1} MB) — Tree-sitter & Minimap paused to maintain 120 FPS"
                        )),
                ),
        );
    }

    let bp_file_str = path.to_string_lossy().to_string();
    let decorations = ws.node_ext_host.iter().flat_map(|host| {
        host.decorations.visible(&bp_file_str, first_row..end_row)
    }).collect::<Vec<_>>();
    let secondary_carets: Vec<(usize, usize)> = ed
        .selections
        .iter()
        .skip(1)
        .map(|s| {
            let p = ed.buffer.byte_to_point(s.head);
            (p.row, p.column)
        })
        .collect();

    for row in first_row..end_row {
        let is_active = row == active_pt.row;
        let is_selected_row = has_selection && row >= sel_start_row && row <= sel_end_row;
        let text = ed.buffer.line_text(row);

        // Inline 3-Way Git Merge Conflict Action Strip above `<<<<<<<` markers
        if layout.top(row) >= visual_row_start && text.trim_start().starts_with("<<<<<<<") {
            let mk_btn = |lbl: &'static str, choice: u8, col_accent: Rgba, cx: &mut Context<NakrothRootWindow>| {
                div()
                    .px(px(6.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_subtle)
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary))
                    .text_size(px(10.5))
                    .text_color(col_accent)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.resolve_merge_conflict_at_row(row, choice);
                            cx.notify();
                        }),
                    )
                    .child(lbl)
            };
            lines_col = lines_col.child(
                h_flex()
                    .h(px(22.0))
                    .w_full()
                    .pl(px(56.0))
                    .gap(px(6.0))
                    .items_center()
                    .bg(Rgba { a: 0.14, ..palette.primary })
                    .child(div().text_size(px(10.5)).text_color(palette.primary).child(i18n::tr("Merge Conflict:")))
                    .child(mk_btn("Accept Current", 0, t.accent_emerald, cx))
                    .child(mk_btn("Accept Incoming", 1, palette.primary, cx))
                    .child(mk_btn("Accept Both", 2, t.text_primary, cx)),
            );
        }

        let mut colors = if is_large_file { Vec::new() } else { ws.code_colors(&text, lang, ext) };
        let mut marks = crate::editor_decorations::line_marks(&decorations, row, &text, t);
        let projected = layout.projection(row);
        let display_byte = |byte| projected.map_or(byte, |p| p.display_byte(byte));
        let labels = projected.map(|p| crate::editor_decorations::project_marks(p, &mut marks, &mut colors)).unwrap_or_default();
        let selected = if row == sel_start_row {sel_start_pt.column} else {0}
            ..if row == sel_end_row {sel_end_pt.column} else {text.len()};
        let selected = projected.map_or(selected.clone(), |p| p.display_range(selected));
        let text = projected.map_or(text.as_str(), |p| p.text.as_str());
        let line = layout.segments(text);
        let start = layout.top(row);
        for (visual_line, range) in line.wrap_ranges().iter().enumerate()
            .take(visual_end.saturating_sub(start)).skip(visual_row_start.saturating_sub(start)) {
            let visual = start + visual_line;
            let segment = &text[range.clone()];
            let (styled, width) = styled_code_segment(text, range.clone(), &colors, tab_size, &marks, &labels);
            let mut code_row = div().relative().flex_shrink_0().h(px(line_h)).whitespace_nowrap()
                .w(px((width as f32 * char_w + 24.0).max(editor_width+scroll_x)))
                .left(px(-scroll_x)).text_size(px(font_sz)).line_height(px(line_h)).text_color(t.text_primary)
                .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, _cx| {
                    if !this.lsp_popup_completions.is_empty() || this.active_tab_idx != Some(tab_idx) { return; }
                    let byte = this.editor_hit(tab_idx,right_pane,visual,ev.position.x.into());
                    let Some(crate::OpenTab{kind:OpenDocumentKind::Code(ed),..}) = this.open_tabs.get(tab_idx) else {return};
                    let Some(source) = ed.buffer.rope.get_line(row) else { return };
                    let scalar = source.byte_to_char(byte.min(source.len_bytes()));
                    if !this.editor_hover_pending.is_some_and(|(r,c,_)| r==row && c.abs_diff(scalar)<=2) {
                        this.provider_requests.remove("hov");
                        this.editor_hover_pending = Some((row,scalar,std::time::Instant::now()));
                    }
                }));
            let x_at = |byte: usize| {
                let local = byte.clamp(range.start,range.end)-range.start;
                10. + editor_view::wrap::display_width(&segment[..editor_view::wrap::floor_char_boundary(segment,local)],tab_size) as f32 * char_w
            };
            code_row = crate::editor_decorations::paint(code_row, &marks, range, text.len(), &x_at, &ws.extension_ui.effects, &ws.vsix_runtime, line_h);
            if is_selected_row {
                let from = selected.start.max(range.start);
                let to = selected.end.min(range.end);
                let newline = row < sel_end_row && range.end==text.len();
                if from < to || newline {
                    let width = x_at(to) - x_at(from) + if newline { char_w } else { 0. };
                    code_row = code_row.child(div().absolute().left(px(x_at(from))).top_0().h_full()
                        .w(px(width.max(1.))).bg(Rgba{a:0.34,..palette.primary}));
                }
            }
            code_row = code_row.child(div().absolute().top_0().left(px(10.)).whitespace_nowrap().child(styled));

            if focused_editor {
                for &(_, byte) in secondary_carets.iter().filter(|(r,_)| *r == row)
                    .chain(std::iter::once(&(active_pt.row, active_pt.column)).filter(|(r,_)| *r==row)) {
                    let byte = display_byte(byte);
                    if line.visual_position(byte).0 != visual_line { continue; }
                    let (w,h,y) = match cursor_style {
                        "block" => (char_w,line_h-4.,2.),
                        "underline" => (char_w,2.,line_h-3.),
                        _ => (2.,line_h-4.,2.),
                    };
                    code_row = code_row.child(div().absolute().left(px(x_at(byte))).top(px(y)).w(px(w)).h(px(h))
                        .bg(Rgba{a:if cursor_style=="block" {0.55} else {1.},..palette.primary}));
                }
                if is_active && !has_selection && visual==active_visual_row && display_byte(active_pt.column)==range.end {
                    if let Some(ghost)=ws.editor_ghost_text.as_deref().filter(|s| !s.is_empty()) {
                        let count = ghost.lines().count().saturating_sub(1);
                        let hint = if count > 0 {format!("+{count}L · Tab")} else {"Tab".into()};
                        code_row = code_row.child(h_flex().absolute().left(px(x_at(display_byte(active_pt.column))+2.)).top_0()
                            .gap(px(6.)).text_color(t.text_muted).child(ghost.lines().next().unwrap_or_default().to_owned())
                            .child(div().text_size(px(10.)).bg(t.bg_elevated).child(hint)));
                    }
                }
            }
            let row_bg = if is_active {
                Rgba { a: 0.06, ..palette.primary }
            } else {
                t.bg_editor
            };

            let mut row_el = h_flex()
                .flex_shrink_0()
                .h(px(line_h))
                .w_full()
                .min_w_0()
                .bg(row_bg)
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                        this.focus_editor_pane(tab_idx, right_pane);
                        this.input_target = InputTarget::Editor;
                        this.input_all_selected = false;
                        this.active_context_menu = None;
                        let mx: f32 = ev.position.x.into();
                        let col = this.editor_hit(tab_idx, right_pane, visual, mx);
                        if ev.click_count >= 3 {
                            this.select_editor_line(row);
                        } else if ev.click_count == 2 {
                            this.select_editor_word_at(row, col);
                        } else if ev.modifiers.shift {
                            this.extend_editor_selection_to(row, col);
                        } else {
                            this.move_editor_cursor_to_point(row, col);
                            this.editor_mouse_selecting = true;
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, _cx| {
                    let column = this.editor_hit(tab_idx, right_pane, visual, ev.position.x.into());
                    if let Some(crate::OpenTab { kind: OpenDocumentKind::Code(ed), .. }) = this.open_tabs.get_mut(tab_idx) {
                        let byte = ed.buffer.point_to_byte(editor_core::Point { row, column });
                        place_context_caret(&mut ed.selections, byte);
                    }
                }))
                .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, cx| {
                    if this.editor_mouse_selecting {
                        let mx: f32 = ev.position.x.into();
                        let col = this.editor_hit(tab_idx, right_pane, visual, mx);
                        this.extend_editor_selection_to(row, col);
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .w(px(2.0))
                        .h_full()
                        .bg(if is_active {
                            palette.primary
                        } else {
                            Rgba { a: 0.0, ..t.bg_editor }
                        }),
                );
            if line_numbers && visual_line > 0 {
                row_el = row_el.child(div().w(px(54.0)).flex_shrink_0());
            } else if line_numbers {
                let line_1based = row + 1;
                let has_bp = ws
                    .debug_breakpoints
                    .iter()
                    .any(|(f, l, en)| *en && *l == line_1based && (f == &bp_file_str || bp_file_str.ends_with(f)));
                let bp_file_click = bp_file_str.clone();
                row_el = row_el.child(
                    h_flex()
                        .w(px(54.0))
                        .flex_shrink_0()
                        .pl(px(4.0))
                        .pr(px(10.0))
                        .gap(px(4.0))
                        .items_center()
                        .justify_end()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.toggle_editor_breakpoint(&bp_file_click, line_1based);
                                cx.notify();
                            }),
                        )
                        .when(!has_bp, |el|el.children(marks.iter().filter_map(|m|m.gutter.and_then(|key|ws.extension_ui.effects.image(key, &ws.vsix_runtime, 14.))).take(1)))
                        .child(
                            div()
                                .size(px(8.0))
                                .rounded(px(4.0))
                                .bg(if has_bp {
                                    palette.primary
                                } else {
                                    Rgba { a: 0.0, ..t.bg_editor }
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(if is_active { t.text_primary } else { t.text_muted })
                                .child(match ed.extension_line_numbers {
                                    Some(2) if !is_active => row.abs_diff(active_pt.row).to_string(),
                                    Some(3) if !is_active && line_1based % 10 != 0 => String::new(),
                                    _ => line_1based.to_string(),
                                }),
                        ),
                );
            }
            lines_col = lines_col.child(row_el.child(
                div().flex_1().min_w_0().overflow_hidden().child(code_row)
            ));
        }
    }

    // VS Code-style Floating Caret-Anchored IntelliSense, SVG Icon Preview, Hover, Signature Help & Quick Fix
    if let Some(ruler) = ws.node_ext_host.as_ref().and_then(|host|
        crate::editor_decorations::overview_ruler(&host.decorations, &bp_file_str, t, ed.buffer.len_lines())) {
        lines_col = lines_col.child(ruler);
    }
    let has_editor_overlay = !ws.lsp_popup_completions.is_empty()
        || ws.lsp_hover_tooltip.is_some()
        || ws.editor_signature_help.is_some()
        || !ws.editor_code_actions.is_empty();
    if has_editor_overlay {
        let caret_y = (active_visual_row.saturating_sub(visual_row_start) + 1) as f32 * line_h + 4.0;
        let caret_x = ((if line_numbers {66.0} else {12.0}) + active_visual_col as f32 * char_w - scroll_x)
            .clamp(0., (editor_width-160.).max(0.));
        let flip_up = active_visual_row.saturating_sub(visual_row_start) + 10 > visible_rows && caret_y > 240.0;

        let mut lsp_overlay = v_flex()
            .absolute()
            .left(px(caret_x))
            .gap(px(6.0))
            .max_w(px(720.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev, _win, cx| {
                    cx.stop_propagation();
                }),
            );
        if flip_up {
            lsp_overlay = lsp_overlay.bottom(px(14.0));
        } else {
            lsp_overlay = lsp_overlay.top(px(caret_y));
        }

        // 1. Signature Help Bar (Parameter Hints on `(` / `,`)
        if let Some((sig_label, sig_doc, _active_param)) = &ws.editor_signature_help {
            lsp_overlay = lsp_overlay.child(
                v_flex()
                    .w(px(420.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .gap(px(3.0))
                    .rounded(px(6.0))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(t.border_subtle)
                    .shadow_lg()
                    .child(
                        div()
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(11.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child(sig_label.clone()),
                    )
                    .when(!sig_doc.trim().is_empty(), |col| {
                        col.child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_secondary)
                                .child(sig_doc.chars().take(200).collect::<String>()),
                        )
                    }),
            );
        }

        // 2. Quick Fix / Code Actions Menu (`Ctrl+.`)
        if !ws.editor_code_actions.is_empty() {
            let mut qa_box = v_flex()
                .w(px(340.0))
                .rounded(px(6.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .shadow_lg()
                .overflow_hidden()
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(4.0))
                        .bg(t.bg_elevated)
                        .border_b_1()
                        .border_color(t.border_hairline)
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .child("Quick Fix / Code Actions (Ctrl+.)"),
                );
            for act in ws.editor_code_actions.iter().take(8) {
                let act_clone = act.clone();
                qa_box = qa_box.child(
                    h_flex()
                        .w_full()
                        .h(px(26.0))
                        .px(px(8.0))
                        .gap(px(6.0))
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_popover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.apply_editor_code_action(&act_clone);
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.accent_secondary)
                                .child("💡"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .truncate()
                                .child(act.title.clone()),
                        ),
                );
            }
            lsp_overlay = lsp_overlay.child(qa_box);
        }

        // 3. Hover Tooltip Card (with Real SVG Icon Preview for Font Awesome & Extensions)
        if let Some(hover) = &ws.lsp_hover_tooltip {
            let hover_svg_path = ws
                .lsp_hover_icon_svg
                .as_deref()
                .map(std::path::PathBuf::from)
                .filter(|p| p.is_file() && std::fs::metadata(p).map(|m| m.len() >= 20).unwrap_or(false));
            lsp_overlay = lsp_overlay.child(
                h_flex()
                    .w(px(420.0))
                    .justify_between()
                    .items_start()
                    .gap(px(10.0))
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(t.border_subtle)
                    .shadow_lg()
                    .when_some(hover_svg_path, |row, svg_p| {
                        row.child(
                            div()
                                .size(px(56.0))
                                .p(px(6.0))
                                .rounded(px(6.0))
                                .bg(gpui::rgba(0xffffffff))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    img(svg_p)
                                        .size(px(44.0))
                                        .object_fit(gpui::ObjectFit::Contain),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .child(hover.chars().take(320).collect::<String>()),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.lsp_hover_tooltip = None;
                                    this.lsp_hover_icon_svg = None;
                                    cx.notify();
                                }),
                            )
                            .child("✕"),
                    ),
            );
        }

        // 4. VS Code-style Vertical IntelliSense Popup + Side Documentation & Real SVG Icon Preview
        if !ws.lsp_popup_completions.is_empty() {
            let total = ws.lsp_popup_completions.len().min(12);
            let sel_idx = ws.lsp_popup_selected.min(total.saturating_sub(1));
            let window_size = 7usize;
            let start_idx = if sel_idx >= window_size {
                sel_idx + 1 - window_size
            } else {
                0
            };
            let end_idx = (start_idx + window_size).min(total);
            let selected_item = ws.lsp_popup_completions.get(sel_idx);

            let mut list_col = v_flex()
                .w(px(340.0))
                .rounded(px(6.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .shadow_lg()
                .overflow_hidden();

            for (ci, item) in ws
                .lsp_popup_completions
                .iter()
                .enumerate()
                .skip(start_idx)
                .take(end_idx.saturating_sub(start_idx))
            {
                let is_sel = ci == sel_idx;
                let ins = item.clone();
                let kind_color = match item.kind.as_str() {
                    "Icon" | "Ext" => t.accent_emerald,
                    "Fn" | "Method" | "Ctor" => palette.primary,
                    "Snip" => t.accent_secondary,
                    "Kw" | "Type" | "Struct" | "Class" | "Enum" | "Iface" => t.syntax.keyword,
                    _ => t.text_muted,
                };
                let badge_label = if item.source == "ext" && item.kind == "Text" {
                    "Ext"
                } else {
                    item.kind.as_str()
                };
                list_col = list_col.child(
                    h_flex()
                        .w_full()
                        .h(px(24.0))
                        .px(px(8.0))
                        .gap(px(8.0))
                        .items_center()
                        .justify_between()
                        .bg(if is_sel {
                            palette.subtle_bg
                        } else {
                            Rgba { a: 0.0, ..t.bg_elevated }
                        })
                        .border_l_2()
                        .border_color(if is_sel {
                            t.accent_emerald
                        } else {
                            Rgba { a: 0.0, ..t.bg_elevated }
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_popover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.insert_lsp_completion(&ins);
                                cx.notify();
                            }),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .px(px(4.0))
                                        .py(px(1.0))
                                        .rounded(px(3.0))
                                        .bg(Rgba { a: 0.16, ..kind_color })
                                        .text_size(px(9.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(kind_color)
                                        .child(badge_label.to_string()),
                                )
                                .child(
                                    div()
                                        .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                        .text_size(px(11.5))
                                        .font_weight(if is_sel {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::NORMAL
                                        })
                                        .text_color(t.text_primary)
                                        .truncate()
                                        .child(item.label.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .truncate()
                                .child(if item.detail.is_empty() {
                                    if item.source == "ext" {
                                        "Extension".to_string()
                                    } else {
                                        String::new()
                                    }
                                } else {
                                    item.detail.clone()
                                }),
                        ),
                );
            }

            let source_hint = selected_item
                .map(|s| match s.source.as_str() {
                    "ext" => "VS Code Extension",
                    "lsp" => "LSP",
                    "vsix" => "VSIX Snippet",
                    "lang" => "Language",
                    _ => "Buffer",
                })
                .unwrap_or("IntelliSense");
            list_col = list_col.child(
                h_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(3.0))
                    .justify_between()
                    .items_center()
                    .bg(t.bg_panel)
                    .border_t_1()
                    .border_color(t.border_hairline)
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(t.text_muted)
                            .child("Tab/Enter · ↑↓ · Esc"),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(t.text_secondary)
                            .child(format!("{source_hint} ({}/{})", sel_idx + 1, ws.lsp_popup_completions.len())),
                    ),
            );

            let mut popup_row = h_flex().items_start().gap(px(8.0)).child(list_col);

            // Side documentation + REAL 64x64 Font Awesome SVG icon preview!
            if let Some(sel) = selected_item {
                let doc_svg = sel
                    .icon_svg_path
                    .as_deref()
                    .map(std::path::PathBuf::from)
                    .filter(|p| p.is_file() && std::fs::metadata(p).map(|m| m.len() >= 20).unwrap_or(false));
                if !sel.documentation.trim().is_empty() || doc_svg.is_some() {
                    popup_row = popup_row.child(
                        v_flex()
                            .w(px(300.0))
                            .p(px(10.0))
                            .gap(px(8.0))
                            .rounded(px(6.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .shadow_lg()
                            .when_some(doc_svg, |col, svg_p| {
                                col.child(
                                    h_flex()
                                        .gap(px(10.0))
                                        .items_center()
                                        .child(
                                            div()
                                                .size(px(64.0))
                                                .p(px(6.0))
                                                .rounded(px(6.0))
                                                .bg(gpui::rgba(0xffffffff))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    img(svg_p)
                                                        .size(px(52.0))
                                                        .object_fit(gpui::ObjectFit::Contain),
                                                ),
                                        )
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .gap(px(2.0))
                                                .child(
                                                    div()
                                                        .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                                        .text_size(px(12.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(t.text_primary)
                                                        .child(sel.label.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(10.0))
                                                        .text_color(t.accent_emerald)
                                                        .child("Live Icon Preview"),
                                                ),
                                        ),
                                )
                            })
                            .when(sel.icon_svg_path.is_none(), |col| {
                                col.child(
                                    div()
                                        .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                        .text_size(px(11.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(sel.label.clone()),
                                )
                            })
                            .when(!sel.documentation.trim().is_empty(), |col| {
                                col.child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_secondary)
                                        .child(sel.documentation.chars().take(280).collect::<String>()),
                                )
                            }),
                    );
                }
            }

            lsp_overlay = lsp_overlay.child(popup_row);
        }
        lines_col = lines_col.child(lsp_overlay);
    }

    let mut body = div()
        .flex()
        .flex_row()
        .flex_1()
        .w_full()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .on_scroll_wheel(cx.listener(move |this, ev: &gpui::ScrollWheelEvent, _win, cx| {
            let line_h = this.editor_line_height_px();
            let dy = ev.delta.pixel_delta(px(line_h)).y;
            let delta_f: f32 = dy.into();
            let dx: f32 = ev.delta.pixel_delta(px(line_h)).x.into();
            let horizontal = if ev.modifiers.shift && dx.abs() < 0.5 { delta_f } else { dx };
            if let Some(crate::OpenTab {
                kind: crate::OpenDocumentKind::Code(ed_mut),
                ..
            }) = this.open_tabs.get_mut(tab_idx)
            {
                let total = if wrap_enabled { total_visual_lines } else { ed_mut.buffer.len_lines() };
                let longest = if !wrap_enabled { ed_mut.longest_with_tabs(tab_size).max(projected_width) } else { 0 };
                let anchor = ed_mut.scroll_anchor();
                let viewport = if split_same_tab { &mut this.split_viewport }
                    else { &mut ed_mut.viewport };
                viewport.line_height_px = line_h;
                viewport.viewport_height_px = visible_rows as f32 * line_h;
                let max_y = viewport.max_vertical_scroll_with_beyond(total, this.settings.scroll_beyond_last_line);
                if delta_f != 0.0 && (!ev.modifiers.shift || dx.abs() >= 0.5) {
                    viewport.scroll_manually((viewport.scroll_offset_y - delta_f).clamp(0.0, max_y), anchor);
                }
                if !this.settings.word_wrap && horizontal.abs() >= 0.5 {
                    let max_x = editor_view::ViewportMetrics::max_horizontal_scroll(
                        longest, char_w, editor_width,
                    );
                    viewport.scroll_offset_x =
                        (viewport.scroll_offset_x - horizontal).clamp(0.0, max_x);
                }
                cx.notify();
            }
        }))
        .child(lines_col);

    if ws.settings.minimap_enabled && !is_large_file {
        let pane = right_pane as usize;
        let height = ws.editor_bounds[pane].get().map_or(visible_rows as f32 * line_h, |b| b.size.height.into());
        let height = (minimap_height(height, layout.total).ceil() as usize).min(MINIMAP_MAX_HEIGHT);
        let s = &t.syntax;
        let key = MinimapKey {
            decoration_generation: if projected_width > 0 { ws.extension_ui.effects.generation } else { 0 },
            buffer: ed.buffer.id, version: ed.buffer.version, cols: layout.cols, tab: layout.tab,
            height, language: lang, ext: ext.to_owned(),
            palette: [t.text_primary, s.keyword, s.function, s.type_name, s.string, s.number, s.variable,
                s.property, s.operator, s.macro_name, s.comment, s.punctuation, s.tag, s.attribute, s.lifetime],
        };
        let mut cache = ws.minimap_cache[pane].borrow_mut();
        let mut retired = None;
        if cache.as_ref().is_none_or(|cached| cached.key != key) {
            let pixels = minimap_raster(&ed.buffer, &layout, height, t.text_primary, |text| ws.code_colors(text, lang, ext));
            let image = agent_panel::rgba_to_render_image(pixels);
            retired = cache.replace(MinimapCache { key, image }).map(|old| old.image);
        }
        let image = cache.as_ref().unwrap().image.clone();
        let tint = palette.primary;
        let mm = div()
            .w(px(84.0)).flex_shrink_0().h_full().overflow_hidden()
            .bg(t.bg_editor).border_l_1().border_color(t.border_hairline)
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                cx.stop_propagation();
                this.focus_editor_pane(tab_idx, right_pane);
                this.input_target = InputTarget::Editor;
                this.editor_mouse_selecting = false;
                this.active_context_menu = None;
                this.scroll_minimap(tab_idx, right_pane, ev.position.y.into(), None);
                cx.notify();
            }))
            .child(gpui::canvas(|_, _, _| (), move |bounds, (), window, _| {
                if let Some(old) = retired { let _ = window.drop_image(old); }
                let height = minimap_height(bounds.size.height.into(), total_visual_lines);
                let content = gpui::Bounds::new(bounds.origin + gpui::point(px(3.), px(0.)),
                    gpui::size(px(MINIMAP_COLS as f32), px(height)));
                let _ = window.paint_image(content, Default::default(), image, 0, false);
                let (top, h) = minimap_thumb(visual_row_start, visible_rows, total_visual_lines, height);
                let origin = bounds.origin + gpui::point(px(0.), px(top));
                let overlay = gpui::Bounds::new(origin, gpui::size(bounds.size.width, px(h)));
                window.paint_quad(gpui::fill(overlay, Rgba { a: 0.17, ..tint }));
                let edge = gpui::Bounds::new(origin, gpui::size(px(2.), px(h)));
                window.paint_quad(gpui::fill(edge, Rgba { a: 0.80, ..tint }));
            }).size_full());
        body = body.child(mm);
    }

    if ws.settings.word_wrap {
        return body;
    }
    let mut scrollbar = h_flex()
        .h(px(14.0)).w_full().flex_shrink_0()
        .bg(t.bg_panel).border_t_1().border_color(t.border_hairline);
    let max_x = editor_view::ViewportMetrics::max_horizontal_scroll(
        ed.longest_with_tabs(tab_size).max(projected_width), char_w, editor_width);
    let thumb_position = if max_x > 0.0 {
        (viewport.scroll_offset_x / max_x * 19.0).round() as usize
    } else { 0 };
    for segment in 0..20 {
        let selected = segment >= thumb_position && segment < thumb_position + 3;
        scrollbar = scrollbar.child(div().flex_1().h_full().cursor_pointer()
            .bg(if selected { t.border_subtle } else { t.bg_panel })
            .hover(|s| s.bg(t.bg_elevated))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                let current = if split_same_tab { this.split_viewport.scroll_offset_x }
                    else { this.open_tabs.get(tab_idx).and_then(|tab| match &tab.kind {
                        OpenDocumentKind::Code(editor) => Some(editor.viewport.scroll_offset_x),
                        _ => None,
                    }).unwrap_or(0.0) };
                if split_same_tab {
                    this.split_viewport.scroll_offset_x = max_x * segment as f32 / 19.0;
                } else {
                    this.scroll_editor_horizontal(tab_idx, max_x * segment as f32 / 19.0 - current, editor_width);
                }
                cx.notify();
            })));
    }
    v_flex().flex_1().size_full().min_h_0().min_w_0()
        .child(body).child(scrollbar)
}

fn render_sqlite_viewer(
    ws: &NakrothRootWindow,
    tables: &[flux_viewers::sqlite_viewer::SqliteSchemaEntry],
    selected_table: &str,
    headers: &[String],
    rows: &[Vec<String>],
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let mut left = v_flex()
        .w(px(200.0))
        .h_full()
        .bg(t.bg_panel)
        .border_r_1()
        .border_color(t.border_hairline)
        .p(px(8.0))
        .gap(px(4.0))
        .child(div().text_size(px(12.0)).text_color(t.accent_primary).child(i18n::tr("SQLite Tables")));

    for tbl in tables.iter().take(25) {
        let tname = tbl.name.clone();
        let active = tname == selected_table;
        left = left.child(
            h_flex()
                .h(px(26.0))
                .px(px(8.0))
                .justify_between()
                .rounded(px(4.0))
                .bg(if active { t.bg_elevated } else { t.bg_panel })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.select_sqlite_table(&tname);
                        cx.notify();
                    }),
                )
                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(tbl.name.clone()))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(tbl.row_count.map(|n| n.to_string()).unwrap_or_default()),
                ),
        );
    }

    let palette = ws.project_palette();
    let sql_focused = ws.input_target == InputTarget::SqliteQuery;
    let query_bar = h_flex()
        .w_full()
        .h(px(36.0))
        .px(px(10.0))
        .gap(px(8.0))
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            div()
                .flex_1()
                .h(px(26.0))
                .px(px(8.0))
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(if sql_focused { palette.primary } else { t.border_subtle })
                .flex()
                .items_center()
                .cursor_text()
                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                .text_size(px(11.5))
                .text_color(if ws.sqlite_query_draft.is_empty() {
                    t.text_muted
                } else {
                    t.text_primary
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::SqliteQuery;
                        cx.notify();
                    }),
                )
                .child(if sql_focused {
                    format!("{}│", ws.sqlite_query_draft)
                } else if ws.sqlite_query_draft.is_empty() {
                    "SELECT * FROM ... or UPDATE ... (Enter to run)".to_string()
                } else {
                    ws.sqlite_query_draft.clone()
                }),
        )
        .child(
            div()
                .h(px(26.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(palette.primary)
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(t.text_on_accent)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.execute_sqlite_query_draft();
                        cx.notify();
                    }),
                )
                .child(i18n::tr("▶ Run SQL")),
        )
        .when(!ws.sqlite_status_msg.is_empty(), |el| {
            el.child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.accent_emerald)
                    .child(ws.sqlite_status_msg.clone()),
            )
        });

    div()
        .flex()
        .flex_row()
        .flex_1()
        .size_full()
        .child(left)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(query_bar)
                .child(render_table_grid(ws, headers, rows)),
        )
}

fn render_table_grid(ws: &NakrothRootWindow, headers: &[String], rows: &[Vec<String>]) -> Div {
    let t = &ws.theme;
    let mut grid = v_flex()
        .id("sqlite-table-grid-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .p(px(10.0))
        .gap(px(2.0))
        .overflow_scroll();

    let mut hdr_row = h_flex()
        .h(px(28.0))
        .flex_shrink_0()
        .bg(t.bg_elevated)
        .border_b_1()
        .border_color(t.accent_primary);
    for h in headers.iter().take(24) {
        hdr_row = hdr_row.child(
            div()
                .w(px(140.0))
                .flex_shrink_0()
                .px(px(8.0))
                .text_size(px(12.0))
                .text_color(t.text_primary)
                .child(h.clone()),
        );
    }
    grid = grid.child(hdr_row);

    for r in rows.iter().take(200) {
        let mut row_el = h_flex()
            .h(px(24.0))
            .flex_shrink_0()
            .border_b_1()
            .border_color(t.border_hairline);
        for cell in r.iter().take(24) {
            row_el = row_el.child(
                div()
                    .w(px(140.0))
                    .flex_shrink_0()
                    .px(px(8.0))
                    .overflow_hidden()
                    .text_size(px(11.5))
                    .text_color(t.text_secondary)
                    .child(cell.chars().take(28).collect::<String>()),
            );
        }
        grid = grid.child(row_el);
    }
    v_flex().flex_1().h_full().min_h_0().overflow_hidden().child(grid)
}

fn render_hex_viewer(
    ws: &NakrothRootWindow,
    format_label: &str,
    rows: &[flux_viewers::hex_viewer::HexRow],
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let hex_focused = ws.input_target == InputTarget::HexSearch;
    let mut col = v_flex().flex_1().h_full().p(px(12.0)).gap(px(6.0)).overflow_hidden();
    col = col.child(
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(t.accent_primary)
                    .child(format!("Binary Hex Inspector · Format: {format_label}")),
            )
            .child(
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        div()
                            .w(px(220.0))
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(px(4.0))
                            .bg(t.bg_panel)
                            .border_1()
                            .border_color(if hex_focused { palette.primary } else { t.border_subtle })
                            .flex()
                            .items_center()
                            .cursor_text()
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(11.0))
                            .text_color(if ws.hex_search_draft.is_empty() {
                                t.text_muted
                            } else {
                                t.text_primary
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.input_target = InputTarget::HexSearch;
                                    cx.notify();
                                }),
                            )
                            .child(if hex_focused {
                                format!("{}│", ws.hex_search_draft)
                            } else if ws.hex_search_draft.is_empty() {
                                "Hex (4D 5A) or ASCII...".to_string()
                            } else {
                                ws.hex_search_draft.clone()
                            }),
                    )
                    .child(
                        div()
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(px(4.0))
                            .bg(palette.primary)
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .text_size(px(10.5))
                            .text_color(t.text_on_accent)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.run_hex_search();
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Find")),
                    ),
            ),
    );
    if !ws.hex_search_hits.is_empty() {
        let mut hits_row = h_flex().gap(px(4.0)).flex_wrap().items_center().child(
            div()
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(format!("{} hit(s):", ws.hex_search_hits.len())),
        );
        for &off in ws.hex_search_hits.iter().take(12) {
            hits_row = hits_row.child(
                div()
                    .px(px(6.0))
                    .py(px(1.5))
                    .rounded(px(4.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_subtle)
                    .cursor_pointer()
                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                    .text_size(px(10.5))
                    .text_color(palette.primary)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.jump_hex_viewer_to_offset(off);
                            cx.notify();
                        }),
                    )
                    .child(format!("0x{off:06X}")),
            );
        }
        col = col.child(hits_row);
    }
    let mut hex_rows_el = v_flex()
        .id("hex-viewer-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .gap(px(2.0))
        .overflow_y_scroll();
    for r in rows.iter().take(256) {
        let hex_str: String = r.bytes.iter().map(|b| format!("{b:02X} ")).collect();
        hex_rows_el = hex_rows_el.child(
            h_flex()
                .gap(px(16.0))
                .flex_shrink_0()
                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                .child(div().text_size(px(12.0)).text_color(t.text_muted).child(format!("{:08X}", r.offset)))
                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(hex_str))
                .child(div().text_size(px(12.0)).text_color(t.accent_emerald).child(r.ascii.clone())),
        );
    }
    col.child(v_flex().flex_1().min_h_0().w_full().overflow_hidden().child(hex_rows_el))
}

fn render_zip_viewer(
    ws: &NakrothRootWindow,
    entries: &[flux_viewers::archive_and_media::ArchiveEntryInfo],
) -> Div {
    let t = &ws.theme;
    let mut list = v_flex()
        .id("zip-viewer-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .p(px(12.0))
        .gap(px(4.0))
        .overflow_y_scroll();
    list = list.child(
        div()
            .pb(px(6.0))
            .text_size(px(12.5))
            .text_color(t.accent_primary)
            .child(format!("Archive Explorer ({} entries)", entries.len())),
    );
    for e in entries.iter().take(250) {
        list = list.child(
            h_flex()
                .h(px(24.0))
                .flex_shrink_0()
                .justify_between()
                .border_b_1()
                .border_color(t.border_hairline)
                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(e.name.clone()))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child(format!("{} B ({:.0}% saved)", e.uncompressed_size, e.compression_ratio_pct)),
                ),
        );
    }
    v_flex().flex_1().h_full().min_h_0().overflow_hidden().child(list)
}

pub fn render_extension_detail_viewer(
    ws: &NakrothRootWindow,
    item: &vsix_ext::market::MarketplaceExtensionItem,
    readme: &vsix_ext::market::ExtensionReadmeContent,
    animated_frames: &[(std::path::PathBuf, Vec<std::sync::Arc<gpui::RenderImage>>)],
    anim_tick: usize,
    loading: bool,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let is_installed = ws
        .installed_ext_infos
        .iter()
        .any(|ins| ins.id.eq_ignore_ascii_case(&item.id));
    let bundled=ws.installed_ext_infos.iter().any(|e|e.id.eq_ignore_ascii_case(&item.id) && vsix_ext::is_builtin(&e.install_dir));
    let is_busy = ws.ext_installing_id.as_deref() == Some(item.id.as_str());
    let offline_unavailable = item.version == "latest" && item.vsix_url.is_none();
    let item_install = item.clone();
    let id_uninst = item.id.clone();
    let market_url = item.marketplace_url.clone();

    let hero_icon = if let Some(icon_p) = &item.local_icon_path {
        img(icon_p.clone())
            .w(px(64.0))
            .h(px(64.0))
            .rounded(px(10.0))
            .object_fit(gpui::ObjectFit::Contain)
            .into_any_element()
    } else {
        h_flex()
            .size(px(64.0))
            .rounded(px(10.0))
            .bg(t.bg_elevated)
            .border_1()
            .border_color(t.border_subtle)
            .justify_center()
            .items_center()
            .child(
                svg()
                    .path("fluxicon/tool-config.svg")
                    .size(px(28.0))
                    .text_color(palette.primary),
            )
            .into_any_element()
    };

    let installs_s = vsix_ext::market::format_install_count(item.installs);

    let mut meta_pills = h_flex().w_full().flex_wrap().gap(px(6.0));
    let pill = |txt: String| {
        div()
            .px(px(8.0))
            .py(px(3.0))
            .rounded(px(5.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_hairline)
            .text_size(px(11.0))
            .text_color(t.text_secondary)
            .child(txt)
    };
    if item.installs > 0 {
        meta_pills = meta_pills.child(pill(format!("↓ {installs_s}")));
    }
    if let Some(rating) = item.rating {
        meta_pills = meta_pills.child(pill(format!(
            "★ {rating:.1} ({} ratings)",
            vsix_ext::market::format_install_count(item.rating_count)
        )));
    }
    meta_pills = meta_pills.child(pill(format!("v{}", item.version)));
    if !item.last_updated.is_empty() {
        meta_pills = meta_pills.child(pill(format!("Updated {}", item.last_updated)));
    }
    for cat in item.categories.iter().take(6) {
        meta_pills = meta_pills.child(pill(cat.clone()));
    }
    meta_pills = meta_pills.child(pill(item.id.clone()));

    let mut content = v_flex()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .px(px(28.0))
        .py(px(22.0))
        .pb(px(64.0))
        .gap(px(14.0))
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap(px(16.0))
                .items_start()
                .child(hero_icon)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .gap(px(5.0))
                        .child(
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .justify_between()
                                .items_start()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(20.0))
                                        .text_color(t.text_primary)
                                        .child(item.display_name.clone()),
                                )
                                .child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .gap(px(8.0))
                                        .items_center()
                                        .child(
                                            div()
                                                .h(px(30.0))
                                                .px(px(14.0))
                                                .rounded(px(6.0))
                                                .bg(if is_installed {
                                                    t.bg_elevated
                                                } else {
                                                    t.accent_secondary
                                                })
                                                .border_1()
                                                .border_color(if is_installed {
                                                    t.border_subtle
                                                } else {
                                                    t.accent_secondary
                                                })
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.9))
                                                .flex()
                                                .items_center()
                                                .text_size(px(12.0))
                                                .text_color(if is_installed {
                                                    t.text_primary
                                                } else {
                                                    t.bg_void
                                                })
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _ev, _win, cx| {
                                                        if bundled {return;}
                                                        if is_installed {
                                                            this.uninstall_extension_id(&id_uninst);
                                                        } else if offline_unavailable {
                                                            this.fetch_marketplace_async(cx);
                                                        } else if !is_busy {
                                                            this.install_marketplace_item_async(
                                                                item_install.clone(),
                                                                cx,
                                                            );
                                                        }
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(i18n::tr(if bundled {
                                                    "Built-in"
                                                } else if is_busy {
                                                    "Installing…"
                                                } else if is_installed {
                                                    "Uninstall"
                                                } else if offline_unavailable {
                                                    "Retry online"
                                                } else {
                                                    "Install"
                                                })),
                                        )
                                        .child(
                                            div()
                                                .h(px(30.0))
                                                .px(px(9.0))
                                                .rounded(px(6.0))
                                                .bg(t.bg_elevated)
                                                .border_1()
                                                .border_color(t.border_subtle)
                                                .cursor_pointer()
                                                .hover(|s| s.border_color(palette.primary))
                                                .flex()
                                                .items_center()
                                                .text_size(px(12.0))
                                                .text_color(t.text_secondary)
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _ev, _win, _cx| {
                                                        this.open_external_url(&market_url);
                                                    }),
                                                )
                                                .child("↗"),
                                        )
                                        .child(
                                            div()
                                                .size(px(30.0))
                                                .rounded(px(6.0))
                                                .cursor_pointer()
                                                .hover(|s| s.bg(t.bg_elevated))
                                                .flex()
                                                .justify_center()
                                                .items_center()
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _ev, _win, cx| {
                                                        if let Some(i) = this.active_tab_idx {
                                                            this.close_tab_at(i);
                                                            cx.notify();
                                                        }
                                                    }),
                                                )
                                                .child(
                                                    svg()
                                                        .path("fluxicon/x.svg")
                                                        .size(px(13.0))
                                                        .text_color(t.text_muted),
                                                ),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(12.0))
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(t.text_secondary)
                                        .child(if item.verified {
                                            format!("✓ {}", item.publisher_display)
                                        } else {
                                            item.publisher_display.clone()
                                        }),
                                )
                                .child(if item.installs > 0 {
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(t.text_muted)
                                        .child(format!("↓ {installs_s}"))
                                } else {
                                    div()
                                }),
                        )
                        .child(
                            div()
                                .pt(px(4.0))
                                .text_size(px(13.0))
                                .text_color(t.text_secondary)
                                .child(item.description.clone()),
                        ),
                ),
        )
        .child(meta_pills);

    // VS Code-style Details card: Installation, Marketplace and Resources.
    if is_installed {
        let source = if bundled { "Bundled" } else { "Open VSX" };
        let row = |label: &str, value: String| {
            h_flex()
                .w_full()
                .gap(px(10.0))
                .child(
                    div()
                        .w(px(110.0))
                        .flex_shrink_0()
                        .text_size(px(11.5))
                        .text_color(t.text_secondary)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(11.5))
                        .text_color(t.text_primary)
                        .child(value),
                )
        };
        let mut details_card = v_flex()
            .w_full()
            .min_w_0()
            .p(px(14.0))
            .gap(px(7.0))
            .rounded(px(8.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_hairline)
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_secondary)
                    .child("Installation"),
            )
            .child(row("Identifier", item.id.clone()))
            .child(row("Version", item.version.clone()))
            .child(row("Source", source.to_string()));
        if !item.last_updated.is_empty() {
            details_card = details_card
                .child(
                    div()
                        .pt(px(4.0))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child("Marketplace"),
                )
                .child(row("Last Released", item.last_updated.clone()));
        }
        if !item.marketplace_url.is_empty() {
            let url = item.marketplace_url.clone();
            details_card = details_card
                .child(
                    div()
                        .pt(px(4.0))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child("Resources"),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(palette.primary)
                        .cursor_pointer()
                        .hover(|style| style.opacity(0.85))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, _cx| {
                            this.open_external_url(&url);
                        }))
                        .child("Marketplace"),
                );
        }
        content = content.child(details_card);
    }

    // FluxCode-style Live Contributions Card (clickable Color Themes, clickable Icon Themes, Languages/Grammars/Snippets!)
    let installed_info = ws
        .installed_ext_infos
        .iter()
        .find(|ins| ins.id.eq_ignore_ascii_case(&item.id))
        .cloned();
    if let Some(ext_ins) = installed_info {
        let mut contrib_card = v_flex()
            .w_full()
            .min_w_0()
            .p(px(14.0))
            .gap(px(10.0))
            .rounded(px(8.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_hairline);

        if !ext_ins.contributed_themes.is_empty() {
            let mut th_chips = h_flex().w_full().flex_wrap().gap(px(6.0));
            for (lbl, th_path) in &ext_ins.contributed_themes {
                let lbl_c = lbl.clone();
                let path_c = th_path.clone();
                let is_cur = ws.theme.name.eq_ignore_ascii_case(lbl);
                th_chips = th_chips.child(
                    div()
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(px(5.0))
                        .bg(if is_cur { palette.subtle_bg } else { t.bg_elevated })
                        .border_1()
                        .border_color(if is_cur { palette.primary } else { t.border_subtle })
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .text_size(px(11.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                if let Ok(raw) = crate::extension_ui::read_extension_theme(&path_c) {
                                    if let Ok(mut parsed) = theme_core::parse_external_theme_jsonc(&raw) {
                                        if parsed.name.trim().is_empty() {
                                            parsed.name = lbl_c.clone();
                                        }
                                        let tid = parsed.id.clone();
                                        this.themes.register(parsed);
                                        this.switch_theme(&tid);
                                    }
                                }
                                cx.notify();
                            }),
                        )
                        .child(if is_cur {
                            format!("✓ {lbl}")
                        } else {
                            lbl.clone()
                        }),
                );
            }
            contrib_card = contrib_card
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "Color Themes ({}) — click to apply:",
                            ext_ins.contributed_themes.len()
                        )),
                )
                .child(
                    div()
                        .id("ext-detail-themes-scroll")
                        .w_full()
                        .max_h(px(136.0))
                        .overflow_y_scroll()
                        .child(th_chips),
                );
        }

        // Smart notice for VS Code Electron DOM/CSS patcher extensions (e.g. MoonLight custom-bg / Custom CSS)
        let desc_low = format!("{} {}", item.display_name, item.description).to_ascii_lowercase();
        let is_electron_css_patcher = desc_low.contains("custom-bg")
            || desc_low.contains("custom css")
            || desc_low.contains("moon core")
            || desc_low.contains("workbench.html")
            || desc_low.contains("custom ui style");
        if is_electron_css_patcher {
            contrib_card = contrib_card.child(
                h_flex()
                    .w_full()
                    .p(px(9.0))
                    .gap(px(10.0))
                    .rounded(px(6.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.border_subtle)
                    .justify_between()
                    .items_center()
                    .flex_wrap()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(220.0))
                            .gap(px(2.0))
                            .child(div().text_size(px(11.0)).text_color(t.accent_secondary).child(i18n::tr("Electron DOM Patcher Extension Detected")))
                            .child(div().text_size(px(10.0)).text_color(t.text_muted).child("Color themes above work natively! Live CSS/workbench.html patching only works inside Electron VS Code — use Nakroth's native GPU Custom Background & Blur instead.")),
                    )
                    .child(
                        div()
                            .h(px(26.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(palette.primary)
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .text_size(px(10.5))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.standalone_page = crate::StandalonePage::None;
                                    this.open_settings_tab(crate::crash::SettingsTab::AppearanceAndTheme);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Use Native Custom BG & Glass →")),
                    ),
            );
        }

        if !ext_ins.contributed_icon_themes.is_empty() {
            let mut ith_chips = h_flex().w_full().flex_wrap().gap(px(6.0));
            for (ith_id, ith_lbl, _) in &ext_ins.contributed_icon_themes {
                let id_c = ith_id.clone();
                let is_cur = ws.settings.icon_pack == *ith_id;
                ith_chips = ith_chips.child(
                    div()
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(px(5.0))
                        .bg(if is_cur {
                            gpui::rgba(0x10b98124)
                        } else {
                            t.bg_elevated
                        })
                        .border_1()
                        .border_color(if is_cur {
                            t.accent_emerald
                        } else {
                            t.border_subtle
                        })
                        .cursor_pointer()
                        .hover(|s| s.border_color(t.accent_emerald))
                        .text_size(px(11.5))
                        .text_color(if is_cur { t.accent_emerald } else { t.text_primary })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.activate_icon_pack(&id_c);
                                cx.notify();
                            }),
                        )
                        .child(if is_cur {
                            format!("✓ {ith_lbl} (Active)")
                        } else {
                            format!("Use Icon Theme: {ith_lbl}")
                        }),
                );
            }
            contrib_card = contrib_card
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "Icon Themes ({}) — synced with Settings › Icons & Explorer:",
                            ext_ins.contributed_icon_themes.len()
                        )),
                )
                .child(ith_chips);
        }

        let runtime_meta = ws
            .vsix_runtime
            .installed_metas
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(&item.id))
            .cloned();
        if let Some(rt_meta) = runtime_meta {
            let is_activated = ws
                .ext_activated_ids
                .iter()
                .any(|aid| aid.eq_ignore_ascii_case(&rt_meta.id));
            let (rt_badge, rt_color) = if rt_meta.js_disabled {
                ("JavaScript disabled", t.text_secondary)
            } else if rt_meta.main_js.is_none() {
                ("Native contributions", t.accent_emerald)
            } else if is_activated {
                ("JavaScript active", t.accent_emerald)
            } else {
                ("JavaScript inactive", t.text_secondary)
            };
            let mut rt_row = h_flex().w_full().flex_wrap().items_center().gap(px(8.0)).child(
                div()
                    .px(px(9.0))
                    .py(px(3.0))
                    .rounded(px(5.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(rt_color)
                    .text_size(px(11.0))
                    .text_color(rt_color)
                    .child(rt_badge),
            );
            if rt_meta.main_js.is_some() {
                let id = rt_meta.id.clone();
                let enable = rt_meta.js_disabled;
                rt_row = rt_row.child(
                    div().px(px(10.0)).py(px(5.0)).rounded(px(5.0))
                        .bg(t.bg_elevated).border_1().border_color(t.border_subtle)
                        .cursor_pointer().text_size(px(11.5)).text_color(t.text_primary)
                        .hover(|style| style.border_color(palette.primary))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.set_extension_js_enabled(&id, enable);
                            cx.notify();
                        }))
                        .child(i18n::tr(if enable { "Enable JavaScript" } else { "Disable JavaScript" })),
                );
            }
            if !rt_meta.js_disabled && !rt_meta.webview_views.is_empty() {
                let ext_id_wv = rt_meta.id.clone();
                rt_row = rt_row.child(
                    div()
                        .px(px(11.0))
                        .py(px(4.0))
                        .rounded(px(5.0))
                        .bg(palette.primary)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .text_size(px(11.5))
                        .text_color(t.bg_void)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.open_extension_webview_for_ext(&ext_id_wv);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Open Extension View")),
                );
            }
            contrib_card = contrib_card.child(rt_row);

            if !rt_meta.js_disabled && !rt_meta.commands.is_empty() {
                let mut cmd_chips = h_flex().w_full().flex_wrap().gap(px(6.0));
                for (cid, ctitle) in &rt_meta.commands {
                    let cid_run = cid.clone();
                    cmd_chips = cmd_chips.child(
                        div()
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.execute_extension_command(&cid_run);
                                    cx.notify();
                                }),
                            )
                            .child(format!("▶ {ctitle}")),
                    );
                }
                contrib_card = contrib_card
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_secondary)
                            .child(format!(
                                "Commands ({}) — click to run or use Ctrl+Shift+P:",
                                rt_meta.commands.len()
                            )),
                    )
                    .child(
                        div()
                            .id("ext-detail-commands-scroll")
                            .w_full()
                            .max_h(px(150.0))
                            .overflow_y_scroll()
                            .child(cmd_chips),
                    );
            }
        }

        let summary_line = format!(
            "Installed v{} · {} themes · {} icon themes · {} languages · {} grammars · {} snippets",
            ext_ins.version,
            ext_ins.contributed_themes.len(),
            ext_ins.contributed_icon_themes.len(),
            ext_ins.contributed_languages.len(),
            ext_ins.contributed_grammars,
            ext_ins.contributed_snippets,
        );
        contrib_card = contrib_card.child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(summary_line),
        );
        content = content.child(contrib_card);
    } else {
        content = content.child(
            v_flex()
                .w_full()
                .p(px(14.0))
                .gap(px(4.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_hairline)
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .child(i18n::tr("Install it to load what it declares (color themes, icon themes, languages, snippets).")),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Color themes appear in Settings › Theme and icon packs appear in Settings › Icons + Explorer automatically.")),
                ),
        );
    }

    if !readme.video_links.is_empty() {
        let mut vids = v_flex().w_full().gap(px(8.0)).child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(i18n::tr("VIDEO DEMOS (Click to preview player)")),
        );
        for (lbl, url) in &readme.video_links {
            let u_open = url.clone();
            let lbl_open = lbl.clone();
            vids = vids.child(
                h_flex()
                    .w_full()
                    .p(px(10.0))
                    .gap(px(10.0))
                    .rounded(px(8.0))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(t.border_hairline)
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary).bg(t.bg_elevated))
                    .items_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.open_extension_video_preview(&lbl_open, &u_open);
                            cx.notify();
                        }),
                    )
                    .child(svg().path("fluxicon/play.svg").size(px(14.0)).text_color(t.accent_secondary))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .child(lbl.clone()),
                    )
                    .child(div().text_size(px(11.0)).text_color(t.accent_emerald).child(i18n::tr("Preview Video ▶"))),
            );
        }
        content = content.child(vids);
    }

    let mut readme_col = v_flex()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .pt(px(10.0))
        .border_t_1()
        .border_color(t.border_hairline)
        .gap(px(10.0))
        .child(
            div()
                .w_full()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child("README"),
        );

    // Render README media cleanly inside README with smart natural sizing (exact FluxCode look — NEVER stretches small logos!)
    if !readme.media_images.is_empty() {
        let mut badge_strip = h_flex().w_full().flex_wrap().gap(px(6.0)).items_center();
        let mut has_badges = false;
        let mut media_blocks = v_flex().w_full().min_w_0().gap(px(10.0));
        let mut has_blocks = false;

        for (img_idx, (raw_url, img_path)) in readme.media_images.iter().enumerate() {
            let live_frames = animated_frames
                .iter()
                .find(|(p, _)| p == img_path)
                .map(|(_, f)| f);
            let url_low = raw_url.to_ascii_lowercase();
            let dims = image::image_dimensions(img_path).ok();

            if let Some(frames) = live_frames {
                has_blocks = true;
                let frame = frames[agent_panel::idle::preview_index(frames,anim_tick)].clone();
                let click_path = img_path.clone();
                let click_url = raw_url.clone();
                media_blocks = media_blocks.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .p(px(8.0))
                        .gap(px(6.0))
                        .rounded(px(8.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(t.border_hairline)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.open_media_lightbox(click_path.clone(), click_url.clone(), img_idx);
                                cx.notify();
                            }),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.accent_emerald)
                                        .child(if frames.len() == 1 { "Preview".to_owned() } else { format!("Animated preview · {} frames", frames.len()) }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(i18n::tr("Click to preview fullscreen ↗")),
                                ),
                        )
                        .child(
                            img(frame)
                                .w_full()
                                .max_w(px(620.0))
                                .max_h(px(340.0))
                                .rounded(px(6.0))
                                .object_fit(gpui::ObjectFit::Contain),
                        ),
                );
                continue;
            }

            let is_badge = url_low.contains("shields.io")
                || url_low.contains("badge")
                || dims.is_some_and(|(w, h)| h <= 44 && w > h * 2);
            if is_badge {
                has_badges = true;
                badge_strip = badge_strip.child(
                    img(img_path.clone())
                        .h(px(20.0))
                        .max_w(px(180.0))
                        .object_fit(gpui::ObjectFit::Contain),
                );
                continue;
            }

            let is_small_logo = url_low.contains("logo")
                || url_low.contains("icon")
                || dims.is_some_and(|(w, h)| w <= 260 && h <= 260)
                || dims.is_some_and(|(w, h)| (w as f32 / (h.max(1) as f32) - 1.0).abs() < 0.2 && w <= 520);

            has_blocks = true;
            let click_path = img_path.clone();
            let click_url = raw_url.clone();
            if is_small_logo {
                // Exact FluxCode compact logo size (92px, never blown up to 680px!) + clickable lightbox
                media_blocks = media_blocks.child(
                    div()
                        .w_full()
                        .py(px(4.0))
                        .child(
                            div()
                                .w(px(92.0))
                                .h(px(92.0))
                                .rounded(px(10.0))
                                .cursor_pointer()
                                .border_1()
                                .border_color(t.border_hairline)
                                .hover(|s| s.border_color(palette.primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.open_media_lightbox(click_path.clone(), click_url.clone(), img_idx);
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    img(img_path.clone())
                                        .w(px(88.0))
                                        .h(px(88.0))
                                        .rounded(px(10.0))
                                        .object_fit(gpui::ObjectFit::Contain),
                                ),
                        ),
                );
            } else {
                let target_w = dims.map(|(w, _)| (w as f32).min(620.0)).unwrap_or(620.0);
                let target_h = dims.map(|(_, h)| (h as f32).min(340.0)).unwrap_or(320.0);
                media_blocks = media_blocks.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .p(px(6.0))
                        .gap(px(4.0))
                        .rounded(px(8.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(t.border_hairline)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.open_media_lightbox(click_path.clone(), click_url.clone(), img_idx);
                                cx.notify();
                            }),
                        )
                        .child(
                            img(img_path.clone())
                                .max_w(px(target_w))
                                .max_h(px(target_h))
                                .rounded(px(5.0))
                                .object_fit(gpui::ObjectFit::Contain),
                        )
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(t.text_muted)
                                .child(i18n::tr("Click image to zoom fullscreen ↗")),
                        ),
                );
            }
        }
        if has_blocks {
            readme_col = readme_col.child(media_blocks);
        }
        if has_badges {
            readme_col = readme_col.child(badge_strip);
        }
    }

    if loading {
        readme_col = readme_col.child(
            div()
                .w_full()
                .min_w_0()
                .text_size(px(12.5))
                .text_color(t.text_muted)
                .child(i18n::tr("Loading official README & media previews from VS Code Marketplace…")),
        );
    } else if readme.raw_markdown.trim().is_empty() {
        readme_col = readme_col.child(
            div()
                .w_full()
                .min_w_0()
                .text_size(px(12.5))
                .text_color(t.text_secondary)
                .child(item.description.clone()),
        );
    } else {
        let mut in_code = false;
        let mut in_html_comment = false;
        let mut code_buf = String::new();
        let mut para_buf = String::new();

        let flush_para = |buf: &mut String, col: Div| -> Div {
            let text = clean_markdown_inline(buf);
            buf.clear();
            if text.is_empty() {
                col
            } else {
                col.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(12.5))
                        .line_height(px(19.0))
                        .text_color(t.text_secondary)
                        .child(text),
                )
            }
        };

        for raw_line in readme.raw_markdown.lines().take(320) {
            let tr = raw_line.trim();
            if in_html_comment {
                if tr.contains("-->") {
                    in_html_comment = false;
                }
                continue;
            }
            if tr.starts_with("<!--") {
                if !tr.contains("-->") {
                    in_html_comment = true;
                }
                continue;
            }
            if tr.starts_with("```") {
                readme_col = flush_para(&mut para_buf, readme_col);
                if in_code {
                    let trimmed_code = code_buf.trim_end();
                    if !trimmed_code.is_empty() {
                        readme_col = readme_col.child(
                            div()
                                .w_full()
                                .min_w_0()
                                .overflow_hidden()
                                .p(px(10.0))
                                .rounded(px(6.0))
                                .bg(t.bg_panel)
                                .border_1()
                                .border_color(t.border_hairline)
                                .text_size(px(11.5))
                                .line_height(px(17.0))
                                .text_color(t.text_secondary)
                                .child(trimmed_code.to_string()),
                        );
                    }
                    code_buf.clear();
                    in_code = false;
                } else {
                    in_code = true;
                }
                continue;
            }
            if in_code {
                code_buf.push_str(raw_line);
                code_buf.push('\n');
                continue;
            }
            // Skip blank lines, raw HTML tags, badge links, reference-link defs, HR, and table divider rows
            if tr.is_empty() {
                readme_col = flush_para(&mut para_buf, readme_col);
                continue;
            }
            if tr.starts_with("<img")
                || tr.starts_with("[![")
                || tr.starts_with("![")
                || tr.starts_with("</")
                || tr.starts_with("<div")
                || tr.starts_with("<p")
                || tr.starts_with("<table")
                || tr.starts_with("<tr")
                || tr.starts_with("<td")
                || tr.starts_with("<th")
                || tr.starts_with("<a ")
                || tr.starts_with("<hr")
                || tr == "---"
                || tr == "***"
                || tr == "___"
                || is_markdown_ref_def(tr)
                || is_markdown_table_sep(tr)
            {
                readme_col = flush_para(&mut para_buf, readme_col);
                continue;
            }

            if let Some(h1) = tr.strip_prefix("# ") {
                readme_col = flush_para(&mut para_buf, readme_col);
                let clean = clean_markdown_inline(h1);
                if !clean.is_empty() {
                    readme_col = readme_col.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .pt(px(10.0))
                            .pb(px(2.0))
                            .text_size(px(18.0))
                            .text_color(t.text_primary)
                            .child(clean),
                    );
                }
            } else if let Some(h2) = tr.strip_prefix("## ") {
                readme_col = flush_para(&mut para_buf, readme_col);
                let clean = clean_markdown_inline(h2);
                if !clean.is_empty() {
                    readme_col = readme_col.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .pt(px(10.0))
                            .pb(px(2.0))
                            .border_b_1()
                            .border_color(t.border_hairline)
                            .text_size(px(15.0))
                            .text_color(t.text_primary)
                            .child(clean),
                    );
                }
            } else if let Some(h3) = tr.strip_prefix("### ").or_else(|| tr.strip_prefix("#### ")) {
                readme_col = flush_para(&mut para_buf, readme_col);
                let clean = clean_markdown_inline(h3);
                if !clean.is_empty() {
                    readme_col = readme_col.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .pt(px(6.0))
                            .text_size(px(13.5))
                            .text_color(t.text_primary)
                            .child(clean),
                    );
                }
            } else if let Some(quote) = tr.strip_prefix("> ") {
                readme_col = flush_para(&mut para_buf, readme_col);
                let clean = clean_markdown_inline(quote);
                if !clean.is_empty() {
                    readme_col = readme_col.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .pl(px(12.0))
                            .py(px(4.0))
                            .border_1()
                            .border_color(palette.primary)
                            .bg(t.bg_panel)
                            .rounded(px(4.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(t.text_secondary)
                            .child(clean),
                    );
                }
            } else if tr.starts_with("- ") || tr.starts_with("* ") {
                readme_col = flush_para(&mut para_buf, readme_col);
                let clean = clean_markdown_inline(&tr[2..]);
                if !clean.is_empty() {
                    readme_col = readme_col.child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .pl(px(8.0))
                            .gap(px(8.0))
                            .items_start()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(12.5))
                                    .text_color(palette.primary)
                                    .child("•"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.5))
                                    .line_height(px(19.0))
                                    .text_color(t.text_secondary)
                                    .child(clean),
                            ),
                    );
                }
            } else if tr.starts_with('|') && tr.ends_with('|') {
                readme_col = flush_para(&mut para_buf, readme_col);
                let cells: Vec<String> = tr
                    .trim_matches('|')
                    .split('|')
                    .map(|c| clean_markdown_inline(c))
                    .filter(|c| !c.is_empty())
                    .collect();
                if !cells.is_empty() {
                    readme_col = readme_col.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(4.0))
                            .bg(t.bg_panel)
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .child(cells.join("  ·  ")),
                    );
                }
            } else {
                if !para_buf.is_empty() {
                    para_buf.push(' ');
                }
                para_buf.push_str(tr);
            }
        }
        readme_col = flush_para(&mut para_buf, readme_col);
    }

    content = content.child(readme_col);

    div()
        .flex_1()
        .size_full()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .bg(t.bg_editor)
        .child(
            div()
                .id("ext-detail-scroll")
                .size_full()
                .min_h_0()
                .min_w_0()
                .overflow_y_scroll()
                .track_scroll(&ws.ext_detail_scroll_handle)
                .child(content),
        )
}

fn is_markdown_ref_def(line: &str) -> bool {
    if !line.starts_with('[') {
        return false;
    }
    if let Some(pos) = line.find("]:") {
        let rest = line[pos + 2..].trim();
        rest.starts_with("http://") || rest.starts_with("https://") || rest.starts_with('#')
    } else {
        false
    }
}

fn is_markdown_table_sep(line: &str) -> bool {
    line.contains('|')
        && line
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// Cleans inline Markdown (`[label](url)`, `[label][ref]`, `**bold**`, `*italic*`, `` `code` ``,
/// inline `<tag>...</tag>` HTML, and HTML entities) into crisp readable UI prose with zero raw URL clutter.
fn clean_markdown_inline(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    // 1. Strip inline HTML tags `<...>`
    let mut no_html = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => no_html.push(ch),
            _ => {}
        }
    }
    s = no_html;

    // 2. Replace `[label](url)` and `![alt](url)` -> `label` (skipping images)
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let is_img = chars[i] == '!' && i + 1 < chars.len() && chars[i + 1] == '[';
        if is_img || chars[i] == '[' {
            let start = if is_img { i + 2 } else { i + 1 };
            let mut j = start;
            let mut depth = 1usize;
            while j < chars.len() && depth > 0 {
                if chars[j] == '[' {
                    depth += 1;
                } else if chars[j] == ']' {
                    depth -= 1;
                }
                j += 1;
            }
            if depth == 0 && j < chars.len() && (chars[j] == '(' || chars[j] == '[') {
                let close_ch = if chars[j] == '(' { ')' } else { ']' };
                let label: String = chars[start..j - 1].iter().collect();
                let mut k = j + 1;
                while k < chars.len() && chars[k] != close_ch {
                    k += 1;
                }
                if k < chars.len() {
                    if !is_img {
                        out.push_str(label.trim());
                    }
                    i = k + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }

    // 3. Clean emphasis markers & common HTML entities
    let cleaned = out
        .replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&nbsp;", " ");

    // Collapse repeated whitespace
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn render_git_graph_viewer(
    ws: &NakrothRootWindow,
    commits: &[git_ui::graph::CommitGraphNode],
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let mut rows = v_flex()
        .id("visual-git-graph-scroll")
        .flex_1().min_h_0().overflow_y_scroll();
    let mut toolbar = h_flex().h(px(36.0)).w_full().px(px(10.0)).gap(px(8.0))
        .items_center().bg(t.bg_panel).border_b_1().border_color(t.border_hairline)
        .text_size(px(11.0)).text_color(t.text_secondary)
        .child(h_flex().gap(px(5.0)).items_center().flex_shrink_0()
            .child("Repo:")
            .child(div().min_w(px(76.0)).px(px(8.0)).py(px(3.0))
                .bg(t.bg_editor).border_1().border_color(t.border_subtle)
                .child(std::path::Path::new(&ws.project_path)
                    .file_name().and_then(|name| name.to_str()).unwrap_or("Repository").to_string())));
    toolbar = toolbar.child(h_flex().gap(px(5.0)).items_center().flex_shrink_0()
        .child("Branches:")
        .child(div().min_w(px(90.0)).px(px(8.0)).py(px(3.0))
            .bg(t.bg_editor).border_1().border_color(t.border_subtle)
            .cursor_pointer().hover(|s| s.bg(t.bg_elevated))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
            this.git_graph_current_branch_only = !this.git_graph_current_branch_only;
            cx.notify();
        })).child(if ws.git_graph_current_branch_only {
            "Current ▾" } else { "Show All ▾" })));

    let authors: Vec<String> = commits.iter().map(|c| c.author.clone())
        .fold(Vec::new(), |mut names, name| {
            if !names.contains(&name) { names.push(name); }
            names
        });
    let next_authors = authors.clone();
    toolbar = toolbar.child(h_flex().gap(px(5.0)).items_center().flex_shrink_0()
        .child("Authors:")
        .child(div().min_w(px(76.0)).max_w(px(130.0)).overflow_hidden()
            .px(px(8.0)).py(px(3.0)).bg(t.bg_editor)
            .border_1().border_color(t.border_subtle)
            .cursor_pointer().hover(|s| s.bg(t.bg_elevated))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                let next = this.git_graph_author_filter.as_ref()
                    .and_then(|author| next_authors.iter().position(|name| name == author))
                    .map(|index| index + 1).unwrap_or(0);
                this.git_graph_author_filter = next_authors.get(next).cloned();
                cx.notify();
            }))
            .child(format!("{} ▾", ws.git_graph_author_filter.as_deref().unwrap_or("All")))));
    toolbar = toolbar.child(div().flex_shrink_0().px(px(5.0)).cursor_pointer()
        .hover(|s| s.bg(t.bg_elevated))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
            this.git_graph_show_remote = !this.git_graph_show_remote;
            cx.notify();
        }))
        .child(if ws.git_graph_show_remote { "☑ Remote" } else { "□ Remote" }));
    toolbar = toolbar.child(div().ml_auto().flex_shrink_0().px(px(5.0)).cursor_pointer().hover(|s| s.bg(t.bg_elevated))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
            this.git_graph_search_open = !this.git_graph_search_open;
            this.input_target = if this.git_graph_search_open { InputTarget::GitGraphSearch }
                else { InputTarget::None };
            cx.notify();
        })).child("⌕"));
    toolbar = toolbar.child(div().flex_shrink_0().px(px(5.0)).cursor_pointer().hover(|s| s.bg(t.bg_elevated))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
            this.git_graph_show_stats = !this.git_graph_show_stats;
            cx.notify();
        })).child("▥"));
    toolbar = toolbar.child(div().flex_shrink_0().px(px(5.0)).cursor_pointer().hover(|s| s.bg(t.bg_elevated))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
            this.open_visual_git_graph_tab();
            cx.notify();
        })).child("↻"));
    if ws.git_graph_search_open {
        toolbar = toolbar.child(div().w(px(180.0)).px(px(6.0)).border_1()
            .border_color(t.border_subtle).cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                this.input_target = InputTarget::GitGraphSearch;
                cx.notify();
            })).child(if ws.git_graph_search.is_empty() {
                "Find commits...".to_string()
            } else { ws.git_graph_search.clone() }));
    }
    let columns = h_flex().h(px(26.0)).w_full().px(px(8.0))
        .items_center().border_b_1().border_color(t.border_hairline)
        .bg(t.bg_elevated).text_color(t.text_secondary).text_size(px(10.5))
        .child(div().w(px(86.0)).flex_shrink_0().child("Graph"))
        .child(div().flex_1().min_w_0().child("Description"))
        .child(div().w(px(116.0)).flex_shrink_0().child("Date"))
        .child(div().w(px(132.0)).flex_shrink_0().child("Author"))
        .child(div().w(px(72.0)).flex_shrink_0().child("Commit"));
    let visible = commits.len().min(ws.git_graph_visible_rows);
    let reachable = if ws.git_graph_current_branch_only || !ws.git_graph_show_remote {
        let by_sha: std::collections::HashMap<&str, &git_ui::graph::CommitGraphNode> = commits.iter()
            .map(|commit| (commit.sha.as_str(), commit)).collect();
        let mut reachable = std::collections::HashSet::new();
        let mut pending: Vec<&str> = commits.iter()
            .filter(|commit| commit.refs.iter().any(|reference| {
                if ws.git_graph_current_branch_only { reference.contains("HEAD") }
                else { !reference.starts_with("origin/") && !reference.starts_with("upstream/") }
            }))
            .map(|commit| commit.sha.as_str()).collect();
        while let Some(sha) = pending.pop() {
            if reachable.insert(sha) {
                if let Some(commit) = by_sha.get(sha) {
                    pending.extend(commit.parents.iter().map(String::as_str));
                }
            }
        }
        Some(reachable)
    } else { None };
    let filtered: Vec<_> = commits.iter().take(visible)
        .filter(|commit| reachable.as_ref().is_none_or(|set| set.contains(commit.sha.as_str())))
        .cloned().collect();
    let connections = git_ui::graph::graph_row_connections(&filtered);
    let graph_width = 86.0;
    if commits.is_empty() {
        rows = rows.child(div().py(px(24.0)).text_size(px(12.0))
            .text_color(t.text_muted).child("No commits found in this repository."));
    }
    for (index, c) in filtered.iter().enumerate() {
        let query = ws.git_graph_search.trim();
        if ws.git_graph_author_filter.as_ref().is_some_and(|author| &c.author != author)
            || (!query.is_empty() && ![c.subject.as_str(), c.sha.as_str(), c.author.as_str()]
                .iter().any(|field| field.to_lowercase().contains(&query.to_lowercase()))) {
            continue;
        }
        let selected = ws.git_graph_selected_sha.as_deref() == Some(c.sha.as_str());
        let dot_col = theme_core::parse_hex_rgba(&c.color_hex).unwrap_or(t.accent_primary);
        let sha_click = c.sha.clone();
        let lane = c.lane.min(15) as f32;
        let mut graph = div().relative().w(px(graph_width)).h(px(24.0)).flex_shrink_0();
        for &rail_lane in &connections[index].rails {
            if rail_lane >= 16 { continue; }
            let color = theme_core::parse_hex_rgba(git_ui::graph::GRAPH_LANE_HEX[rail_lane % 6])
                .unwrap_or(t.accent_primary);
            graph = graph.child(div().absolute().left(px(rail_lane as f32 * 14.0 + 6.0))
                .top(px(0.0)).w(px(2.0)).h_full().bg(color));
        }
        for &(from, to) in &connections[index].bridges {
            if from >= 16 || to >= 16 { continue; }
            let color = theme_core::parse_hex_rgba(git_ui::graph::GRAPH_LANE_HEX[from % 6])
                .unwrap_or(t.accent_primary);
            graph = graph.child(div().absolute().left(px(from.min(to) as f32 * 14.0 + 7.0))
                .top(px(13.0)).w(px(from.abs_diff(to) as f32 * 14.0))
                .h(px(2.0)).bg(color));
        }
        graph = graph.child(div().absolute().left(px(lane * 14.0 + 2.0)).top(px(7.0))
            .size(px(9.0)).rounded(px(5.0)).bg(dot_col));
        let mut refs = h_flex().gap(px(4.0)).flex_shrink_0();
        for reference in c.refs.iter().filter(|reference| ws.git_graph_show_remote
            || !reference.contains("origin/")).take(2) {
            refs = refs.child(div().max_w(px(90.0)).overflow_hidden().px(px(5.0)).rounded(px(3.0))
                .bg(t.bg_elevated).text_size(px(10.0))
                .text_color(t.accent_emerald).child(reference.clone()));
        }
        if c.refs.len() > 2 {
            refs = refs.child(div().text_size(px(10.0)).text_color(t.text_muted)
                .child(format!("+{}", c.refs.len() - 2)));
        }
        rows = rows.child(
            h_flex()
                .h(px(24.0)).w_full()
                .px(px(8.0))
                .items_center()
                .border_b_1()
                .border_color(t.border_hairline)
                .bg(if selected { t.bg_elevated } else { t.bg_editor })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.select_git_graph_commit(&sha_click);
                        cx.notify();
                    }),
                )
                .child(graph)
                .child(h_flex().flex_1().min_w_0().gap(px(5.0)).items_center()
                    .child(refs)
                    .child(div().flex_1().min_w_0().overflow_hidden()
                        .text_size(px(11.5)).text_color(t.text_primary)
                        .child(c.subject.clone())))
                .child(div().w(px(116.0)).flex_shrink_0().overflow_hidden()
                    .text_size(px(10.5)).text_color(t.text_muted)
                    .child(c.date.clone()))
                .child(div().w(px(132.0)).flex_shrink_0().overflow_hidden()
                    .text_size(px(10.5)).text_color(t.text_secondary)
                    .child(c.author.clone()))
                .child(div().w(px(72.0)).flex_shrink_0().font_family(crate::resolved_mono_font("JetBrains Mono"))
                    .text_size(px(10.5)).text_color(t.text_muted)
                    .child(c.short_sha.clone())),
        );
        if selected {
            let sha = c.sha.as_str();
            let inspect_sha = c.sha.clone();
            let mut files = v_flex().gap(px(3.0))
                .child(div().text_size(px(10.5)).text_color(t.text_secondary).child("Changed files"));
            for line in ws.git_graph_selected_detail.lines().filter(|line| line.contains(" | ")).take(32) {
                files = files.child(div().text_size(px(10.5)).text_color(t.text_primary)
                    .child(line.trim().to_string()));
            }
            let summary = ws.git_graph_selected_detail.split("\n\n").take(2)
                .collect::<Vec<_>>().join("\n\n");
            rows = rows.child(v_flex().id("git-graph-inline-detail").w_full().h(px(188.0)).flex_shrink_0().overflow_y_scroll()
                .border_b_1().border_color(t.border_hairline).bg(t.bg_panel)
                .child(h_flex().h(px(28.0)).px(px(12.0)).justify_between().items_center()
                    .child(div().text_size(px(11.0)).text_color(t.text_primary)
                        .child(format!("Commit {}", &sha[..sha.len().min(12)])))
                    .child(div().cursor_pointer().text_size(px(10.5)).text_color(t.accent_primary)
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                            this.open_git_commit_inspect(&inspect_sha);
                            cx.notify();
                        })).child("Open full diff")))
                .child(h_flex().w_full().p(px(12.0)).gap(px(12.0)).items_start()
                    .child(div().flex_1().min_w_0().font_family(crate::resolved_mono_font("JetBrains Mono"))
                        .text_size(px(10.5)).text_color(t.text_secondary).child(summary))
                    .child(div().w(px(300.0)).flex_shrink_0().border_l_1()
                        .border_color(t.border_hairline).pl(px(12.0)).child(files))));
        }
    }
    if visible < commits.len() || ws.git_graph_has_more {
        rows = rows.child(div().py(px(10.0)).cursor_pointer()
            .text_size(px(12.0)).text_color(t.accent_primary)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                this.load_more_git_graph_rows();
                cx.notify();
            }))
            .child(format!("Load older commits (showing {visible} of {})", commits.len())));
    }
    let mut viewer = v_flex().relative().flex_1().h_full().min_h_0().overflow_hidden()
        .child(toolbar).child(columns).child(rows);
    if ws.git_graph_show_stats {
        use chrono::{Datelike, Timelike};
        let mut activity = [[0usize; 12]; 7];
        for commit in commits {
            if let Some(date) = chrono::DateTime::<chrono::Utc>::from_timestamp(commit.unix_time, 0) {
                activity[date.weekday().num_days_from_sunday() as usize][date.hour() as usize / 2] += 1;
            }
        }
        let peak = activity.iter().flatten().copied().max().unwrap_or(1).max(1);
        let mut stats = v_flex().absolute().right(px(18.0)).top(px(68.0))
            .w(px(350.0)).p(px(12.0)).gap(px(8.0)).bg(t.bg_panel)
            .border_1().border_color(t.border_subtle).shadow_lg()
            .child(h_flex().justify_between().items_center()
                .child(div().text_size(px(12.0)).text_color(t.text_primary).child("Statistics"))
                .child(div().cursor_pointer().text_color(t.text_muted)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                        this.git_graph_show_stats = false;
                        cx.notify();
                    })).child("×")))
            .child(div().text_size(px(10.5)).text_color(t.text_secondary)
                .child(format!("{} commits   ·   {} contributors   ·   peak {}", commits.len(), authors.len(), peak)))
            .child(div().text_size(px(10.5)).text_color(t.text_secondary).child("Commit Activity"));
        for (day, label) in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].iter().enumerate() {
            let mut weekday = h_flex().gap(px(3.0)).items_center()
                .child(div().w(px(30.0)).text_size(px(9.0)).text_color(t.text_muted).child(*label));
            for count in activity[day] {
                weekday = weekday.child(div().w(px(21.0)).h(px(8.0)).rounded(px(2.0))
                    .bg(if count == 0 { t.bg_elevated } else { t.accent_primary }));
            }
            stats = stats.child(weekday);
        }
        stats = stats.child(div().text_size(px(10.5)).text_color(t.text_secondary)
            .child("Commits by Author"));
        for author in authors.iter().take(3) {
            let authored = commits.iter().filter(|commit| &commit.author == author).count();
            stats = stats.child(h_flex().justify_between().text_size(px(10.5))
                .text_color(t.text_secondary).child(author.clone()).child(authored.to_string()));
        }
        viewer = viewer.child(stats);
    }
    viewer
}

fn render_empty_welcome(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let mut card = v_flex()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .px(px(24.0))
        .py(px(18.0));

    card = card
        .child(img("icon/nakroth.png").w(px(78.0)).h(px(78.0)))
        .child(
            v_flex()
                .items_center()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(20.0))
                        .text_color(t.text_primary)
                        .child("Nakroth"),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(palette.primary)
                        .child(i18n::t("welcome.subtitle")),
                ),
        )
        .child(
            v_flex()
                .mt(px(10.0))
                .gap(px(8.0))
                .child(
                    h_flex()
                        .gap(px(12.0))
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.text_color(t.text_primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.open_folder_dialog(cx);
                                cx.notify();
                            }),
                        )
                        .child(kbd_badge("Ctrl+O", t))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_secondary)
                                .child(i18n::t("welcome.open_project")),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(12.0))
                        .items_center()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.open_command_palette("");
                                cx.notify();
                            }),
                        )
                        .child(kbd_badge("Ctrl+P", t))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_secondary)
                                .child(i18n::t("welcome.open_file")),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(12.0))
                        .items_center()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.docks.right_visible = true;
                                this.input_target = InputTarget::AiComposer;
                                cx.notify();
                            }),
                        )
                        .child(kbd_badge("Ctrl+Shift+A", t))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_secondary)
                                .child(i18n::t("welcome.start_ai")),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(12.0))
                        .items_center()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.open_command_palette(">");
                                cx.notify();
                            }),
                        )
                        .child(kbd_badge("Ctrl+Shift+P", t))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_secondary)
                                .child(i18n::t("welcome.all_commands")),
                        ),
                ),
        );

    v_flex()
        .flex_1()
        .size_full()
        .items_center()
        .justify_center()
        .bg(ws.surface_bg_for(crate::v112_features::GlassSurfaceKind::Content, t.bg_editor))
        .child(card)
}

/// Live Bottom Panel (`Terminal` | `Problems` | `Output` | `Ports`) with real command execution & clickable links!
pub fn render_bottom_panel(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let input_entity = cx.entity();
    let input_focus = ws.focus_handle.clone();
    let t = &ws.theme;
    let palette = ws.project_palette();
    let active_tab = ws.docks.active_bottom_tab;
    let extension_tabs = ws.extension_panel_tabs(cx);

    let tab_btn = |kind: BottomPanelTab, label: String, cx: &mut Context<NakrothRootWindow>| {
        let is_active = active_tab == kind;
        h_flex()
            .flex_shrink_0()
            .px(px(10.0))
            .h(px(26.0))
            .rounded(px(5.0))
            .items_center()
            .bg(if is_active {
                t.bg_elevated
            } else {
                Rgba { a: 0.0, ..t.bg_panel }
            })
            .text_size(px(12.0))
            .text_color(if is_active { t.text_primary } else { t.text_secondary })
            .cursor_pointer()
            .hover(|s| s.text_color(t.text_primary).bg(t.bg_elevated))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.docks.active_bottom_tab = kind;
                    if kind == BottomPanelTab::Ports {
                        this.listening_ports = crate::ports::scan_local_listening_ports();
                    } else if kind == BottomPanelTab::Terminal {
                        this.ensure_primary_terminal_ready();
                    }
                    cx.notify();
                }),
            )
            .child(label)
    };

    let header = h_flex()
        .h(px(34.0))
        .w_full()
        .px(px(10.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .id("bottom-panel-tabs").min_w_0().overflow_x_scroll()
                .gap(px(4.0))
                .items_center()
                .child(tab_btn(
                    BottomPanelTab::Problems,
                    if ws.problems.is_empty() {
                        i18n::t("panel.problems")
                    } else {
                        format!("{} {}", i18n::t("panel.problems"), ws.problems.len())
                    },
                    cx,
                ))
                .children(extension_tabs)
                .child(tab_btn(BottomPanelTab::Output, i18n::t("panel.output"), cx))
                .child(tab_btn(
                    BottomPanelTab::DebugConsole,
                    i18n::t("panel.debug_console"),
                    cx,
                ))
                .child(tab_btn(BottomPanelTab::Terminal, i18n::t("panel.terminal"), cx))
                .child(tab_btn(
                    BottomPanelTab::Ports,
                    if ws.listening_ports.is_empty() {
                        i18n::t("panel.ports")
                    } else {
                        format!("{} {}", i18n::t("panel.ports"), ws.listening_ports.len())
                    },
                    cx,
                )),
        )
        .child(
            // Exact VS Code Terminal right action bar: [■ Stop if running] [>_ shell - App] [+ v] [split] [trash] [...] | [maximize] [x]
            h_flex()
                .flex_shrink_0()
                .gap(px(4.0))
                .items_center()
                .when(
                    ws.terminal_running_pid
                        .load(std::sync::atomic::Ordering::Relaxed)
                        != 0,
                    |el| {
                        el.child(
                            h_flex()
                                .h(px(22.0))
                                .px(px(8.0))
                                .gap(px(4.0))
                                .rounded(px(4.0))
                                .bg(t.accent_danger)
                                .items_center()
                                .cursor_pointer()
                                .text_size(px(10.5))
                                .text_color(t.text_on_accent)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.kill_running_terminal_process();
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("■ Kill (Ctrl+C)")),
                        )
                    },
                )
                .child(
                    // [+] Spawn real new PTY shell tab
                    h_flex()
                        .size(px(24.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.docks.active_bottom_tab = BottomPanelTab::Terminal;
                                let prof = this.terminal_shell_profile.clone();
                                this.add_terminal_tab(&prof);
                                this.input_target = InputTarget::TerminalInput;
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/plus.svg").size(px(13.0)).text_color(t.text_secondary)),
                )
                .child(
                    // [v] Shell profile dropdown (powershell / cmd / git-bash)
                    h_flex()
                        .size(px(22.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(4.0))
                        .bg(if ws.terminal_profile_menu_open {
                            t.bg_elevated
                        } else {
                            Rgba { a: 0.0, ..t.bg_panel }
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.terminal_profile_menu_open = !this.terminal_profile_menu_open;
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/chevron-down.svg")
                                .size(px(12.0))
                                .text_color(t.text_secondary),
                        ),
                )
                .child(
                    // Split terminal (auto-spawns split PTY immediately, drops PTY when closed)
                    h_flex()
                        .size(px(24.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(4.0))
                        .bg(if ws.terminal_split_open {
                            t.bg_elevated
                        } else {
                            Rgba { a: 0.0, ..t.bg_panel }
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.terminal_split_open = !this.terminal_split_open;
                                this.docks.active_bottom_tab = BottomPanelTab::Terminal;
                                if this.terminal_split_open {
                                    this.ensure_primary_terminal_ready();
                                    this.ensure_split_terminal_ready();
                                    this.clear_terminal_overlays();
                                    this.terminal_split_focused = true;
                                    this.input_target = InputTarget::TerminalInput;
                                } else {
                                    if let Some(mut sp) = this.split_interactive_pty.take() {
                                        sp.close();
                                    }
                                    this.clear_terminal_overlays();
                                    this.terminal_split_focused = false;
                                }
                                this.sync_terminal_pty_sizes();
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/columns-2.svg")
                                .size(px(13.0))
                                .text_color(if ws.terminal_split_open {
                                    palette.primary
                                } else {
                                    t.text_secondary
                                }),
                        ),
                )
                .child(
                    // Kill active terminal tab (or restart clean if only 1 tab)
                    h_flex()
                        .size(px(24.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.kill_or_restart_active_terminal();
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/trash-2.svg").size(px(13.0)).text_color(t.text_secondary)),
                )
                .child({
                    let rail_shown = ws.is_terminal_shells_rail_visible();
                    // Toggle right Shells tabs rail (auto-hidden when 1 tab, auto-shown when 2+ tabs)
                    h_flex()
                        .size(px(24.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(4.0))
                        .bg(if rail_shown {
                            t.bg_elevated
                        } else {
                            Rgba { a: 0.0, ..t.bg_panel }
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.v114.terminal_shells_rail_override = Some(!rail_shown);
                                this.sync_terminal_pty_sizes();
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/panel-right.svg")
                                .size(px(13.0))
                                .text_color(if rail_shown {
                                    palette.primary
                                } else {
                                    t.text_secondary
                                }),
                        )
                })
                .child(
                    // 1-click jump to Terminal Appearance (Wallpaper, Opacity, Nerd Font, PowerShell 7)
                    h_flex()
                        .size(px(24.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.settings_open = true;
                                this.active_settings_tab = crate::SettingsTab::TerminalAndRemoteSsh;
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/settings.svg").size(px(12.5)).text_color(t.text_secondary)),
                )
                .child(div().w(px(1.0)).h(px(14.0)).mx(px(2.0)).bg(t.border_hairline))
                .child(
                    // Maximize / Restore panel size (exact VS Code full-height panel toggle!)
                    h_flex()
                        .size(px(24.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(4.0))
                        .bg(if ws.terminal_maximized {
                            palette.subtle_bg
                        } else {
                            Rgba { a: 0.0, ..t.bg_panel }
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.terminal_maximized = !this.terminal_maximized;
                                this.sync_terminal_pty_sizes();
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path(if ws.terminal_maximized {
                                    "fluxicon/chevron-down.svg"
                                } else {
                                    "fluxicon/chevron-up.svg"
                                })
                                .size(px(14.0))
                                .text_color(if ws.terminal_maximized {
                                    palette.primary
                                } else {
                                    t.text_secondary
                                }),
                        ),
                )
                .child(
                    // Close panel [x]
                    h_flex()
                        .size(px(24.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.docks.bottom_visible = false;
                                this.terminal_profile_menu_open = false;
                                this.persist_docks();
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/x.svg").size(px(13.0)).text_color(t.text_secondary)),
                ),
        );

    let body = match active_tab {
        BottomPanelTab::Extension => ws.render_extension_bottom(cx).unwrap_or_else(||div().p(px(10.)).child("No active extension view")),
        BottomPanelTab::Terminal => {
            let focused = ws.input_target == InputTarget::TerminalInput;
            let split_active = ws.terminal_split_open;
            let primary_focused = focused && !ws.terminal_split_focused;
            let split_focused = focused && ws.terminal_split_focused;
            // Guaranteed registered OS monospace font (verified via Win32 EnumFontFamiliesExW — never proportional Segoe UI!)
            let term_font = crate::resolved_mono_font(&ws.settings.terminal_font_family);
            let term_sz = ws.settings.terminal_font_size.clamp(10.0, 22.0);
            let term_lh = ws.settings.terminal_line_height.clamp(1.05, 1.80);
            let row_h = (term_sz * term_lh).ceil();
            let char_ratio = crate::v112_features::mono_font_char_ratio(&term_font);
            let char_w = (term_sz * char_ratio).max(6.8);
            let cursor_style = ws.settings.terminal_cursor_style.to_ascii_lowercase();
            let custom_term_bg = resolve_terminal_bg_tint(&ws.settings.terminal_bg_color, t.bg_elevated);
            let term_wallpaper = ws.terminal_bg_image_cache.clone();
            let has_wallpaper = term_wallpaper.is_some();
            let term_wallpaper_opacity = ws.settings.terminal_bg_opacity.clamp(0.08, 0.85);
            let term_wallpaper_is_contain = ws.settings.terminal_bg_fit.eq_ignore_ascii_case("contain");
            let show_shells_rail = ws.is_terminal_shells_rail_visible();

            let render_pty_surface = |pty_opt: Option<&crate::pty_terminal::InteractivePtySession>,
                                      pane_focused: bool,
                                      is_split: bool,
                                      cx: &mut Context<NakrothRootWindow>|
             -> Div {
                let alt_bg = pty_opt
                    .map(|p| p.is_alternate_screen())
                    .unwrap_or(false);
                let scrollback_lines = pty_opt.map(|p| p.scrollback()).unwrap_or(0);
                // When a Windows Terminal-style wallpaper is active on the parent surface, keep pane canvas transparent
                // so the wallpaper + uniform glass scrim shines seamlessly edge-to-edge without any seams!
                let pane_bg = if has_wallpaper {
                    if alt_bg {
                        Rgba { a: 0.42, ..custom_term_bg }
                    } else {
                        Rgba { a: 0.0, ..custom_term_bg }
                    }
                } else {
                    custom_term_bg
                };
                let canvas_bg = custom_term_bg;
                let term_bounds = if is_split {
                    ws.split_term_bounds.clone()
                } else {
                    ws.primary_term_bounds.clone()
                };
                let term_bounds_move = term_bounds.clone();
                let term_bounds_scroll = term_bounds.clone();
                let term_cols = pty_opt.map(|p| p.grid_cols()).unwrap_or(120);
                let term_rows_count = pty_opt.map(|p| usize::from(p.size().1)).unwrap_or(24);
                let mut pane = v_flex()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .overflow_hidden()
                    .bg(pane_bg)
                    .px(px(10.0))
                    .py(px(6.0))
                    .gap(px(0.0))
                    .overflow_hidden()
                    .cursor_text()
                    .font_family(term_font.clone())
                    .text_size(px(term_sz))
                    .on_scroll_wheel(cx.listener(move |this, ev: &gpui::ScrollWheelEvent, _win, cx| {
                        cx.stop_propagation();
                        let dy: f32 = ev.delta.pixel_delta(px(20.0)).y.into();
                        let target_pty = if is_split {
                            &mut this.split_interactive_pty
                        } else {
                            &mut this.interactive_pty
                        };
                        if let Some(pty) = target_pty {
                            let steps = (dy.abs() / row_h.max(1.0)).ceil().clamp(0.0, 12.0) as usize;
                            if steps == 0 {
                                return;
                            }
                            if pty.is_alternate_screen() {
                                let (row, col) = crate::workspace_ui_helpers::terminal_point_to_cell(
                                    ev.position,
                                    term_bounds_scroll.get(),
                                    0.0,
                                    0.0,
                                    10.0,
                                    6.0,
                                    char_w,
                                    row_h,
                                    term_rows_count,
                                    term_cols as usize,
                                );
                                if let Some(seq) = pty.wheel_sequence(dy > 0.0, col + 1, row + 1) {
                                    for _ in 0..steps {
                                        if let Err(error) = pty.write_input(&seq) { this.settings_status_toast = format!("Terminal input failed: {error}"); }
                                    }
                                }
                            } else {
                                let cur = pty.scrollback();
                                if dy > 0.0 {
                                    pty.set_scrollback(cur.saturating_add(steps));
                                } else if dy < 0.0 {
                                    pty.set_scrollback(cur.saturating_sub(steps));
                                }
                            }
                        }
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.input_target = InputTarget::TerminalInput;
                            if this.terminal_split_focused != is_split { this.clear_terminal_overlays(); }
                            this.terminal_split_focused = is_split;
                            this.terminal_profile_menu_open = false;
                            if is_split {
                                this.ensure_split_terminal_ready();
                            } else {
                                this.ensure_primary_terminal_ready();
                            }
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, cx| {
                        if this.terminal_sel_dragging && this.terminal_sel_is_split == is_split {
                            if ev.pressed_button != Some(MouseButton::Left) {
                                this.terminal_sel_dragging = false;
                                cx.notify();
                                return;
                            }
                            let (r, c) = crate::workspace_ui_helpers::terminal_point_to_cell(
                                ev.position,
                                term_bounds_move.get(),
                                0.0,
                                0.0,
                                10.0,
                                6.0,
                                char_w,
                                row_h,
                                term_rows_count.max(1),
                                term_cols.max(1),
                            );
                            if this.terminal_sel_end != Some((r, c)) {
                                this.terminal_sel_end = Some((r, c));
                                cx.notify();
                            }
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if this.terminal_sel_dragging && this.terminal_sel_is_split == is_split {
                                this.terminal_sel_dragging = false;
                                if this.settings.terminal_copy_on_select {
                                    if let (Some(a), Some(b)) =
                                        (this.terminal_sel_anchor, this.terminal_sel_end)
                                    {
                                        if a != b {
                                            let pty_ref = if is_split {
                                                this.split_interactive_pty.as_ref()
                                            } else {
                                                this.interactive_pty.as_ref()
                                            };
                                            if let Some(pty) = pty_ref {
                                                let rows = pty.plain_rows();
                                                let txt =
                                                    crate::pty_terminal::extract_char_selection(
                                                        &rows, a, b,
                                                    );
                                                if !txt.trim().is_empty() {
                                                    cx.write_to_clipboard(
                                                        gpui::ClipboardItem::new_string(txt),
                                                    );
                                                    this.settings_status_toast =
                                                        "Copied terminal selection".into();
                                                }
                                            }
                                        }
                                    }
                                }
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.input_target = InputTarget::TerminalInput;
                            if this.terminal_split_focused != is_split { this.clear_terminal_overlays(); }
                            this.terminal_split_focused = is_split;
                            // Smart right-click: copy active selection if present, else paste clipboard!
                            if this.terminal_sel_is_split == is_split {
                                if let (Some(a), Some(b)) =
                                    (this.terminal_sel_anchor, this.terminal_sel_end)
                                {
                                    if a != b {
                                        let pty_ref = if is_split {
                                            this.split_interactive_pty.as_ref()
                                        } else {
                                            this.interactive_pty.as_ref()
                                        };
                                        if let Some(pty) = pty_ref {
                                            let rows = pty.plain_rows();
                                            let txt = crate::pty_terminal::extract_char_selection(
                                                &rows, a, b,
                                            );
                                            if !txt.is_empty() {
                                                cx.write_to_clipboard(
                                                    gpui::ClipboardItem::new_string(txt),
                                                );
                                                this.terminal_sel_anchor = None;
                                                this.terminal_sel_end = None;
                                                this.terminal_sel_dragging = false;
                                                this.settings_status_toast =
                                                    "Copied terminal selection".into();
                                                cx.notify();
                                                return;
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some(txt) = cx.read_from_clipboard().and_then(|c| c.text()) {
                                let target_pty = if is_split {
                                    &mut this.split_interactive_pty
                                } else {
                                    &mut this.interactive_pty
                                };
                                if let Some(pty) = target_pty {
                                    if let Err(error) = pty.write_paste(&txt) { this.settings_status_toast = format!("Terminal input failed: {error}"); }
                                }
                            }
                            cx.notify();
                        }),
                    );

                if let Some(pty) = pty_opt {
                    let grid_rows = pty.render_grid_rows(pane_focused);
                    let plain_rows = pty.plain_rows();
                    let searching = ws.terminal_search_open && ws.terminal_split_focused == is_split;
                    let top_row = pty.history_len().saturating_sub(scrollback_lines);
                    let visible = |row: &usize| row.checked_sub(top_row).filter(|i| *i < term_rows_count);
                    let active_search_row = ws.terminal_matches.get(ws.terminal_search_match_idx)
                        .filter(|_| searching).and_then(visible);
                    let first = ws.terminal_matches.partition_point(|r| *r < top_row);
                    let search_hits = ws.terminal_matches[first..].iter().take_while(|_| searching)
                        .map_while(visible).collect();
                    let sel_bounds = if ws.terminal_sel_is_split == is_split {
                        match (ws.terminal_sel_anchor, ws.terminal_sel_end) {
                            (Some(a), Some(b)) => Some(if a <= b { (a, b) } else { (b, a) }),
                            (Some(a), None) => Some((a, a)),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    let pane_left_est = if ws.docks.left_visible {
                        50.0 + ws.docks.left_width
                    } else {
                        50.0
                    } + if is_split {
                        let right_w = if ws.docks.right_visible { ws.docks.right_width } else { 0.0 };
                        let rail_w = if show_shells_rail { 148.0 } else { 0.0 };
                        ((ws.last_viewport_w - 50.0 - if ws.docks.left_visible { ws.docks.left_width } else { 0.0 } - right_w - rail_w).max(200.0)) * 0.5
                    } else {
                        0.0
                    };
                    let grid_rows_len = grid_rows.len().max(1);
                    let grid_rows = std::sync::Arc::new(grid_rows);
                    let paint_rows = grid_rows.clone();
                    let (cursor_row, cursor_col) = pty.cursor_position();
                    let preedit = if pane_focused && scrollback_lines == 0 {
                        ws.terminal_preedit.clone()
                    } else {
                        String::new()
                    };
                    let paint_config = TerminalPaintConfig {
                        cell_width: char_w,
                        line_height: row_h,
                        font_size: term_sz,
                        foreground: t.text_primary,
                        background: canvas_bg,
                        cursor: Rgba { a: 0.92, ..t.text_primary },
                        cursor_outline: t.text_secondary,
                        cursor_style: cursor_style.clone(),
                        focused: pane_focused,
                        wallpaper: has_wallpaper,
                        alternate_screen: alt_bg,
                        search_hits,
                        active_search_row,
                        selection: sel_bounds,
                        search_color: t.accent_secondary,
                        active_color: palette.primary,
                        preedit,
                        preedit_cursor: (cursor_row as usize, cursor_col as usize),
                    };
                    let paint_input_entity = input_entity.clone();
                    let paint_input_focus = input_focus.clone();
                    pane = pane.child(gpui::canvas(
                        |_, _, _| (),
                        move |bounds, (), window, cx| {
                            if pane_focused {
                                window.handle_input(
                                    &paint_input_focus,
                                    gpui::ElementInputHandler::new(bounds, paint_input_entity.clone()),
                                    cx,
                                );
                            }
                            paint_terminal_grid(&paint_rows, bounds, &paint_config, window, cx);
                        },
                    ).absolute().top(px(6.0)).left(px(10.0)).right(px(10.0)).bottom(px(6.0)));
                    for (row_idx, _) in grid_rows.iter().enumerate() {
                        let plain_line = plain_rows.get(row_idx).cloned().unwrap_or_default();
                        let plain_for_click = plain_line.clone();
                        let is_error_row = !alt_bg
                            && (plain_line.contains("error[")
                                || plain_line.contains("ERROR")
                                || plain_line.contains("panicked at")
                                || plain_line.contains("Traceback"));
                        let tb_down = term_bounds.clone();
                        let tb_move = term_bounds.clone();

                        let mut line_div = h_flex()
                            .relative()
                            .flex_shrink_0()
                            .w_full()
                            .h(px(row_h))
                            .items_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                {
                                    cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                                        this.input_target = InputTarget::TerminalInput;
                                        if this.terminal_split_focused != is_split { this.clear_terminal_overlays(); }
                                        this.terminal_split_focused = is_split;
                                        let (_, col) = crate::workspace_ui_helpers::terminal_point_to_cell(
                                            ev.position,
                                            tb_down.get(),
                                            pane_left_est,
                                            0.0,
                                            10.0,
                                            6.0,
                                            char_w,
                                            row_h,
                                            grid_rows_len,
                                            term_cols.max(1),
                                        );
                                        let sgr_mouse_active = if is_split {
                                            this.split_interactive_pty.as_ref()
                                        } else {
                                            this.interactive_pty.as_ref()
                                        }.is_some_and(|pty| pty.sgr_mouse_active());
                                        if alt_bg && sgr_mouse_active && !ev.modifiers.shift {
                                            // SGR 1006 Mouse Forwarding to TUI apps (vim, btop, lazygit, omp)
                                            // Hold Shift + drag to force local text selection inside TUI apps!
                                            let target_pty = if is_split {
                                                &mut this.split_interactive_pty
                                            } else {
                                                &mut this.interactive_pty
                                            };
                                            if let Some(pty) = target_pty {
                                                let down = crate::pty_terminal::encode_sgr_mouse(0, col + 1, row_idx + 1, true);
                                                let up = crate::pty_terminal::encode_sgr_mouse(0, col + 1, row_idx + 1, false);
                                                if let Err(error) = pty.write_input(&format!("{down}{up}")) { this.settings_status_toast = format!("Terminal input failed: {error}"); }
                                            }
                                            cx.notify();
                                            return;
                                        }
                                        if ev.modifiers.shift && !alt_bg {
                                            this.terminal_sel_is_split = is_split;
                                            if this.terminal_sel_anchor.is_none() {
                                                this.terminal_sel_anchor = Some((row_idx, col));
                                            }
                                            this.terminal_sel_end = Some((row_idx, col));
                                            this.terminal_sel_dragging = false;
                                            cx.notify();
                                            return;
                                        }
                                        if ev.modifiers.control && !alt_bg {
                                            let pty = if is_split { &this.split_interactive_pty } else { &this.interactive_pty };
                                            if let Some(target) = pty.as_ref().and_then(|p| p.link_at(row_idx, col, &plain_for_click)) {
                                                cx.stop_propagation();
                                                this.follow_terminal_link(is_split, target, cx);
                                                cx.notify();
                                                return;
                                            }
                                        }
                                        this.terminal_sel_is_split = is_split;
                                        if ev.click_count == 2 {
                                            let (wlo, whi) = crate::pty_terminal::select_word_bounds(&plain_for_click, col);
                                            this.terminal_sel_anchor = Some((row_idx, wlo));
                                            this.terminal_sel_end = Some((row_idx, whi));
                                            this.terminal_sel_dragging = false;
                                            if this.settings.terminal_copy_on_select {
                                                let pty_ref = if is_split {
                                                    this.split_interactive_pty.as_ref()
                                                } else {
                                                    this.interactive_pty.as_ref()
                                                };
                                                if let Some(pty) = pty_ref {
                                                    let rows = pty.plain_rows();
                                                    let txt = crate::pty_terminal::extract_char_selection(
                                                        &rows,
                                                        (row_idx, wlo),
                                                        (row_idx, whi),
                                                    );
                                                    if !txt.trim().is_empty() {
                                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(txt));
                                                    }
                                                }
                                            }
                                        } else if ev.click_count >= 3 {
                                            let end_c = plain_for_click.chars().count().saturating_sub(1);
                                            this.terminal_sel_anchor = Some((row_idx, 0));
                                            this.terminal_sel_end = Some((row_idx, end_c));
                                            this.terminal_sel_dragging = false;
                                            if this.settings.terminal_copy_on_select && !plain_for_click.trim().is_empty() {
                                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                                    plain_for_click.trim_end().to_string(),
                                                ));
                                            }
                                        } else {
                                            this.terminal_sel_anchor = Some((row_idx, col));
                                            this.terminal_sel_end = Some((row_idx, col));
                                            this.terminal_sel_dragging = true;
                                        }
                                        cx.notify();
                                    })
                                },
                            )
                            .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, cx| {
                                if this.terminal_sel_dragging && this.terminal_sel_is_split == is_split {
                                    if ev.pressed_button != Some(MouseButton::Left) {
                                        this.terminal_sel_dragging = false;
                                        cx.notify();
                                        return;
                                    }
                                    let (_, col) = crate::workspace_ui_helpers::terminal_point_to_cell(
                                        ev.position,
                                        tb_move.get(),
                                        pane_left_est,
                                        0.0,
                                        10.0,
                                        6.0,
                                        char_w,
                                        row_h,
                                        grid_rows_len,
                                        term_cols.max(1),
                                    );
                                    if this.terminal_sel_end != Some((row_idx, col)) {
                                        this.terminal_sel_end = Some((row_idx, col));
                                        cx.notify();
                                    }
                                }
                            }))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    if this.terminal_sel_dragging {
                                        this.terminal_sel_dragging = false;
                                        if this.settings.terminal_copy_on_select {
                                            if let (Some(a), Some(b)) =
                                                (this.terminal_sel_anchor, this.terminal_sel_end)
                                            {
                                                if a != b {
                                                    let pty_ref = if is_split {
                                                        this.split_interactive_pty.as_ref()
                                                    } else {
                                                        this.interactive_pty.as_ref()
                                                    };
                                                    if let Some(pty) = pty_ref {
                                                        let rows = pty.plain_rows();
                                                        let txt =
                                                            crate::pty_terminal::extract_char_selection(
                                                                &rows, a, b,
                                                            );
                                                        if !txt.trim().is_empty() {
                                                            cx.write_to_clipboard(
                                                                gpui::ClipboardItem::new_string(txt),
                                                            );
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        cx.notify();
                                    }
                                }),
                            );
                            if is_error_row {
                                let err_ctx = plain_line.clone();
                                line_div = line_div.child(
                                    div()
                                        .ml(px(4.0))
                                        .px(px(5.0))
                                        .rounded(px(3.0))
                                        .bg(palette.subtle_bg)
                                        .border_1()
                                        .border_color(palette.primary)
                                        .cursor_pointer()
                                        .text_size(px(9.5))
                                        .text_color(palette.primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.docks.right_visible = true;
                                                this.current_thread_mut().draft_input = format!(
                                                    "Fix this terminal error (@terminal):\n{err_ctx}"
                                                );
                                                this.input_target = InputTarget::AiComposer;
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Fix with AI")),
                                );
                            }
                        pane = pane.child(line_div);
                    }
                    if searching {
                        let hit_total = ws.terminal_matches.len();
                        let hit_lbl = if hit_total == 0 {
                            "0/0".to_string()
                        } else {
                            format!("{}/{hit_total}", (ws.terminal_search_match_idx % hit_total) + 1)
                        };
                        pane = pane.child(
                            h_flex()
                                .absolute()
                                .right(px(12.0))
                                .top(px(6.0))
                                .px(px(8.0))
                                .py(px(4.0))
                                .gap(px(5.0))
                                .rounded(px(6.0))
                                .bg(t.bg_popover)
                                .border_1()
                                .border_color(t.border_subtle)
                                .items_center()
                                .child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("Find:")))
                                .child(
                                    div()
                                        .min_w(px(80.0)).max_w(px(190.0)).overflow_hidden().whitespace_nowrap()
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .child(if ws.terminal_search_query.is_empty() {
                                            "type to search...".to_string()
                                        } else {
                                            ws.terminal_search_query.clone()
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.accent_secondary)
                                        .child(hit_lbl),
                                )
                                .child(
                                    div()
                                        .px(px(4.0))
                                        .rounded(px(3.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.08 }))
                                        .text_size(px(9.5))
                                        .text_color(t.text_muted)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.select_terminal_match(-1);
                                                cx.notify();
                                            }),
                                        )
                                        .child("▲"),
                                )
                                .child(
                                    div()
                                        .px(px(4.0))
                                        .rounded(px(3.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.08 }))
                                        .text_size(px(9.5))
                                        .text_color(t.text_muted)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.select_terminal_match(1);
                                                cx.notify();
                                            }),
                                        )
                                        .child("▼"),
                                )
                                .child(
                                    div()
                                        .px(px(4.0))
                                        .cursor_pointer()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.clear_terminal_overlays();
                                                cx.notify();
                                            }),
                                        )
                                        .child("×"),
                                ),
                        );
                    }
                    if let Some(osc_badge) = pty.osc_title.as_deref().or(pty.osc_cwd.as_deref()) {
                        pane = pane.child(
                            div()
                                .absolute()
                                .right(px(12.0))
                                .top(px(if ws.terminal_search_open { 38.0 } else { 6.0 }))
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(Rgba { a: 0.78, ..t.bg_elevated })
                                .border_1()
                                .border_color(t.border_hairline)
                                .text_size(px(9.5))
                                .text_color(t.text_muted)
                                .child(osc_badge.chars().take(36).collect::<String>()),
                        );
                    }
                    if !alt_bg && pty.history_len() > 0 {
                        let (top, size) = crate::terminal_actions::thumb(term_rows_count, pty.history_len(), scrollback_lines);
                        let bounds = term_bounds.clone();
                        pane = pane.child(div().absolute().top_0().bottom_0().right_0().w(px(10.0))
                            .bg(Rgba { a: 0.35, ..t.bg_panel }).cursor_pointer().occlude()
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                                cx.stop_propagation();
                                let Some(b) = bounds.get() else { return };
                                let y = f32::from(ev.position.y);
                                let at = (y - f32::from(b.origin.y)) / f32::from(b.size.height).max(1.0);
                                let grab = if (top..=top+size).contains(&at) { at - top } else { size / 2.0 };
                                this.terminal_drag = Some((is_split, grab));
                                this.drag_terminal_scrollbar(is_split, y, grab);
                                cx.notify();
                            }))
                            .child(div().absolute().top(gpui::relative(top)).h(gpui::relative(size))
                                .left(px(2.0)).w(px(6.0)).rounded(px(3.0))
                                .bg(if scrollback_lines > 0 { palette.primary } else { t.text_muted })));
                    }
                    if !alt_bg && !searching {
                        if let Some((cmd, code)) = pty.command_status() {
                            let color = match code { Some(0) => t.accent_emerald, Some(_) => t.accent_danger, None => t.text_secondary };
                            let status = code.map_or_else(|| "Command".to_owned(), |n| format!("Exit {n}"));
                            let mut strip = h_flex().absolute().top(px(2.0)).left(px(4.0)).gap(px(6.0))
                                .bg(t.bg_panel).border_l_2().border_color(color).px(px(6.0)).text_size(px(11.0))
                                .text_color(color).child(status);
                            if scrollback_lines > 0 && !cmd.is_empty() {
                                strip = strip.child(div().text_color(t.text_primary).child(cmd.chars().take(64).collect::<String>()));
                            }
                            if let Some(fix) = code.filter(|n| *n != 0 && scrollback_lines == 0).and_then(|_| crate::terminal_actions::quick_fix(cmd)) {
                                strip = strip.child(div().cursor_pointer().text_color(palette.primary).child(format!("Insert {fix}"))
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.insert_terminal_suggestion(is_split, &fix);
                                        cx.notify();
                                    })));
                            }
                            if scrollback_lines > 0 || code.is_some_and(|n| n != 0) {
                                pane = pane.child(strip);
                            } else {
                                pane = pane.child(div().absolute().left(px(2.0)).top(px(6.0 + pty.cursor_position().0.saturating_sub(1) as f32 * row_h))
                                    .w(px(3.0)).h(px(row_h)).bg(color));
                            }
                        }
                        if pane_focused && !ws.terminal_suggestions.is_empty() {
                            let selected = ws.terminal_suggestion_idx;
                            let limit = (term_rows_count / 2).clamp(2, 6);
                            let start = (selected + 1).saturating_sub(limit);
                            let mut menu = v_flex().absolute().bottom(px(row_h + 8.0)).left(px(12.0))
                                .max_w(px(360.0)).bg(t.bg_popover).border_1().border_color(t.border_subtle).occlude();
                            for (i, item) in ws.terminal_suggestions.iter().enumerate().skip(start).take(limit) {
                                let text = item.clone();
                                menu = menu.child(div().px(px(8.0)).py(px(2.0)).cursor_pointer().whitespace_nowrap()
                                    .overflow_hidden().text_color(t.text_primary).bg(if selected == i { palette.subtle_bg } else { t.bg_popover })
                                    .hover(|s| s.bg(t.bg_elevated)).child(item.clone())
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.insert_terminal_suggestion(is_split, &text);
                                        cx.notify();
                                    })));
                            }
                            pane = pane.child(menu);
                        }
                    }
                    if ws.active_resize.is_some() {
                        let (cols, rows) = ws.compute_terminal_grid_size();
                        pane = pane.child(div().absolute().bottom(px(10.0)).right(px(16.0)).bg(t.bg_popover)
                            .text_color(t.text_primary).px(px(6.0)).child(format!("{cols} × {rows}")));
                    }
                    if scrollback_lines > 0 && !alt_bg {
                        pane = pane.child(
                            h_flex()
                                .absolute()
                                .right(px(12.0))
                                .bottom(px(8.0))
                                .px(px(9.0))
                                .py(px(3.0))
                                .gap(px(6.0))
                                .rounded(px(5.0))
                                .bg(t.bg_popover)
                                .border_1()
                                .border_color(Rgba {
                                    a: 0.55,
                                    ..palette.primary
                                })
                                .cursor_pointer()
                                .text_size(px(10.5))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        let target_pty = if is_split {
                                            &mut this.split_interactive_pty
                                        } else {
                                            &mut this.interactive_pty
                                        };
                                        if let Some(pty) = target_pty {
                                            pty.set_scrollback(0);
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(format!("Scrollback -{scrollback_lines} · Jump to live ↓")),
                        );
                    }
                } else {
                    pane = pane.child(
                        div()
                            .font_family(term_font.clone())
                            .text_size(px(term_sz))
                            .text_color(t.text_muted)
                            .child(i18n::tr("Click anywhere here to start interactive CLI shell (supports claude, omp, opencode, agy, codex, vim, git)...")),
                    );
                }
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .child(crate::workspace_ui_helpers::RecordedBounds::new(pane, term_bounds))
            };

            // Show only CLI agents discovered on this machine; the full inventory also lives in AI Agents settings.
            let cli_chip = |lbl: String, cmd: String, cx: &mut Context<NakrothRootWindow>| {
                div()
                    .px(px(7.0))
                    .py(px(1.5))
                    .rounded(px(4.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_hairline)
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary))
                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                    .text_size(px(10.5))
                    .text_color(t.text_secondary)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            if let Err(error) = this.launch_cli_in_terminal(&cmd) {
                                this.settings_status_toast = format!("CLI launch failed: {error}");
                            }
                            cx.notify();
                        }),
                    )
                    .child(lbl)
            };

            let installed_agents: Vec<_> = ws.synced_providers.iter()
                .filter(|entry| entry.installed && entry.binary_path.is_some())
                .collect();
            let mut quick_bar = h_flex()
                .min_h(px(24.0))
                .w_full()
                .px(px(8.0))
                .gap(px(5.0))
                .items_center()
                .flex_wrap()
                .border_b_1()
                .border_color(t.border_hairline)
                .child(div().text_size(px(10.0)).text_color(t.text_muted)
                    .child(format!("CLI ({} detected):", installed_agents.len())));
            for entry in installed_agents {
                let path = entry.binary_path.as_ref().unwrap();
                let raw_path = path.to_string_lossy();
                let command = match ws.terminal_shell_profile.as_str() {
                    "cmd" => format!("\"{}\"", raw_path.replace('"', "\"\"")),
                    "git-bash" => {
                        let unix_path = raw_path.replace('\\', "/");
                        let unix_path = if unix_path.as_bytes().get(1) == Some(&b':') {
                            format!("/{}{}", unix_path[..1].to_ascii_lowercase(), &unix_path[2..])
                        } else { unix_path };
                        format!("'{}'", unix_path.replace('\'', "'\\''"))
                    }
                    _ => format!("& '{}'", raw_path.replace('\'', "''")),
                };
                let command = if matches!(entry.kind, acp_client::AgentProviderKind::GitHubCopilotCli) {
                    format!("{command} copilot")
                } else { command };
                quick_bar = quick_bar.child(cli_chip(entry.display_name.clone(), command, cx));
            }
            let quick_bar = quick_bar
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(1.5))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_hairline)
                        .cursor_pointer()
                        .map(|d| {
                            if ws.dsh_tui_model_action_available() {
                                d.hover(|s| s.border_color(palette.primary))
                            } else {
                                d
                            }
                        })
                        .font_family(crate::resolved_mono_font("JetBrains Mono"))
                        .text_size(px(10.5))
                        .text_color(if ws.dsh_tui_model_action_available() {
                            t.text_secondary
                        } else {
                            t.text_muted
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.open_dsh_tui_model_picker();
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Choose model…")),
                )
                .child(
                    div()
                        .ml_auto()
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Ctrl+F Find · Ctrl+Space Suggest · Ctrl+click Open")),
                );

            let primary_pane = render_pty_surface(ws.interactive_pty.as_ref(), primary_focused, false, cx);

            // Edge-to-edge Windows Terminal / PowerShell 7 wallpaper surface behind the entire terminal pane
            // (zero seams, zero padding gaps, uniform translucent dark glass scrim for crisp text legibility!)
            let mut panes_stage = h_flex()
                .relative()
                .flex_1()
                .size_full()
                .min_h_0()
                .overflow_hidden()
                .bg(custom_term_bg);
            if let Some(ref wp) = term_wallpaper {
                let scrim_alpha = (1.0 - term_wallpaper_opacity).clamp(0.18, 0.92);
                let fit = if term_wallpaper_is_contain {
                    gpui::ObjectFit::Contain
                } else {
                    gpui::ObjectFit::Cover
                };
                panes_stage = panes_stage
                    .child(
                        gpui::img(wp.clone())
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .object_fit(fit),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .bg(Rgba { a: scrim_alpha, ..custom_term_bg }),
                    );
            }
            panes_stage = panes_stage.child(primary_pane);
            if split_active {
                let split_pane = render_pty_surface(ws.split_interactive_pty.as_ref(), split_focused, true, cx)
                    .border_l_1()
                    .border_color(t.border_hairline);
                panes_stage = panes_stage.child(split_pane);
            }

            // VS Code-style Right Multi-Tab Terminal Sidebar:
            // Auto-hidden when only 1 shell tab is open (zero wasted space!), auto-appears on 2+ tabs or manual toggle.
            let mut inner_panes = h_flex()
                .flex_1()
                .size_full()
                .min_h_0()
                .child(panes_stage);

            if show_shells_rail {
                let mut term_tabs_rail = v_flex()
                    .id("vscode-term-tabs-rail")
                    .w(px(148.0))
                    .h_full()
                    .min_h_0()
                    .flex_shrink_0()
                    .overflow_y_scroll()
                    .bg(t.bg_panel)
                    .border_l_1()
                    .border_color(t.border_hairline)
                    .p(px(5.0))
                    .gap(px(2.0))
                    .child(
                        h_flex()
                            .w_full()
                            .px(px(6.0))
                            .py(px(3.0))
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(t.text_muted)
                                    .child(format!("TERMINALS ({})", ws.terminal_tabs.len().max(1))),
                            )
                            .child(
                                div()
                                    .px(px(4.0))
                                    .rounded(px(3.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(t.bg_elevated))
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            let prof = this.terminal_shell_profile.clone();
                                            this.add_terminal_tab(&prof);
                                            this.sync_terminal_pty_sizes();
                                            cx.notify();
                                        }),
                                    )
                                    .child("+"),
                            ),
                    );
                for (tidx, ttab) in ws.terminal_tabs.iter().enumerate() {
                    let is_cur = tidx == ws.active_terminal_tab_idx;
                    term_tabs_rail = term_tabs_rail.child(
                        h_flex()
                            .w_full()
                            .h(px(24.0))
                            .px(px(7.0))
                            .gap(px(6.0))
                            .rounded(px(5.0))
                            .bg(if is_cur { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                            .justify_between()
                            .items_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.switch_terminal_tab(tidx);
                                    cx.notify();
                                }),
                            )
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(5.0))
                                    .items_center()
                                    .child(
                                        svg()
                                            .path("fluxicon/square-terminal.svg")
                                            .size(px(11.0))
                                            .flex_shrink_0()
                                            .text_color(if is_cur { palette.primary } else { t.text_muted }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(11.0))
                                            .text_color(if is_cur { t.text_primary } else { t.text_secondary })
                                            .child(ttab.title.clone()),
                                    ),
                            )
                            .when(ws.terminal_tabs.len() > 1, |el| {
                                el.child(
                                    div()
                                        .px(px(3.0))
                                        .rounded(px(3.0))
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .hover(|s| s.text_color(t.accent_danger))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.close_terminal_tab(tidx);
                                                this.sync_terminal_pty_sizes();
                                                cx.notify();
                                            }),
                                        )
                                        .child("×"),
                                )
                            }),
                    );
                }
                inner_panes = inner_panes.child(term_tabs_rail);
            }

            v_flex()
                .flex_1()
                .size_full()
                .min_h_0()
                .child(quick_bar)
                .child(inner_panes)
        }
        BottomPanelTab::DebugConsole => {
            let mut col = v_flex().flex_1().p(px(10.0)).gap(px(5.0)).overflow_hidden();
            let all_dbg = ws.debug_console_lines.join("\n");
            col = col.child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(div().text_size(px(11.5)).text_color(t.text_muted).child(format!("{} ({})", i18n::t("panel.debug_console"), ws.debug_console_lines.len())))
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .child(
                                h_flex()
                                    .px(px(8.0))
                                    .h(px(21.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(t.text_primary))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(all_dbg.clone()));
                                            this.settings_status_toast = "Copied Debug Console output".into();
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Copy All")),
                            )
                            .child(
                                h_flex()
                                    .px(px(8.0))
                                    .h(px(21.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(t.accent_danger))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.debug_console_lines.clear();
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Clear")),
                            ),
                    ),
            );
            let mut dbg_scroll = v_flex()
                .id("bottom-debug-console-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .gap(px(3.0))
                .overflow_y_scroll();
            if ws.debug_console_lines.is_empty() {
                dbg_scroll = dbg_scroll.child(div().text_size(px(12.0)).text_color(t.text_muted).child("Debug Console cleared."));
            } else {
                for line in &ws.debug_console_lines {
                    dbg_scroll = dbg_scroll.child(
                        div()
                            .font_family(crate::resolved_mono_font(&ws.settings.terminal_font_family))
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .child(line.clone()),
                    );
                }
            }
            col.child(v_flex().flex_1().min_h_0().w_full().overflow_hidden().child(dbg_scroll))
        }
        BottomPanelTab::Comments => {
            let mut col = v_flex().flex_1().p(px(10.0)).gap(px(6.0)).overflow_hidden();
            col = col.child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(div().text_size(px(11.5)).text_color(t.text_muted).child(format!("{} ({})", i18n::t("panel.comments"), ws.comments_notes.len())))
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .child(
                                h_flex()
                                    .px(px(8.0))
                                    .h(px(21.0))
                                    .rounded(px(4.0))
                                    .bg(palette.subtle_bg)
                                    .border_1()
                                    .border_color(palette.primary)
                                    .text_size(px(10.5))
                                    .text_color(t.text_primary)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            let loc = this
                                                .active_tab_idx
                                                .and_then(|i| this.open_tabs.get(i))
                                                .map(|tb| {
                                                    let rel = tb
                                                        .path
                                                        .strip_prefix(&this.project_path)
                                                        .unwrap_or(&tb.path)
                                                        .display()
                                                        .to_string();
                                                    format!("{rel}:{}", this.status.cursor_line)
                                                })
                                                .unwrap_or_else(|| format!("workspace:{}", this.comments_notes.len() + 1));
                                            this.comments_notes.push((loc.clone(), "Review checkpoint pinned from active cursor".into()));
                                            this.settings_status_toast = format!("Added review note at {loc}");
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("+ Add Note")),
                            )
                            .when(!ws.comments_notes.is_empty(), |el| {
                                el.child(
                                    h_flex()
                                        .px(px(8.0))
                                        .h(px(21.0))
                                        .rounded(px(4.0))
                                        .bg(t.bg_elevated)
                                        .text_size(px(10.5))
                                        .text_color(t.text_secondary)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(t.accent_danger))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.comments_notes.clear();
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Clear")),
                                )
                            }),
                    ),
            );
            if ws.comments_notes.is_empty() {
                col = col.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("No review comments in this workspace yet.")),
                );
            } else {
                for (cidx, (loc, msg)) in ws.comments_notes.iter().enumerate().take(12) {
                    let loc_jump = loc.clone();
                    col = col.child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .px(px(6.0))
                            .py(px(3.0))
                            .rounded(px(4.0))
                            .hover(|s| s.bg(t.bg_elevated))
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            if let Some((file_part, line_part)) = loc_jump.rsplit_once(':') {
                                                let cand = std::path::PathBuf::from(&this.project_path).join(file_part);
                                                if cand.is_file() {
                                                    let ln = line_part.parse::<usize>().ok();
                                                    this.mode = theme_core::WorkspaceMode::Editor;
                                                    this.open_path_in_editor(cand, ln);
                                                    cx.notify();
                                                }
                                            }
                                        }),
                                    )
                                    .child(div().text_size(px(11.5)).text_color(palette.primary).child(loc.clone()))
                                    .child(div().text_size(px(12.0)).text_color(t.text_primary).child(msg.clone())),
                            )
                            .child(
                                div()
                                    .px(px(5.0))
                                    .cursor_pointer()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .hover(|s| s.text_color(t.accent_danger))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            if cidx < this.comments_notes.len() {
                                                this.comments_notes.remove(cidx);
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .child("×"),
                            ),
                    );
                }
            }
            col
        }
        BottomPanelTab::Problems => {
            let mut prob_scroll = v_flex()
                .id("bottom-problems-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .p(px(10.0))
                .gap(px(4.0))
                .overflow_y_scroll();
            if ws.problems.is_empty() {
                prob_scroll = prob_scroll.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.accent_emerald)
                        .child(i18n::tr("✓ 0 problems detected in workspace.")),
                );
            } else {
                for p in ws.problems.iter().take(150) {
                    let path_c = std::path::PathBuf::from(&ws.project_path).join(&p.file);
                    let ln = p.line;
                    prob_scroll = prob_scroll.child(
                        h_flex()
                            .gap(px(8.0))
                            .flex_shrink_0()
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
                                    .text_size(px(12.0))
                                    .text_color(t.accent_danger)
                                    .child(format!("{}:{}", p.file.display(), p.line)),
                            )
                            .child(div().text_size(px(12.0)).text_color(t.text_primary).child(p.message.clone())),
                    );
                }
            }
            v_flex().flex_1().min_h_0().w_full().overflow_hidden().child(prob_scroll)
        }
        BottomPanelTab::Output => {
            let mut col = v_flex().flex_1().min_h_0().p(px(10.0)).gap(px(5.0)).overflow_hidden();
            let active_ch = if ws.output_selected_channel.trim().is_empty() {
                "Nakroth".to_string()
            } else {
                ws.output_selected_channel.clone()
            };
            let lines = ws.output_channels.lines(&active_ch);
            let all_out = lines.join("\n");
            let clear_ch = active_ch.clone();
            let mut channels = vec!["Nakroth".to_string(), "LSP".to_string(), "Extensions".to_string(), "BYOK Tool".to_string()];
            for name in ws.output_channels.channel_names() {
                if !channels.iter().any(|known| known.eq_ignore_ascii_case(name)) {
                    channels.push(name.to_string());
                }
            }
            let mut ch_pills = h_flex().gap(px(4.0)).items_center().flex_wrap();
            for ch_name in channels {
                let is_sel = active_ch.eq_ignore_ascii_case(&ch_name);
                let ch_c = ch_name.to_string();
                ch_pills = ch_pills.child(
                    div()
                        .px(px(7.0))
                        .h(px(20.0))
                        .rounded(px(4.0))
                        .bg(if is_sel { palette.subtle_bg } else { t.bg_elevated })
                        .border_1()
                        .border_color(if is_sel { palette.primary } else { t.border_hairline })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(10.0))
                        .text_color(if is_sel { palette.primary } else { t.text_muted })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.output_selected_channel = ch_c.clone();
                                cx.notify();
                            }),
                        )
                        .child(ch_name),
                );
            }
            col = col.child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(ch_pills)
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .child(format!("({})", lines.len())),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .child(
                                h_flex()
                                    .px(px(8.0))
                                    .h(px(21.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(t.text_primary))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(all_out.clone()));
                                            this.settings_status_toast = format!("Copied {} log", active_ch);
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Copy All")),
                            )
                            .child(
                                h_flex()
                                    .px(px(8.0))
                                    .h(px(21.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(t.accent_danger))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            this.output_channels.clear(&clear_ch);
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Clear")),
                            ),
                    ),
            );
            let mut out_scroll = v_flex()
                .id("bottom-output-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .gap(px(2.0))
                .overflow_y_scroll();
            for l in lines {
                out_scroll = out_scroll.child(
                    div()
                        .font_family(crate::resolved_mono_font(&ws.settings.terminal_font_family))
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child(l.clone()),
                );
            }
            col.child(v_flex().flex_1().min_h_0().w_full().overflow_hidden().child(out_scroll))
        }
        BottomPanelTab::Ports => {
            let mut col = v_flex()
                .id("bottom-ports-scroll")
                .flex_1()
                .min_h_0()
                .p(px(10.0))
                .pb(px(18.0))
                .gap(px(4.0))
                .overflow_y_scroll();
            col = col.child(
                h_flex()
                    .justify_between()
                    .child(div().text_size(px(12.0)).text_color(t.text_secondary).child(i18n::tr("Local TCP Listening Ports")))
                    .child(
                        h_flex()
                            .px(px(8.0))
                            .h(px(22.0))
                            .rounded(px(4.0))
                            .bg(t.bg_elevated)
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.listening_ports = crate::ports::scan_local_listening_ports();
                                    this.settings_status_toast = format!("Found {} listening local ports", this.listening_ports.len());
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Refresh")),
                    ),
            );
            for lp in ws.listening_ports.iter() {
                let open_url = lp.preview_url.clone();
                let copy_url = lp.preview_url.clone();
                col = col.child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .px(px(6.0))
                        .py(px(2.5))
                        .rounded(px(4.0))
                        .hover(|s| s.bg(t.bg_elevated))
                        .child(
                            h_flex()
                                .gap(px(14.0))
                                .items_center()
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        crate::v113_features::open_url_external(&open_url);
                                        this.settings_status_toast = format!("Opened {open_url}");
                                        cx.notify();
                                    }),
                                )
                                .child(div().text_size(px(12.0)).text_color(t.accent_emerald).child(format!(":{}", lp.port)))
                                .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(format!("PID {}", lp.pid)))
                                .child(div().text_size(px(11.5)).text_color(t.text_muted).child(lp.preview_url.clone())),
                        )
                        .child(
                            h_flex()
                                .gap(px(5.0))
                                .child(
                                    div()
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .cursor_pointer()
                                        .text_size(px(10.0))
                                        .text_color(t.text_secondary)
                                        .hover(|s| s.text_color(t.text_primary))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy_url.clone()));
                                                this.settings_status_toast = format!("Copied {copy_url}");
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Copy")),
                                ),
                        ),
                );
            }
            div().flex_1().min_h_0().flex().flex_col().child(col)
        }
    };

    let right_docked = ws.settings.terminal_position.eq_ignore_ascii_case("right");
    let mut panel = v_flex()
        .relative()
        .bg(t.bg_panel)
        .border_t_1()
        .border_color(t.border_hairline)
        .when(!right_docked, |el| el.w_full())
        .child(header)
        .child(body);
    panel = if ws.terminal_maximized {
        panel.flex_1().h_full().min_h_0()
    } else if right_docked {
        panel.w(px(ws.docks.bottom_height * ws.bottom_slide.progress)).h_full().min_w_0().overflow_hidden()
    } else {
        panel.h(px(ws.docks.bottom_height * ws.bottom_slide.progress)).min_h_0().overflow_hidden()
    };

    if ws.terminal_profile_menu_open {
        let mut menu = v_flex()
            .absolute()
            .top(px(34.0))
            .right(px(124.0))
            .w(px(188.0))
            .p(px(4.0))
            .rounded(px(6.0))
            .bg(t.bg_popover)
            .border_1()
            .border_color(t.border_subtle)
            .gap(px(2.0))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_ev, _win, cx| cx.stop_propagation());
        let has_pwsh7 = crate::pty_terminal::resolve_pwsh_path().is_some();
        for (prof, lbl) in [
            ("pwsh", if has_pwsh7 { "PowerShell 7 (pwsh)" } else { "PowerShell 7 (auto)" }),
            ("powershell", "Windows PowerShell"),
            ("cmd", "Command Prompt"),
            ("git-bash", "Git Bash"),
            ("wsl", "WSL (Linux)"),
        ] {
            let active = ws.terminal_shell_profile == prof;
            menu = menu.child(
                h_flex()
                    .h(px(26.0))
                    .px(px(8.0))
                    .rounded(px(4.0))
                    .gap(px(6.0))
                    .items_center()
                    .cursor_pointer()
                    .bg(if active { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_popover } })
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.terminal_shell_profile = prof.to_string();
                            this.terminal_profile_menu_open = false;
                            this.docks.active_bottom_tab = BottomPanelTab::Terminal;
                            this.add_terminal_tab(prof);
                            this.sync_terminal_pty_sizes();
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
                    .child(div().text_size(px(11.5)).text_color(t.text_primary).child(lbl)),
            );
        }
        panel = panel.child(menu);
    }

    panel
}

fn resolve_terminal_bg_tint(preset: &str, theme_void: Rgba) -> Rgba {
    match preset.trim().to_ascii_lowercase().as_str() {
        "" | "default" | "theme" => Rgba { a: 1.0, ..theme_void },
        "obsidian" => gpui::rgba(0x09090cff),
        "midnight" => gpui::rgba(0x0a0d14ff),
        "slate" => gpui::rgba(0x111318ff),
        "matrix" => gpui::rgba(0x06100aff),
        "crimson" => gpui::rgba(0x14090cff),
        hex if hex.starts_with('#') && hex.len() == 7 => {
            if let Ok(rgb) = u32::from_str_radix(&hex[1..], 16) {
                gpui::rgba((rgb << 8) | 0xff)
            } else {
                Rgba { a: 1.0, ..theme_void }
            }
        }
        _ => Rgba { a: 1.0, ..theme_void },
    }
}

/// Level 3 Lazy Edge WebView2 Control Tab:
/// Manages the local loopback HTTP + `acquireVsCodeApi()` bidirectional bridge for a `.vsix` Webview
/// with zero RAM overhead when stopped.
pub fn render_extension_webview_viewer(
    ws: &NakrothRootWindow,
    panel_id: &str,
    title: &str,
    url: &str,
    html_preview: &str,
    edge_launched: bool,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let _ = (title, edge_launched);
    let panel_id = panel_id.to_owned();
    let url = url.to_owned();
    let content = div().flex().flex_col().flex_1().size_full().min_w_0().min_h_0().overflow_hidden().bg(t.bg_editor);
    #[cfg(windows)]
    if let Some(panel) = ws.embedded_panels.get(&panel_id) {
        if ws.embedded_panel_obscured() { return content; }
        if let Some(message) = panel.error.borrow().as_ref() {
            let id = panel_id.clone();
            return content.p(px(18.0)).flex().flex_col().items_start().gap(px(12.)).text_color(t.text_primary)
                .child(format!("{title} · {message}"))
                .child(div().px(px(12.)).py(px(6.)).rounded(px(4.)).cursor_pointer().bg(t.bg_elevated)
                    .child(i18n::tr("Retry"))
                    .on_mouse_down(MouseButton::Left,cx.listener(move|ws,_,_,cx|{
                        cx.stop_propagation();ws.retry_extension_view(&id);cx.notify();
                    })));
        }
        if html_preview.trim().is_empty() {
            panel.hide();
            return content.p(px(16.0)).text_color(t.text_secondary).child(format!("Waiting for {title} to provide its view…"));
        }
        let content = content.relative().when(!panel.is_ready(), |v|v.child(div().absolute().top(px(12.)).left(px(16.))
            .text_color(t.text_secondary).child(format!("Loading {title}…"))));
        let panel = std::rc::Rc::clone(panel);
        return content.child(gpui::canvas(|_, _, _| (), move |bounds, (), window, _cx| {
            panel.place(window, bounds, &url);
        }).absolute().inset_0().size_full());
    }
    let id = panel_id.clone();
    content.p(px(16.0)).text_color(t.text_primary).child(
        h_flex().gap(px(12.0)).child(div().cursor_pointer().on_mouse_down(MouseButton::Left,
            cx.listener(move |this, _, _, _| this.open_external_url(&url))).child(i18n::tr("Open in browser")))
            .child(div().cursor_pointer().on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                this.stop_extension_webview(&id);
                cx.notify();
            })).child(i18n::tr("Close View")))
    )
}

#[inline]
fn terminal_char_display_width(ch: char) -> usize {
    let cp = ch as u32;
    if ch.is_control() || (0x0300..=0x036F).contains(&cp) || (0xFE00..=0xFE0F).contains(&cp) {
        return 0;
    }
    if (0x1100..=0x115F).contains(&cp)
        || (0x2E80..=0xA4CF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE10..=0xFE6F).contains(&cp)
        || (0xFF00..=0xFF60).contains(&cp)
        || (0x1F300..=0x1FAFF).contains(&cp)
    {
        return 2;
    }
    1
}

fn terminal_geometry(ch: char) -> bool {
    matches!(ch, '▀'..='▟' | '─' | '│' | '┌' | '┐' | '└' | '┘' | '├' | '┤' | '┬' | '┴' | '┼' | '╭' | '╮' | '╰' | '╯')
}

struct TerminalPaintConfig {
    cell_width: f32,
    line_height: f32,
    font_size: f32,
    foreground: Rgba,
    background: Rgba,
    cursor: Rgba,
    cursor_outline: Rgba,
    cursor_style: String,
    focused: bool,
    wallpaper: bool,
    alternate_screen: bool,
    search_hits: std::collections::HashSet<usize>,
    active_search_row: Option<usize>,
    selection: Option<((usize, usize), (usize, usize))>,
    search_color: Rgba,
    active_color: Rgba,
    preedit: String,
    preedit_cursor: (usize, usize),
}

fn terminal_cell_bounds(
    (origin_x, origin_y): (f32, f32),
    (cell_width, line_height): (f32, f32),
    col: usize,
    row: usize,
    columns: usize,
    lines: usize,
    scale: f32,
) -> [i32; 4] {
    [
        terminal_edge(origin_x, col, cell_width, scale),
        terminal_edge(origin_y, row, line_height, scale),
        terminal_edge(origin_x, col + columns, cell_width, scale),
        terminal_edge(origin_y, row + lines, line_height, scale),
    ]
}

fn paint_terminal_grid(
    rows: &[crate::pty_terminal::TerminalStyledRow],
    bounds: gpui::Bounds<gpui::Pixels>,
    config: &TerminalPaintConfig,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    let scale = window.scale_factor();
    let origin = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let cell = (config.cell_width, config.line_height);
    let rgb = |(r, g, b): (u8, u8, u8)| Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    };
    let font = window.text_style().font();
    for (row, line) in rows.iter().enumerate() {
        let mut column = 0usize;
        for span in &line.spans {
            let width = span.col_count as usize;
            if width == 0 { continue; }
            let rect = terminal_cell_bounds(origin, cell, column, row, width, 1, scale);
            let background = if span.inverse {
                Some(span.fg_rgb.map(rgb).unwrap_or(config.foreground))
            } else {
                span.bg_rgb.and_then(|color| {
                    if config.wallpaper {
                        let cutoff = if config.alternate_screen { (14, 14, 16) } else { (26, 26, 29) };
                        if color.0 <= cutoff.0 && color.1 <= cutoff.1 && color.2 <= cutoff.2 {
                            return None;
                        }
                    }
                    Some(rgb(color))
                })
            };
            if let Some(background) = background {
                paint_terminal_rect(window, scale, rect, background);
            }
            column += width;
        }
    }
    for (row, line) in rows.iter().enumerate() {
        let columns = line.spans.iter().map(|s| s.col_count as usize).sum::<usize>().max(1);
        let selection = config.selection.and_then(|((r0, c0), (r1, c1))| {
            if row < r0 || row > r1 { return None; }
            let lo = if row == r0 { c0 } else { 0 };
            let hi = if row == r1 { c1.min(columns) } else { columns };
            Some((lo, hi.max(lo)))
        });
        let highlight = if let Some((lo, hi)) = selection {
            Some((lo, hi - lo + 1, Rgba { a: 0.28, ..config.active_color }))
        } else if config.active_search_row == Some(row) {
            Some((0, columns, Rgba { a: 0.36, ..config.active_color }))
        } else if config.search_hits.contains(&row) {
            Some((0, columns, Rgba { a: 0.18, ..config.search_color }))
        } else { None };
        if let Some((lo, width, color)) = highlight {
            paint_terminal_rect(window, scale, terminal_cell_bounds(origin, cell, lo, row, width, 1, scale), color);
        }
    }
    for (row, line) in rows.iter().enumerate() {
        let mut column = 0usize;
        for span in &line.spans {
            let width = span.col_count as usize;
            if width == 0 { continue; }
            let rect = terminal_cell_bounds(origin, cell, column, row, width, 1, scale);
            let block_cursor = span.is_cursor && config.focused && !matches!(config.cursor_style.as_str(), "bar" | "line" | "underline");
            if block_cursor { paint_terminal_rect(window, scale, rect, config.cursor); }
            let mut foreground = if block_cursor {
                config.background
            } else if span.inverse {
                span.bg_rgb.map(rgb).unwrap_or(config.background)
            } else {
                span.fg_rgb.map(rgb).unwrap_or(config.foreground)
            };
            if span.dim { foreground.a *= 0.58; }
            let mut text_font = font.clone();
            if span.bold { text_font.weight = gpui::FontWeight::BOLD; }
            if span.italic { text_font.style = gpui::FontStyle::Italic; }
            let mut col = column;
            let mut glyph = String::new();
            let mut glyph_col = column;
            let mut glyph_width = 0usize;
            let flush_glyph = |glyph: &mut String, glyph_col: usize, glyph_width: usize, window: &mut gpui::Window, cx: &mut gpui::App| {
                if glyph_width == 0 || glyph.is_empty() {
                    glyph.clear();
                    return;
                }
                let text = std::mem::take(glyph);
                let char_rect = terminal_cell_bounds(origin, cell, glyph_col, row, glyph_width, 1, scale);
                if let Some(ch) = text.chars().next().filter(|_| text.chars().count() == 1) {
                    if terminal_geometry(ch) {
                        if matches!(ch, '╭' | '╮' | '╰' | '╯') {
                            paint_terminal_curve(window, scale, char_rect, ch, foreground);
                        } else {
                            terminal_glyph_rects(char_rect, ch, |rect, alpha| {
                                paint_terminal_rect(window, scale, rect, Rgba { a: foreground.a * alpha, ..foreground });
                            });
                        }
                        return;
                    }
                }
                if text.trim().is_empty() {
                    return;
                }
                let run = gpui::TextRun {
                    len: text.len(),
                    font: text_font.clone(),
                    color: foreground.into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = window.text_system().shape_line(
                    gpui::SharedString::from(text), px(config.font_size), &[run],
                    Some(px(config.cell_width * glyph_width as f32)),
                );
                let _ = shaped.paint(
                    gpui::point(px(char_rect[0] as f32 / scale), px(char_rect[1] as f32 / scale)),
                    px(config.line_height), window, cx,
                );
            };
            for ch in span.text.chars() {
                let char_width = terminal_char_display_width(ch);
                if char_width == 0 {
                    glyph.push(ch);
                    continue;
                }
                flush_glyph(&mut glyph, glyph_col, glyph_width, window, cx);
                glyph.push(ch);
                glyph_col = col;
                glyph_width = char_width;
                col += char_width;
            }
            flush_glyph(&mut glyph, glyph_col, glyph_width, window, cx);
            if span.underline {
                paint_terminal_rect(window, scale, [rect[0], rect[3] - 2, rect[2], rect[3] - 1], foreground);
            }
            if span.is_cursor && !block_cursor {
                let color = if config.focused { config.cursor } else { Rgba { a: 0.55, ..config.cursor_outline } };
                if !config.focused {
                    for edge in [[rect[0], rect[1], rect[2], rect[1] + 1], [rect[0], rect[3] - 1, rect[2], rect[3]], [rect[0], rect[1], rect[0] + 1, rect[3]], [rect[2] - 1, rect[1], rect[2], rect[3]]] {
                        paint_terminal_rect(window, scale, edge, color);
                    }
                } else if matches!(config.cursor_style.as_str(), "bar" | "line") {
                    paint_terminal_rect(window, scale, [rect[0], rect[1], rect[0] + 2, rect[3]], color);
                } else if config.cursor_style == "underline" {
                    paint_terminal_rect(window, scale, [rect[0], rect[3] - 2, rect[2], rect[3]], color);
                }
            }
            column += width;
        }
    }
    if config.focused && !config.preedit.is_empty() {
        let (row, col) = config.preedit_cursor;
        let width = config.preedit.chars().map(terminal_char_display_width).sum::<usize>().max(1);
        let rect = terminal_cell_bounds(origin, cell, col, row, width, 1, scale);
        paint_terminal_rect(window, scale, rect, Rgba { a: 0.22, ..config.cursor });
        paint_terminal_rect(window, scale, [rect[0], rect[3] - 2, rect[2], rect[3] - 1], config.cursor);
        let run = gpui::TextRun {
            len: config.preedit.len(),
            font,
            color: config.foreground.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = window.text_system().shape_line(
            gpui::SharedString::from(config.preedit.clone()),
            px(config.font_size),
            &[run],
            Some(px(config.cell_width * width as f32)),
        );
        let _ = shaped.paint(
            gpui::point(px(rect[0] as f32 / scale), px(rect[1] as f32 / scale)),
            px(config.line_height), window, cx,
        );
    }
}
fn terminal_edge(origin: f32, col: usize, step: f32, scale: f32) -> i32 {
    ((origin + col as f32 * step) * scale).round() as i32
}

fn paint_terminal_rect(window: &mut gpui::Window, scale: f32, [l,t,r,b]: [i32; 4], color: Rgba) {
    if l < r && t < b {
        let p = |n: i32| px(n as f32 / scale);
        window.paint_quad(gpui::fill(gpui::Bounds::new(gpui::point(p(l), p(t)), gpui::size(p(r-l), p(b-t))), color));
    }
}

fn terminal_glyph_rects([l,t,r,b]: [i32; 4], ch: char, mut rect: impl FnMut([i32; 4], f32)) {
    let x = |n: i32| l + ((r-l)*n + 4)/8;
    let y = |n: i32| t + ((b-t)*n + 4)/8;
    let (mx, my) = (x(4), y(4));
    match ch {
        '▀' => rect([l,t,r,my], 1.0),
        '▁'..='█' => rect([l,y('█' as i32 - ch as i32),r,b], 1.0),
        '▉'..='▏' => rect([l,t,x('▐' as i32 - ch as i32),b], 1.0),
        '▐' => rect([mx,t,r,b], 1.0),
        '░'..='▓' => rect([l,t,r,b], (ch as i32 - '▐' as i32) as f32 * 0.25),
        '▔' => rect([l,t,r,y(1)], 1.0),
        '▕' => rect([x(7),t,r,b], 1.0),
        '▖'..='▟' => {
            let mask = [4,8,1,13,9,7,11,2,6,14][ch as usize - '▖' as usize];
            for (bit, quadrant) in [(1,[l,t,mx,my]), (2,[mx,t,r,my]), (4,[l,my,mx,b]), (8,[mx,my,r,b])] {
                if mask & bit != 0 { rect(quadrant, 1.0); }
            }
        }
        _ => {
            let left = matches!(ch, '─' | '┐' | '┘' | '┤' | '┬' | '┴' | '┼');
            let right = matches!(ch, '─' | '┌' | '└' | '├' | '┬' | '┴' | '┼');
            let up = matches!(ch, '│' | '└' | '┘' | '├' | '┤' | '┴' | '┼');
            let down = matches!(ch, '│' | '┌' | '┐' | '├' | '┤' | '┬' | '┼');
            rect([if left { l } else { mx }, my, if right { r } else { mx+1 }, my+1], 1.0);
            if up { rect([mx,t,mx+1,my], 1.0); }
            if down { rect([mx,my+1,mx+1,b], 1.0); }
        }
    }
}

fn paint_terminal_curve(window: &mut gpui::Window, scale: f32, [l,t,r,b]: [i32; 4], ch: char, color: Rgba) {
    let mx = (l + (r-l+1)/2) as f32 + 0.5;
    let my = (t + (b-t+1)/2) as f32 + 0.5;
    let end_x = if matches!(ch, '╭' | '╰') { r } else { l } as f32;
    let end_y = if matches!(ch, '╭' | '╮') { b } else { t } as f32;
    let dx = end_x - mx;
    let dy = end_y - my;
    let radius = dx.abs().min(dy.abs());
    let p = |x, y| gpui::point(px(x / scale), px(y / scale));
    let mut path = gpui::PathBuilder::stroke(px(1.0 / scale));
    path.move_to(p(end_x, my));
    path.line_to(p(mx + dx.signum()*radius, my));
    path.curve_to(p(mx, my + dy.signum()*radius), p(mx, my));
    path.line_to(p(mx, end_y));
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

#[test]
fn fractional_dpi_block_scanlines_tile_without_gaps_or_overdraw() {
    let edge = |col| terminal_edge(13.25, col, 8.35, 1.25);
    let (top, bottom) = (terminal_edge(3.5, 0, 18.5, 1.25), terminal_edge(3.5, 1, 18.5, 1.25));
    let width = (edge(24)-edge(0)) as usize;
    for glyphs in ["█", "▀▄", "▌▐", "▚▞"] {
        let mut coverage = vec![0u8; width * (bottom-top) as usize];
        for col in 0..24 {
            for ch in glyphs.chars() {
                terminal_glyph_rects([edge(col),top,edge(col+1),bottom], ch, |[l,t,r,b], _| {
                    for y in t..b {
                        for x in l..r {
                            coverage[(y-top) as usize * width + (x-edge(0)) as usize] += 1;
                        }
                    }
                });
            }
        }
        assert!(coverage.iter().all(|&n| n == 1), "{glyphs}");
    }
}

#[test]
fn adjacent_terminal_grid_cells_share_device_pixel_edges() {
    let origin = (13.25, 3.5);
    let cell = (8.35, 18.5);
    let first = terminal_cell_bounds(origin, cell, 0, 0, 1, 1, 1.25);
    let next_row = terminal_cell_bounds(origin, cell, 0, 1, 1, 1, 1.25);
    let next_column = terminal_cell_bounds(origin, cell, 1, 0, 1, 1, 1.25);
    assert_eq!(first[3], next_row[1]);
    assert_eq!(first[2], next_column[0]);
}
