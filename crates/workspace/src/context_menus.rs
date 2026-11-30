use crate::{InputTarget, NakrothRootWindow};
use gpui::{div, prelude::*, px, ClipboardItem, Context, Div, MouseButton};
use std::path::PathBuf;
use ui::{h_flex, v_flex};

/// Universal right-click context menu state for Editor, Explorer, and Editor Tabs (Fase 56).
#[derive(Debug, Clone)]
pub enum ActiveContextMenu {
    Editor {
        x: f32,
        y: f32,
    },
    Explorer {
        x: f32,
        y: f32,
        path: PathBuf,
        is_dir: bool,
    },
    Tab {
        x: f32,
        y: f32,
        tab_idx: usize,
    },
}

pub fn render_context_menu_overlay(
    ws: &NakrothRootWindow,
    menu: &ActiveContextMenu,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let (raw_x, raw_y) = match menu {
        ActiveContextMenu::Editor { x, y }
        | ActiveContextMenu::Explorer { x, y, .. }
        | ActiveContextMenu::Tab { x, y, .. } => (*x, *y),
    };
    let pos_x = raw_x.clamp(8.0, 1080.0);
    let pos_y = raw_y.clamp(38.0, 560.0);

    let row_item = |label: &'static str, shortcut: &'static str, danger: bool, on_click: Box<dyn Fn(&mut NakrothRootWindow, &mut Context<NakrothRootWindow>)>| {
        h_flex()
            .h(px(26.0))
            .w_full()
            .px(px(10.0))
            .rounded(px(4.0))
            .justify_between()
            .items_center()
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_elevated))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    cx.stop_propagation();
                    this.active_context_menu = None;
                    on_click(this, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(if danger { t.accent_danger } else { t.text_primary })
                    .child(label),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(t.text_muted)
                    .child(shortcut),
            )
    };

    let mut card = v_flex()
        .absolute()
        .left(px(pos_x))
        .top(px(pos_y))
        .w(px(224.0))
        .p(px(5.0))
        .gap(px(2.0))
        .rounded(px(8.0))
        .bg(t.bg_popover)
        .border_1()
        .border_color(palette.primary)
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_this, _ev, _win, cx| {
                cx.stop_propagation();
            }),
        );

    match menu {
        ActiveContextMenu::Editor { .. } => {
            card = card
                .child(row_item(
                    "Cut",
                    "Ctrl+X",
                    false,
                    Box::new(|this, cx| {
                        if let Some(txt) = this.editor_copy_selection(true) {
                            cx.write_to_clipboard(ClipboardItem::new_string(txt));
                        }
                    }),
                ))
                .child(row_item(
                    "Copy",
                    "Ctrl+C",
                    false,
                    Box::new(|this, cx| {
                        if let Some(txt) = this.editor_copy_selection(false) {
                            cx.write_to_clipboard(ClipboardItem::new_string(txt));
                        }
                    }),
                ))
                .child(row_item(
                    "Paste",
                    "Ctrl+V",
                    false,
                    Box::new(|this, cx| {
                        if let Some(item) = cx.read_from_clipboard() {
                            if let Some(txt) = item.text() {
                                this.insert_text_in_active_editor(&txt);
                            }
                        }
                    }),
                ))
                .child(row_item(
                    "Select All",
                    "Ctrl+A",
                    false,
                    Box::new(|this, _cx| {
                        this.editor_select_all();
                    }),
                ))
                .child(div().my(px(2.0)).h(px(1.0)).w_full().bg(t.border_hairline))
                .child(row_item(
                    "Toggle Line Comment",
                    "Ctrl+/",
                    false,
                    Box::new(|this, _cx| {
                        this.toggle_active_editor_line_comment();
                    }),
                ))
                .child(row_item(
                    "Ask AI About Selection",
                    "AI",
                    false,
                    Box::new(|this, _cx| {
                        if let Some(sel) = this.editor_copy_selection(false) {
                            this.docks.right_visible = true;
                            this.input_target = InputTarget::AiComposer;
                            this.current_thread_mut().draft_input =
                                format!("Explain or improve this code:\n```\n{sel}\n```");
                        }
                    }),
                ));
        }
        ActiveContextMenu::Explorer { path, is_dir, .. } => {
            let p_open = path.clone();
            let p_new_file = if *is_dir {
                path.clone()
            } else {
                path.parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from(&ws.project_path))
            };
            let p_new_dir = p_new_file.clone();
            let p_paste_dir = p_new_file.clone();
            let p_dup = path.clone();
            let p_copy_file = path.clone();
            let p_copy = path.clone();
            let p_reveal = path.clone();
            let p_del = path.clone();
            let dir_flag = *is_dir;
            let has_clipboard_path = ws.explorer_clipboard_path.is_some();

            if !dir_flag {
                card = card.child(row_item(
                    "Open in Editor",
                    "Enter",
                    false,
                    Box::new(move |this, _cx| {
                        this.open_path_in_editor(p_open.clone(), None);
                    }),
                ));
            }
            card = card
                .child(row_item(
                    "New File Here",
                    "",
                    false,
                    Box::new(move |this, _cx| {
                        this.explorer_selected_dir = p_new_file.clone();
                        this.new_folder_mode = false;
                        this.new_file_input_open = true;
                        this.input_target = InputTarget::NewFileName;
                    }),
                ))
                .child(row_item(
                    "New Folder Here",
                    "",
                    false,
                    Box::new(move |this, _cx| {
                        this.explorer_selected_dir = p_new_dir.clone();
                        this.new_folder_mode = true;
                        this.new_file_input_open = true;
                        this.input_target = InputTarget::NewFileName;
                    }),
                ))
                .child(div().my(px(2.0)).h(px(1.0)).w_full().bg(t.border_hairline))
                .child(row_item(
                    "Copy File / Folder",
                    "Ctrl+C",
                    false,
                    Box::new(move |this, _cx| {
                        this.explorer_clipboard_path = Some(p_copy_file.clone());
                        this.ai_done_toast = Some((
                            format!(
                                "Copied {} — right-click a folder to Paste",
                                p_copy_file.file_name().and_then(|n| n.to_str()).unwrap_or("")
                            ),
                            std::time::Instant::now(),
                        ));
                    }),
                ))
                .child(row_item(
                    "Duplicate",
                    "",
                    false,
                    Box::new(move |this, _cx| {
                        this.explorer_duplicate_path(&p_dup);
                    }),
                ))
                .when(has_clipboard_path, |el| {
                    el.child(row_item(
                        "Paste Here",
                        "Ctrl+V",
                        false,
                        Box::new(move |this, _cx| {
                            this.explorer_paste_into(&p_paste_dir);
                        }),
                    ))
                })
                .child(row_item(
                    "Copy Full Path",
                    "",
                    false,
                    Box::new(move |_this, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            p_copy.display().to_string(),
                        ));
                    }),
                ))
                .child(row_item(
                    "Reveal in File Explorer",
                    "",
                    false,
                    Box::new(move |this, _cx| {
                        this.reveal_path_in_os_explorer(&p_reveal);
                    }),
                ))
                .child(div().my(px(2.0)).h(px(1.0)).w_full().bg(t.border_hairline))
                .child(row_item(
                    if dir_flag { "Delete Folder" } else { "Delete File" },
                    "Del",
                    true,
                    Box::new(move |this, _cx| {
                        let ok = if dir_flag {
                            std::fs::remove_dir_all(&p_del).is_ok()
                        } else {
                            std::fs::remove_file(&p_del).is_ok()
                        };
                        if ok {
                            let _ = this.explorer.refresh();
                            this.ai_done_toast = Some((
                                format!("Deleted {}", p_del.file_name().and_then(|n| n.to_str()).unwrap_or("")),
                                std::time::Instant::now(),
                            ));
                        }
                    }),
                ));
        }
        ActiveContextMenu::Tab { tab_idx, .. } => {
            let idx = *tab_idx;
            card = card
                .child(row_item(
                    "Close Tab",
                    "Ctrl+W",
                    false,
                    Box::new(move |this, _cx| {
                        this.close_tab_at(idx);
                    }),
                ))
                .child(row_item(
                    "Close Other Tabs",
                    "",
                    false,
                    Box::new(move |this, _cx| {
                        this.close_other_tabs(idx);
                    }),
                ))
                .child(row_item(
                    "Close Tabs to the Right",
                    "",
                    false,
                    Box::new(move |this, _cx| {
                        this.close_tabs_to_right(idx);
                    }),
                ))
                .child(div().my(px(2.0)).h(px(1.0)).w_full().bg(t.border_hairline))
                .child(row_item(
                    "Split Editor Right",
                    "",
                    false,
                    Box::new(move |this, _cx| {
                        this.active_tab_idx = Some(idx);
                        this.toggle_split_editor();
                    }),
                ))
                .child(row_item(
                    "Copy File Path",
                    "",
                    false,
                    Box::new(move |this, cx| {
                        if let Some(tab) = this.open_tabs.get(idx) {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                tab.path.display().to_string(),
                            ));
                        }
                    }),
                ));
        }
    }

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                this.active_context_menu = None;
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _ev, _win, cx| {
                this.active_context_menu = None;
                cx.notify();
            }),
        )
        .child(card)
}
