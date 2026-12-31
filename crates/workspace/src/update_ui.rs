use crate::updater;
use crate::NakrothRootWindow;
use gpui::{div, img, prelude::*, px, rgba, svg, Context, Div, FontWeight, MouseButton, Rgba};
use ui::{h_flex, v_flex};

/// Anchored hover tooltip rendered directly below the topbar `↓ Update` pill.
pub fn render_topbar_update_tooltip(ws: &NakrothRootWindow) -> Option<Div> {
    if !ws.update_pill_hovered {
        return None;
    }
    let upd = ws.available_update.as_ref()?;
    let t = &ws.theme;
    let cur = env!("CARGO_PKG_VERSION");
    Some(
        h_flex()
            .absolute()
            .top(px(40.0))
            .right(px(210.0))
            .px(px(10.0))
            .py(px(6.0))
            .gap(px(8.0))
            .items_center()
            .rounded(px(6.0))
            .bg(t.bg_popover)
            .border_1()
            .border_color(t.border_subtle)
            .child(
                div()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded(px(3.0))
                    .bg(t.accent_primary),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(t.text_primary)
                    .whitespace_nowrap()
                    .child(format!(
                        "Update ready: {} (v{} → {}, {:.1} MB)",
                        upd.tag, cur, upd.tag, upd.asset.size_mb
                    )),
            ),
    )
}

/// Original Nakroth bottom-right floating update card (Obsidian Steel + 2px Abyssal Crimson blade edge).
/// Appears automatically when a verified newer release is available and has not been dismissed.
pub fn render_update_floating_toast(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Option<Div> {
    if ws.update_toast_dismissed || ws.update_changelog_open
        || ws.active_tab_idx.and_then(|idx| ws.open_tabs.get(idx))
            .is_some_and(|tab| matches!(tab.kind, crate::OpenDocumentKind::UpdateCenter)) {
        return None;
    }
    let upd = ws.available_update.as_ref()?;
    let t = &ws.theme;
    let cur = env!("CARGO_PKG_VERSION");
    let summary = upd
        .changelog
        .first()
        .map(|c| c.summary.clone())
        .unwrap_or_else(|| {
            format!(
                "v{} → {} · {} ({:.1} MB · SHA-256)",
                cur, upd.tag, upd.asset.filename, upd.asset.size_mb
            )
        });
    let summary_short: String = summary.chars().take(92).collect();

    Some(
        div()
            .absolute()
            .right(px(14.0))
            .bottom(px(34.0))
            .w(px(360.0))
            .rounded(px(8.0))
            .bg(t.bg_popover)
            .border_1()
            .border_color(t.border_subtle)
            .overflow_hidden()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_ev, _win, cx| cx.stop_propagation())
            .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
            .child(
                // Signature 3px Abyssal Crimson blade stripe along left edge
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(3.0))
                    .bg(t.accent_primary),
            )
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .pl(px(14.0))
                    .pr(px(12.0))
                    .py(px(10.0))
                    .gap(px(6.0))
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.accent_primary)
                                            .child("↓"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .child(format!("Nakroth {} ready", upd.tag)),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .items_center()
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(t.bg_elevated))
                                            .text_size(px(11.0))
                                            .text_color(t.text_secondary)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _ev, _win, cx| {
                                                    cx.stop_propagation();
                                                    this.open_update_center();
                                                    this.update_pill_hovered = false;
                                                    cx.notify();
                                                }),
                                            )
                                            .child("Changes"),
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
                                                    cx.stop_propagation();
                                                    this.update_toast_dismissed = true;
                                                    cx.notify();
                                                }),
                                            )
                                            .child(
                                                svg()
                                                    .path("fluxicon/x.svg")
                                                    .size(px(11.0))
                                                    .text_color(t.text_muted),
                                            ),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child(if ws.update_downloading {
                                ws.about_update_status.clone()
                            } else {
                                summary_short
                            }),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .pt(px(2.0))
                            .gap(px(8.0))
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                    .text_color(t.text_muted)
                                    .child(format!("v{} → {}", cur, upd.tag)),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .items_center()
                                    .child(
                                        div()
                                            .h(px(25.0))
                                            .px(px(10.0))
                                            .rounded(px(5.0))
                                            .bg(t.accent_primary)
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_on_accent)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _ev, _win, cx| {
                                                    cx.stop_propagation();
                                                    this.download_and_install_update(cx);
                                                    cx.notify();
                                                }),
                                            )
                                            .child(if ws.update_downloading {
                                                "Downloading..."
                                            } else {
                                                "Install & Restart"
                                            }),
                                    ),
                            ),
                    ),
            ),
    )
}

