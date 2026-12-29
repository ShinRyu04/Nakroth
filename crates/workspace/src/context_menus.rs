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

#[cfg(test)]
#[test]
fn nk07_delete_requires_matching_confirmation_inside_workspace() {
    let target = (PathBuf::from("project/src"), true);
    let root = std::path::Path::new("project");
    assert!(!delete_target_matches(root, None, &target));
    assert!(!delete_target_matches(root, Some(&(target.0.clone(), false)), &target));
    assert!(!delete_target_matches(root, Some(&("project/other".into(), true)), &target));
    assert!(delete_target_matches(root, Some(&target), &target));
    for path in ["project", "project/../other", "project2/src"] {
        let invalid = (PathBuf::from(path), true);
        assert!(!delete_target_matches(root, Some(&invalid), &invalid));
    }
}

fn delete_target_matches(root: &std::path::Path, pending: Option<&(PathBuf, bool)>, target: &(PathBuf, bool)) -> bool {
    pending == Some(target) && target.0.strip_prefix(root).is_ok_and(|relative| {
        !relative.as_os_str().is_empty() && relative.components().all(|c| matches!(c, std::path::Component::Normal(_)))
    })
}

pub(super) fn render_delete_confirmation(
    ws: &NakrothRootWindow,
    target: &(PathBuf, bool),
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let target = target.clone();
    let message = if target.1 { "Permanently delete this folder and all its contents?" }
        else { "Permanently delete this file?" };
    div().absolute().inset_0().bg(gpui::rgba(0x00000099)).flex().items_center().justify_center().occlude()
        .child(v_flex().w(px(440.0)).p(px(18.0)).gap(px(12.0)).rounded(px(10.0)).bg(t.bg_popover)
            .child(div().text_color(t.text_primary).child(message))
            .child(div().text_size(px(12.0)).text_color(t.text_secondary).child(target.0.display().to_string()))
            .child(h_flex().w_full().justify_end().gap(px(8.0))
                .child(div().px(px(12.0)).py(px(6.0)).rounded(px(6.0)).bg(t.bg_elevated)
                    .text_color(t.text_primary).cursor_pointer().child("Cancel")
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.pending_delete = None;
                        cx.notify();
                    })))
                .child(div().px(px(12.0)).py(px(6.0)).rounded(px(6.0)).bg(t.bg_elevated)
                    .text_color(t.accent_danger).cursor_pointer().child("Delete Permanently")
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let root = std::path::Path::new(&this.project_path);
                        if !delete_target_matches(root, this.pending_delete.as_ref(), &target) { return; }
                        this.pending_delete = None;
                        let (path, is_dir) = &target;
                        let result = if *is_dir { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
                        let message = match result {
                            Ok(()) => format!("Deleted {}", path.display()),
                            Err(e) => format!("Could not delete {}: {e}", path.display()),
                        };
                        let _ = this.explorer.refresh();
                        for idx in (0..this.open_tabs.len()).rev() {
                            if crate::v113_features::watch_affects(&this.open_tabs[idx].path, path) {
                                this.reconcile_disk(idx, false);
                            }
                        }
                        this.ai_done_toast = Some((message, std::time::Instant::now()));
                        cx.notify();
                    })))))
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
                        this.pending_delete = Some((p_del.clone(), dir_flag));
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