/// Full editor-area update view. The release text is deliberately not shortened.
pub fn render_update_center_tab(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let installed = env!("CARGO_PKG_VERSION");
    let entries = if ws.release_history.is_empty() {
        updater::builtin_release_changelog(installed)
    } else {
        ws.release_history.clone()
    };
    let mut notes = v_flex()
        .w_full()
        .gap(px(22.0))
        .px(px(28.0))
        .py(px(22.0));
    for entry in entries {
        let mut release = v_flex()
            .w_full()
            .gap(px(10.0))
            .pb(px(20.0))
            .border_b_1()
            .border_color(t.border_hairline)
            .child(h_flex()
                .gap(px(12.0))
                .items_center()
                .child(div().text_size(px(18.0)).font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_primary).child(entry.tag.clone()))
                .child(div().text_size(px(11.0)).text_color(t.text_muted)
                    .child(entry.published_at.clone()))
                .when(entry.is_installed, |row| row.child(div()
                    .text_size(px(10.0)).text_color(t.accent_emerald).child("INSTALLED"))));
        if !entry.summary.trim().is_empty() {
            release = release.child(div().text_size(px(14.0)).line_height(px(21.0))
                .text_color(t.text_primary).child(clean_changelog_text(&entry.summary)));
        }
        for raw in entry.detail_lines.iter().flat_map(|detail| detail.lines()) {
            let line = raw.trim();
            if line.is_empty() {
                release = release.child(div().h(px(8.0)));
                continue;
            }
            let heading = line.starts_with('#');
            let bullet = line.starts_with('-') || line.starts_with('*') || line.starts_with('•');
            let body = clean_changelog_text(line);
            release = release.child(h_flex()
                .w_full()
                .items_start()
                .gap(px(9.0))
                .when(bullet, |row| row.child(div().mt(px(7.0)).size(px(5.0))
                    .rounded(px(3.0)).bg(palette.primary)))
                .child(div().flex_1().min_w_0()
                    .text_size(px(if heading { 14.0 } else { 12.5 }))
                    .line_height(px(20.0))
                    .text_color(if heading { t.text_primary } else { t.text_secondary })
                    .child(body)));
        }
        if !entry.is_installed {
            let tag = entry.tag.clone();
            let newer = updater::is_newer_version(installed, &tag);
            release = release.child(div().px(px(12.0)).py(px(8.0))
                .rounded(px(5.0)).bg(t.bg_elevated).cursor_pointer()
                .text_size(px(12.0)).text_color(t.text_primary)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                    cx.stop_propagation();
                    this.install_release_version(tag.clone(), cx);
                }))
                .child(i18n::tr(if newer { "Install this version" } else { "Return to this version" })));
        }
        notes = notes.child(release);
    }
    let mut actions = h_flex().w_full().items_center().gap(px(10.0))
        .px(px(28.0)).py(px(14.0))
        .border_t_1().border_color(t.border_hairline)
        .bg(t.bg_panel);
    if let Some(update) = &ws.available_update {
        let label = if ws.update_downloading { "Downloading & verifying…" } else { "Install & Restart" };
        actions = actions.child(div().px(px(14.0)).py(px(8.0))
            .rounded(px(5.0)).bg(palette.primary).cursor_pointer()
            .text_size(px(12.0)).text_color(t.text_on_accent)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
                this.download_and_install_update(cx);
                cx.notify();
            })).child(label));
        let release_url = update.release_url.clone();
        actions = actions.child(div().px(px(12.0)).py(px(8.0))
            .cursor_pointer().text_size(px(12.0)).text_color(t.text_secondary)
            .on_mouse_down(MouseButton::Left, cx.listener(move |_this, _ev, _win, cx| {
                cx.open_url(&release_url);
            })).child("GitHub Releases ↗"));
    }
    actions = actions.child(div().px(px(12.0)).py(px(8.0))
        .rounded(px(5.0)).bg(t.bg_elevated).cursor_pointer()
        .text_size(px(12.0)).text_color(t.text_primary)
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _ev, _win, cx| {
            this.check_for_updates_status(cx);
            cx.notify();
        })).child("Check for updates"));
    v_flex().size_full().min_h_0().bg(t.bg_editor)
        .child(v_flex().w_full().px(px(28.0)).py(px(20.0))
            .border_b_1().border_color(t.border_hairline)
            .child(div().text_size(px(20.0)).font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_primary).child(i18n::tr("Nakroth Ledger")))
            .child(div().text_size(px(12.0)).text_color(t.text_secondary)
                .child(format!("Installed v{installed}  ·  Available {}  ·  {}",
                    ws.available_update.as_ref().map(|u| u.tag.as_str()).unwrap_or("up to date"),
                    ws.available_update.as_ref().map(|u| u.asset.filename.as_str()).unwrap_or("No package pending")))))
        .child(v_flex().id("update-center-notes").flex_1().min_h_0()
            .overflow_y_scroll().track_scroll(&ws.update_ledger_scroll_handle).child(notes))
        .child(actions)
}

fn clean_changelog_text(raw: &str) -> String {
    let mut text = raw.trim().to_owned();
    // Strip blockquote/heading/bullet markers.
    while let Some(rest) = text.strip_prefix(['>', '#', '-', '*', '•']) {
        text = rest.trim_start().to_owned();
    }
    // Markdown links `[label](url)` keep only the label.
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '[' {
            let mut label = String::new();
            let mut closed = false;
            for next in chars.by_ref() {
                if next == ']' { closed = true; break; }
                label.push(next);
            }
            if closed && chars.peek() == Some(&'(') {
                for next in chars.by_ref() {
                    if next == ')' { break; }
                }
            } else {
                out.push('[');
                out.push_str(&label);
                if closed { out.push(']'); }
                continue;
            }
            out.push_str(&label);
            continue;
        }
        out.push(ch);
    }
    out.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .replace("&amp;", "&")
        .trim()
        .to_owned()
}

/// Original Nakroth in-app Release Ledger overlay (Installed vs Ready version delta,
/// structured release timeline, clean cards, centered & draggable with zero background blur/dim).
pub fn render_update_changelog_modal(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let cur = env!("CARGO_PKG_VERSION");
    let mono = crate::resolved_mono_font("JetBrains Mono");
    let entries = if ws.release_history.is_empty() {
        updater::builtin_release_changelog(cur)
    } else {
        ws.release_history.clone()
    };
    let newer_count = entries
        .iter()
        .filter(|e| updater::is_newer_version(cur, &e.tag))
        .count();
    let release_url = ws
        .available_update
        .as_ref()
        .map(|u| u.release_url.clone())
        .unwrap_or_else(|| "https://github.com/ShinRyu04/Nakroth/releases".to_string());

    let vw = ws.last_viewport_w.max(320.0);
    let vh = ws.last_viewport_h.max(320.0);
    let modal_w: f32 = (vw - 24.0).min(980.0);
    let timeline_h = (vh - 300.0).clamp(200.0, 560.0);
    let modal_h_est = timeline_h + 250.0;
    let default_x = ((vw - modal_w) * 0.5).max(12.0);
    let default_y = ((vh - modal_h_est) * 0.5).max(12.0);
    let (pos_x, pos_y) = ws.v114.update_modal_pos.unwrap_or((default_x, default_y));
    let pos_x = pos_x.clamp(12.0, (vw - modal_w - 12.0).max(12.0));
    let pos_y = pos_y.clamp(12.0, (vh - modal_h_est - 12.0).max(12.0));
    let is_moved = ws.v114.update_modal_pos.is_some();

    let mut timeline = v_flex()
        .id("nakroth-release-ledger-scroll")
        .w_full()
        .h(px(timeline_h))
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&ws.update_ledger_scroll_handle)
        .gap(px(8.0))
        .pr(px(4.0));

    for entry in &entries {
        let is_newer = updater::is_newer_version(cur, &entry.tag);
        let clean_summary = clean_changelog_text(&entry.summary);
        let clean_bullets: Vec<String> = entry
            .detail_lines
            .iter()
            .flat_map(|line| line.lines())
            .map(clean_changelog_text)
            .filter(|l| {
                !l.is_empty()
                    && !l.eq_ignore_ascii_case("highlights")
                    && !l.eq_ignore_ascii_case("whats new")
                    && !l.eq_ignore_ascii_case("what's new")
            })
            .collect();

        let mut details_col = v_flex().flex_1().min_w_0().gap(px(5.0)).child(
            div()
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_primary)
                .child(clean_summary),
        );
        let expanded = ws.v114.update_expanded_release.as_deref() == Some(entry.tag.as_str());
        for line in clean_bullets.iter().take(if expanded { clean_bullets.len() } else { 2 }) {
            details_col = details_col.child(
                h_flex()
                    .gap(px(7.0))
                    .items_start()
                    .child(
                        div()
                            .mt(px(5.0))
                            .size(px(4.5))
                            .rounded(px(99.0))
                            .flex_shrink_0()
                            .bg(if is_newer {
                                palette.primary
                            } else if entry.is_installed {
                                t.accent_emerald
                            } else {
                                t.text_muted
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.5))
                            .line_height(px(17.5))
                            .text_color(t.text_secondary)
                            .child(line.clone()),
                    ),
            );
        }

        if clean_bullets.len() > 2 {
            let tag = entry.tag.clone();
            details_col = details_col.child(
                div()
                    .mt(px(3.0))
                    .cursor_pointer()
                    .text_size(px(11.5))
                    .text_color(palette.primary)
                    .hover(|s| s.text_color(t.text_primary))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        if this.v114.update_expanded_release.as_deref() == Some(tag.as_str()) {
                            this.v114.update_expanded_release = None;
                        } else {
                            this.v114.update_expanded_release = Some(tag.clone());
                        }
                        cx.notify();
                    }))
                    .child(i18n::tr(if expanded { "Show less" } else { "Show more" })),
            );
        }

        if !entry.is_installed {
            let tag = entry.tag.clone();
            details_col = details_col.child(
                div().mt(px(6.0)).px(px(10.0)).py(px(5.0))
                    .rounded(px(5.0)).bg(t.bg_elevated)
                    .border_1().border_color(t.border_hairline)
                    .cursor_pointer().text_size(px(11.0)).text_color(t.text_primary)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.install_release_version(tag.clone(), cx);
                    }))
                    .child(i18n::tr(if is_newer { "Install this version" } else { "Return to this version" })),
            );
        }

        timeline = timeline.child(
            h_flex()
                .w_full()
                .flex_shrink_0()
                .p(px(12.0))
                .gap(px(14.0))
                .items_start()
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(if is_newer {
                    Rgba {
                        a: 0.42,
                        ..palette.primary
                    }
                } else {
                    t.border_hairline
                })
                .child(
                    v_flex()
                        .w(px(108.0))
                        .flex_shrink_0()
                        .gap(px(4.0))
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .child(
                                    div()
                                        .font_family(mono.clone())
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if is_newer {
                                            palette.primary
                                        } else if entry.is_installed {
                                            t.accent_emerald
                                        } else {
                                            t.text_secondary
                                        })
                                        .child(entry.tag.clone()),
                                )
                                .when(is_newer || entry.is_installed, |el| {
                                    el.child(
                                        div()
                                            .px(px(5.0))
                                            .py(px(1.0))
                                            .rounded(px(4.0))
                                            .bg(if is_newer {
                                                palette.subtle_bg
                                            } else {
                                                rgba(0x10b98122)
                                            })
                                            .text_size(px(8.5))
                                            .text_color(if is_newer {
                                                palette.primary
                                            } else {
                                                t.accent_emerald
                                            })
                                            .child(if is_newer { "NEW" } else { "ACTIVE" }),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(entry.published_at.clone()),
                        ),
                )
                .child(details_col),
        );
    }

    if entries.is_empty() {
        timeline = timeline.child(div().text_size(px(12.0)).text_color(t.text_secondary)
            .child("Release notes for this version are unavailable. Open GitHub Releases for details."));
    }
    let ready_label = ws
        .available_update
        .as_ref()
        .map(|u| u.tag.clone())
        .unwrap_or_else(|| format!("v{cur} (up to date)"));
    let (pkg_name, pkg_meta) = ws
        .available_update
        .as_ref()
        .map(|u| (u.asset.filename.clone(), format!("{:.1} MB · SHA-256", u.asset.size_mb)))
        .unwrap_or_else(|| ("GitHub Releases".to_string(), "Select a version to install".to_string()));

    div()
        .absolute()
        .inset_0()
        // Transparent click-outside capture: ZERO dim/blur behind the modal!
        .bg(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
        .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, cx| {
            if let Some((dx, dy)) = this.v114.update_modal_drag {
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.v114.update_modal_drag = None;
                    cx.notify();
                    return;
                }
                let mx: f32 = ev.position.x.into();
                let my: f32 = ev.position.y.into();
                this.v114.update_modal_pos = Some((mx - dx, my - dy));
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                if this.v114.update_modal_drag.is_some() {
                    this.v114.update_modal_drag = None;
                    cx.notify();
                }
            }),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.v114.update_modal_drag = None;
                this.update_changelog_open = false;
                cx.notify();
            }),
        )
        .child(
            v_flex()
                .absolute()
                .left(px(pos_x))
                .top(px(pos_y))
                .w(px(modal_w))
                .rounded(px(12.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(t.border_subtle)
                .shadow_lg()
                .overflow_hidden()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_ev, _win, cx| cx.stop_propagation())
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        if this.v114.update_modal_drag.is_some() {
                            this.v114.update_modal_drag = None;
                            cx.notify();
                        }
                    }),
                )
                .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                .child(
                    // Draggable Header Bar (zero harsh top white line!)
                    h_flex()
                        .w_full()
                        .px(px(18.0))
                        .py(px(13.0))
                        .bg(t.bg_panel)
                        .border_b_1()
                        .border_color(t.border_hairline)
                        .justify_between()
                        .items_center()
                        .cursor_grab()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                                cx.stop_propagation();
                                let mx: f32 = ev.position.x.into();
                                let my: f32 = ev.position.y.into();
                                this.v114.update_modal_drag = Some((mx - pos_x, my - pos_y));
                                cx.notify();
                            }),
                        )
                        .child(
                            h_flex()
                                .gap(px(10.0))
                                .items_center()
                                .child(
                                    img("icon/nakroth.png")
                                        .size(px(26.0))
                                        .flex_shrink_0(),
                                )
                                .child(
                                    v_flex()
                                        .gap(px(1.0))
                                        .child(
                                            h_flex()
                                                .gap(px(8.0))
                                                .items_center()
                                                .child(
                                                    div()
                                                        .text_size(px(14.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(t.text_primary)
                                                        .child(i18n::tr("Nakroth Ledger")),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(10.0))
                                                        .text_color(t.text_muted)
                                                        .child("⋮⋮ drag"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .child(if newer_count > 0 {
                                                    format!("{newer_count} release(s) ahead of installed build")
                                                } else if !ws.about_update_status.is_empty() {
                                                    ws.about_update_status.clone()
                                                } else {
                                                    "You are running the latest build.".to_string()
                                                }),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .when(is_moved, |el| {
                                    el.child(
                                        div()
                                            .h(px(26.0))
                                            .px(px(8.0))
                                            .rounded(px(5.0))
                                            .bg(t.bg_editor)
                                            .border_1()
                                            .border_color(t.border_hairline)
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .hover(|s| s.text_color(t.text_primary))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _ev, _win, cx| {
                                                    cx.stop_propagation();
                                                    this.v114.update_modal_pos = None;
                                                    this.v114.update_modal_drag = None;
                                                    cx.notify();
                                                }),
                                            )
                                            .child("Center"),
                                    )
                                })
                                .child(
                                    div()
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .rounded(px(5.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(11.5))
                                        .text_color(t.text_secondary)
                                        .hover(|s| s.text_color(t.text_primary))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.v114.update_modal_drag = None;
                                                this.update_changelog_open = false;
                                                cx.notify();
                                            }),
                                        )
                                        .child("Close"),
                                ),
                        ),
                )
                .child(
                    v_flex()
                        .w_full()
                        .p(px(18.0))
                        .gap(px(12.0))
                        .child(
                            // Proportional 3-column telemetry strip (zero filename/size clipping!)
                            h_flex()
                                .w_full()
                                .gap(px(8.0))
                                .child(
                                    v_flex()
                                        .w(px(116.0))
                                        .flex_shrink_0()
                                        .p(px(10.0))
                                        .gap(px(3.0))
                                        .rounded(px(7.0))
                                        .bg(t.bg_panel)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .child(div().text_size(px(9.5)).text_color(t.text_muted).child("INSTALLED"))
                                        .child(
                                            div()
                                                .font_family(mono.clone())
                                                .text_size(px(12.5))
                                                .text_color(t.text_primary)
                                                .child(format!("v{cur}")),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .w(px(148.0))
                                        .flex_shrink_0()
                                        .p(px(10.0))
                                        .gap(px(3.0))
                                        .rounded(px(7.0))
                                        .bg(t.bg_panel)
                                        .border_1()
                                        .border_color(if ws.available_update.is_some() {
                                            Rgba { a: 0.45, ..palette.primary }
                                        } else {
                                            t.border_hairline
                                        })
                                        .child(div().text_size(px(9.5)).text_color(t.text_muted).child("READY"))
                                        .child(
                                            div()
                                                .font_family(mono.clone())
                                                .text_size(px(12.5))
                                                .text_color(if ws.available_update.is_some() {
                                                    palette.primary
                                                } else {
                                                    t.accent_emerald
                                                })
                                                .child(ready_label),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .p(px(10.0))
                                        .gap(px(3.0))
                                        .rounded(px(7.0))
                                        .bg(t.bg_panel)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .justify_between()
                                                .items_center()
                                                .child(div().text_size(px(9.5)).text_color(t.text_muted).child("PACKAGE"))
                                                .child(
                                                    div()
                                                        .font_family(mono.clone())
                                                        .text_size(px(9.5))
                                                        .text_color(t.accent_emerald)
                                                        .child(pkg_meta),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .font_family(mono.clone())
                                                .text_size(px(11.5))
                                                .text_color(t.text_primary)
                                                .child(pkg_name),
                                        ),
                                ),
                        )
                        .when(ws.update_downloading, |el| {
                            el.child(
                                h_flex()
                                    .w_full()
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .gap(px(10.0))
                                    .rounded(px(7.0))
                                    .bg(palette.subtle_bg)
                                    .border_1()
                                    .border_color(palette.primary)
                                    .items_center()
                                    .child(div().size(px(7.0)).rounded(px(99.0)).bg(palette.primary))
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_size(px(11.5))
                                            .text_color(t.text_primary)
                                            .child("Downloading installer & verifying SHA-256 checksum…"),
                                    ),
                            )
                        })
                        .child(timeline)
                        .child(
                            // Footer action bar
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .pt(px(10.0))
                                .border_t_1()
                                .border_color(t.border_hairline)
                                .child(
                                    h_flex()
                                        .gap(px(8.0))
                                        .items_center()
                                        .when(ws.available_update.is_some(), |el| {
                                            el.child(
                                                div()
                                                    .h(px(30.0))
                                                    .px(px(14.0))
                                                    .rounded(px(6.0))
                                                    .bg(palette.primary)
                                                    .cursor_pointer()
                                                    .flex()
                                                    .items_center()
                                                    .text_size(px(12.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgba(0x09090bff))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|this, _ev, _win, cx| {
                                                            cx.stop_propagation();
                                                            this.download_and_install_update(cx);
                                                            cx.notify();
                                                        }),
                                                    )
                                                    .child(if ws.update_downloading {
                                                        "Downloading & Verifying…"
                                                    } else {
                                                        "Install & Restart"
                                                    }),
                                            )
                                        })
                                        .child(
                                            div()
                                                .h(px(30.0))
                                                .px(px(12.0))
                                                .rounded(px(6.0))
                                                .bg(t.bg_elevated)
                                                .border_1()
                                                .border_color(t.border_subtle)
                                                .cursor_pointer()
                                                .hover(|s| s.border_color(palette.primary))
                                                .flex()
                                                .items_center()
                                                .text_size(px(11.5))
                                                .text_color(t.text_primary)
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _ev, _win, cx| {
                                                        cx.stop_propagation();
                                                        this.check_for_updates_status(cx);
                                                        cx.notify();
                                                    }),
                                                )
                                                .child("Check for updates"),
                                        ),
                                )
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(5.0))
                                        .rounded(px(5.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(t.bg_elevated))
                                        .text_size(px(11.5))
                                        .text_color(t.text_secondary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |_this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                cx.open_url(&release_url);
                                            }),
                                        )
                                        .child("GitHub Releases ↗"),
                                ),
                        ),
                ),
        )
}
