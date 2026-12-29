use crate::modes_views::{
    render_companion_bar_interactive, render_composer_box, render_rich_assistant_markdown,
    render_transcript_body,
};
use crate::{FleetRightPane, InputTarget, NakrothRootWindow};
use agent_panel::sound::ChimeEvent;
use fleet_core::formation::compute_formation_layout;
use fleet_core::{
    git_ops, FleetFormationLayout, FleetTaskNode, ProposalRowStatus, RadarStatus, TaskPhase,
};
use gpui::{div, prelude::*, px, rgba, svg, Context, Div, MouseButton, Rgba};
use theme_core::WorkspaceMode;
use ui::{h_flex, kbd_badge, v_flex};

fn phase_color(phase: TaskPhase, t: &theme_core::NakrothTheme, primary: Rgba) -> Rgba {
    match phase {
        TaskPhase::Working | TaskPhase::Integrating => primary,
        TaskPhase::Blocked | TaskPhase::ChangesRequested => t.accent_secondary,
        TaskPhase::ReviewReady | TaskPhase::MergeReady | TaskPhase::Integrated => t.accent_emerald,
        TaskPhase::Failed => t.accent_danger,
        TaskPhase::Planned => t.text_muted,
    }
}

/// Nakroth Fleet Mode (`Ctrl+2`):
/// Exact v1.1.5 visual layout (Left Sidebar + Lineage Bar + Crimson-accent Worktree Card
/// with 5 side-by-side Right Panes + Resizable News/Terminal Drawer) wired to the real
/// v1.1.6 linked-worktree Fleet engine (1 Task = 1 Branch = 1 Worktree, Conflict Radar,
/// Safe Integrate, real Captain `<fleet_proposal>` cards, Attention Queue, and 1–3 column split).
pub fn render_fleet_mode(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let live_branch: &str = if !ws.git_branch.trim().is_empty() {
        ws.git_branch.trim()
    } else if !ws.fleet.integration_branch.trim().is_empty() {
        ws.fleet.integration_branch.trim()
    } else {
        "main"
    };
    let live_branch_owned = live_branch.to_string();

    let (task_added, task_removed) = ws.fleet.total_diff_counts();
    let total_added = task_added;
    let total_removed = task_removed;
    let captain_name = ws.fleet.captain_appointed.clone();
    let attention_items = ws.fleet.attention_queue();
    let pending_props = ws.fleet.pending_proposal_count();
    let attn_total = attention_items.len() + pending_props;

    let focused_task: Option<&FleetTaskNode> = ws
        .fleet_focused_task_id
        .as_deref()
        .and_then(|id| ws.fleet.tasks.iter().find(|tk| tk.id == id));

    // =========================================================================
    // 1. LEFT FLEET SIDEBAR (Exact v1.1.5 shell — Captain Bar, Attention, Project/Tasks, Other Worktrees, [+ Task])
    // =========================================================================
    let mut left_sidebar = v_flex()
        .w(px(ws.fleet_left_width))
        .h_full()
        .min_h_0()
        .flex_shrink_0()
        .bg(t.bg_panel)
        .border_r_1()
        .border_color(t.border_hairline)
        .overflow_hidden()
        .child(
            // Captain Bar (38px: ⚑ Captain | Not appointed — click to appoint | Ctrl+0)
            h_flex()
                .h(px(38.0))
                .w_full()
                .flex_shrink_0()
                .px(px(12.0))
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(t.border_hairline)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.fleet_focused_task_id = None;
                        this.fleet_captain_picker_open = !this.fleet_captain_picker_open;
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .overflow_hidden()
                        .child(
                            svg()
                                .path("fluxicon/git-branch.svg")
                                .size(px(12.5))
                                .text_color(if captain_name.is_some() {
                                    palette.primary
                                } else {
                                    t.text_secondary
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(if captain_name.is_some() {
                                    palette.primary
                                } else {
                                    t.text_primary
                                })
                                .child(i18n::tr("Captain")),
                        )
                        .when(pending_props > 0, |el| {
                            el.child(
                                div()
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .rounded(px(4.0))
                                    .bg(t.accent_secondary)
                                    .text_size(px(9.5))
                                    .text_color(t.bg_void)
                                    .child(format!("{pending_props}")),
                            )
                        })
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(
                                    captain_name
                                        .clone()
                                        .unwrap_or_else(|| "Not appointed — click to appoint".into()),
                                ),
                        ),
                )
                .child(kbd_badge("Ctrl+0", t)),
        );

    let mut left_body = v_flex()
        .w_full()
        .p(px(12.0))
        .gap(px(10.0))
        .child(
            // Exact v1.1.5 compact "Attention  0" header (plus "Radar All" when tasks exist)
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(if attn_total > 0 {
                            t.accent_secondary
                        } else {
                            t.text_muted
                        })
                        .child(format!("Attention  {attn_total}")),
                )
                .when(!ws.fleet.tasks.is_empty(), |el| {
                    el.child(
                        div()
                            .px(px(6.0))
                            .py(px(1.5))
                            .rounded(px(4.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .text_size(px(9.5))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    let ids: Vec<String> = this
                                        .fleet
                                        .tasks
                                        .iter()
                                        .filter(|tk| tk.phase != TaskPhase::Integrated)
                                        .map(|tk| tk.id.clone())
                                        .collect();
                                    for id in ids {
                                        this.run_fleet_conflict_radar(&id);
                                    }
                                    cx.notify();
                                }),
                            )
                            .child("Radar All"),
                    )
                }),
        );

    // Compact Attention Queue items ONLY appear when attention is actually needed (0 clutter when idle!)
    if attn_total > 0 {
        let mut attn_list = v_flex().w_full().gap(px(5.0));
        if pending_props > 0 {
            attn_list = attn_list.child(
                h_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.accent_secondary)
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_primary)
                            .child(format!("Captain proposed {pending_props} task(s)")),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(palette.primary)
                            .cursor_pointer()
                            .text_size(px(9.5))
                            .text_color(t.bg_void)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    if let Some(pid) =
                                        this.fleet.proposals.first().map(|p| p.id.clone())
                                    {
                                        this.approve_all_captain_proposal(&pid);
                                        cx.notify();
                                    }
                                }),
                            )
                            .child("Approve All"),
                    ),
            );
        }
        for item in attention_items.iter().take(5) {
            let tid_open = item.task_id.clone();
            let tid_act1 = item.task_id.clone();
            let tid_act2 = item.task_id.clone();
            let col = phase_color(item.phase, t, palette.primary);
            let (btn1_lbl, btn2_lbl) = match item.phase {
                TaskPhase::Blocked => ("Resume", "Open"),
                TaskPhase::Failed => ("Retry", "Remove"),
                TaskPhase::ReviewReady | TaskPhase::MergeReady => match &item.radar {
                    RadarStatus::Clean => ("Integrate", "Changes"),
                    RadarStatus::Conflicts(_) => ("Ask Fix", "Changes"),
                    RadarStatus::Unchecked | RadarStatus::Error(_) => ("Radar", "Changes"),
                },
                _ => ("OK", "Open"),
            };
            let phase_c = item.phase;
            let radar_c = item.radar.clone();
            attn_list = attn_list.child(
                v_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(5.0))
                    .gap(px(4.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(col)
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.fleet.focus_task(&tid_open);
                                    this.fleet_focused_task_id = Some(tid_open.clone());
                                    this.fleet_captain_picker_open = false;
                                    cx.notify();
                                }),
                            )
                            .child(
                                h_flex()
                                    .gap(px(5.0))
                                    .items_center()
                                    .overflow_hidden()
                                    .child(div().text_size(px(10.0)).text_color(col).child(item.phase.glyph()))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(t.text_primary)
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .child(item.title.clone()),
                                    ),
                            )
                            .child(div().text_size(px(9.5)).text_color(col).child(item.phase.label())),
                    )
                    .child(
                        h_flex()
                            .gap(px(5.0))
                            .items_center()
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(col)
                                    .cursor_pointer()
                                    .text_size(px(9.5))
                                    .text_color(t.bg_void)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            match phase_c {
                                                TaskPhase::Blocked | TaskPhase::Failed => {
                                                    this.execute_fleet_task_next_action(&tid_act1);
                                                }
                                                TaskPhase::ReviewReady | TaskPhase::MergeReady => {
                                                    match radar_c {
                                                        RadarStatus::Clean => {
                                                            let _ = this.integrate_fleet_task(&tid_act1);
                                                        }
                                                        RadarStatus::Conflicts(_) => {
                                                            this.ask_fleet_task_fix_conflicts(&tid_act1);
                                                        }
                                                        _ => {
                                                            this.run_fleet_conflict_radar(&tid_act1);
                                                        }
                                                    }
                                                }
                                                _ => {
                                                    this.fleet.focus_task(&tid_act1);
                                                    this.fleet_focused_task_id = Some(tid_act1.clone());
                                                }
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .child(btn1_lbl),
                            )
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(palette.primary))
                                    .text_size(px(9.5))
                                    .text_color(t.text_secondary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            if phase_c == TaskPhase::Failed {
                                                this.remove_fleet_task_with_cleanup(&tid_act2, true);
                                            } else {
                                                this.fleet.focus_task(&tid_act2);
                                                this.fleet_focused_task_id = Some(tid_act2.clone());
                                                this.fleet_captain_picker_open = false;
                                                if matches!(
                                                    phase_c,
                                                    TaskPhase::ReviewReady | TaskPhase::MergeReady
                                                ) {
                                                    this.refresh_fleet_task_diff(&tid_act2);
                                                    this.fleet_right_pane = Some(FleetRightPane::Changes);
                                                }
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .child(btn2_lbl),
                            ),
                    ),
            );
        }
        left_body = left_body.child(attn_list);
    }

    // Project Header Row (● ProjectName ⎇ live_branch | N Tasks) + Protected Integration Row
    let integration_active = ws.fleet_focused_task_id.is_none();
    left_body = left_body
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .overflow_hidden()
                        .child(div().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(palette.primary))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(ws.project_name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(format!("⎇ {live_branch_owned}")),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(format!("{} Tasks", ws.fleet.tasks.len())),
                ),
        )
        .child(
            // Active Integration Worktree Row (exact v1.1.5 style, click returns focus to Captain/Integration)
            v_flex()
                .w_full()
                .pl(px(12.0))
                .py(px(6.0))
                .pr(px(8.0))
                .rounded(px(6.0))
                .bg(if integration_active { t.bg_elevated } else { t.bg_editor })
                .border_1()
                .border_color(if integration_active { t.border_subtle } else { t.border_hairline })
                .gap(px(2.0))
                .cursor_pointer()
                .hover(|s| s.border_color(t.border_subtle))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.fleet_focused_task_id = None;
                        this.fleet_captain_picker_open = false;
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(live_branch_owned.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(i18n::tr("Integration · protected")),
                        ),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(format!(
                            "{} branched · {} integrated today",
                            ws.fleet.branched_today.max(ws.fleet.tasks.len()),
                            ws.fleet.integrated_today
                        )),
                ),
        );

    // Real Spawned Worktree Tasks
    if !ws.fleet.tasks.is_empty() {
        let mut tlist = v_flex().w_full().gap(px(4.0));
        for task in &ws.fleet.tasks {
            let tid_focus = task.id.clone();
            let tid_pin = task.id.clone();
            let is_pinned = ws.fleet.is_pinned(&task.id);
            let is_focused = ws.fleet_focused_task_id.as_deref() == Some(task.id.as_str());
            let st_col = phase_color(task.phase, t, palette.primary);
            let radar_col = match &task.radar {
                RadarStatus::Clean => t.accent_emerald,
                RadarStatus::Conflicts(_) => t.accent_danger,
                RadarStatus::Error(_) => t.accent_secondary,
                RadarStatus::Unchecked => t.text_muted,
            };
            tlist = tlist.child(
                v_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(6.0))
                    .gap(px(3.0))
                    .rounded(px(5.0))
                    .bg(if is_focused { palette.subtle_bg } else { t.bg_editor })
                    .border_1()
                    .border_color(if is_focused || is_pinned {
                        palette.primary
                    } else {
                        t.border_hairline
                    })
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.fleet.focus_task(&tid_focus);
                            this.fleet_focused_task_id = Some(tid_focus.clone());
                            this.fleet_captain_picker_open = false;
                            if this.fleet_right_pane == Some(FleetRightPane::Changes) {
                                this.refresh_fleet_task_diff(&tid_focus);
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                h_flex()
                                    .gap(px(5.0))
                                    .items_center()
                                    .overflow_hidden()
                                    .child(div().text_size(px(10.0)).text_color(st_col).child(task.phase.glyph()))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_primary)
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .child(task.title.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .rounded(px(3.0))
                                    .bg(if is_pinned { palette.primary } else { t.bg_elevated })
                                    .cursor_pointer()
                                    .text_size(px(9.5))
                                    .text_color(if is_pinned { t.bg_void } else { t.text_muted })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            this.fleet.toggle_pin_task(&tid_pin);
                                            this.fleet_columns = this.fleet.split_columns;
                                            this.persist_fleet_ledger();
                                            cx.notify();
                                        }),
                                    )
                                    .child(if is_pinned { "◫ Pinned" } else { "◫" }),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(t.text_muted)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(format!("⎇ {} · {}", task.branch_name, task.agent_key)),
                            )
                            .child(
                                h_flex()
                                    .gap(px(5.0))
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(9.5))
                                            .text_color(t.accent_emerald)
                                            .child(format!("+{}", task.lines_added)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(9.5))
                                            .text_color(palette.primary)
                                            .child(format!("−{}", task.lines_removed)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(9.5))
                                            .text_color(radar_col)
                                            .child(task.radar.short_badge()),
                                    ),
                            ),
                    ),
            );
        }
        left_body = left_body.child(tlist);
    }

    // Other Worktrees (excluding integration branch, main repo path, and already-adopted tasks!)
    let main_repo_path = std::path::PathBuf::from(&ws.project_path);
    let unadopted: Vec<_> = ws
        .git_worktrees
        .iter()
        .filter(|wt| {
            wt.branch != live_branch
                && wt.path != main_repo_path
                && !ws
                    .fleet
                    .tasks
                    .iter()
                    .any(|tk| tk.worktree_path == wt.path || tk.branch_name == wt.branch)
        })
        .collect();
    if !unadopted.is_empty() {
        left_body = left_body.child(
            div()
                .pt(px(4.0))
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(format!("▾ Other worktrees ({})", unadopted.len())),
        );
        for wt in unadopted.into_iter().take(6) {
            let wt_path = wt.path.clone();
            let wt_branch = wt.branch.clone();
            let wt_name = wt
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("worktree")
                .to_string();
            left_body = left_body.child(
                h_flex()
                    .w_full()
                    .py(px(4.0))
                    .px(px(6.0))
                    .justify_between()
                    .items_center()
                    .rounded(px(5.0))
                    .hover(|s| s.bg(t.bg_elevated))
                    .child(
                        v_flex()
                            .overflow_hidden()
                            .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(wt_name))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(format!("⎇ {}", wt.branch)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(24.0))
                            .px(px(9.0))
                            .rounded(px(5.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .flex()
                            .items_center()
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    let tid = this.fleet.adopt_worktree(wt_path.clone(), &wt_branch);
                                    this.fleet_focused_task_id = Some(tid.clone());
                                    this.fleet_captain_picker_open = false;
                                    this.refresh_fleet_task_diff(&tid);
                                    this.run_fleet_conflict_radar(&tid);
                                    this.record_fleet_ledger_event(
                                        Some(&tid),
                                        "User",
                                        "worktree_adopted",
                                        &format!("Adopted branch `{wt_branch}` into Fleet"),
                                    );
                                    this.persist_fleet_ledger();
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Adopt")),
                    ),
            );
        }
    }

    let left_scroll = div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_col()
        .child(
            div()
                .id("fleet-sidebar-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .child(left_body),
        );

    // Pinned Bottom Footer (Exact v1.1.5 clean single full-width [+ Task] button + status legend!)
    let left_footer = v_flex()
        .w_full()
        .flex_shrink_0()
        .p(px(10.0))
        .gap(px(8.0))
        .border_t_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .w_full()
                .h(px(30.0))
                .justify_center()
                .items_center()
                .rounded(px(6.0))
                .bg(if ws.fleet_new_task_open {
                    palette.subtle_bg
                } else {
                    t.bg_elevated
                })
                .border_1()
                .border_color(if ws.fleet_new_task_open {
                    palette.primary
                } else {
                    t.border_subtle
                })
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .text_size(px(12.0))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.fleet_new_task_open = !this.fleet_new_task_open;
                        this.fleet_new_task_error.clear();
                        if this.fleet_new_task_open {
                            if this.fleet_new_task_agent.is_empty() {
                                this.fleet_new_task_agent =
                                    acp_client::sync::agent_key_for_provider(
                                        &this.active_thread.provider,
                                    )
                                    .to_string();
                            }
                            this.input_target = InputTarget::FleetNewTaskTitle;
                        }
                        cx.notify();
                    }),
                )
                .child(i18n::tr("+ Task")),
        )
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .text_size(px(9.5))
                .text_color(t.text_muted)
                .child("● Working")
                .child("▲ Blocked")
                .child("✓ Ready")
                .child("✔ Integrated"),
        );

    left_sidebar = left_sidebar.child(left_scroll).child(left_footer);

    // =========================================================================
    // 2. MAIN RIGHT FLEET AREA (Exact v1.1.5: Lineage Bar -> Worktree Card -> Resizable Bottom Drawer)
    // =========================================================================
    let mut lineage_left = h_flex()
        .gap(px(8.0))
        .items_center()
        .overflow_hidden()
        .child(div().text_size(px(12.0)).text_color(t.text_muted).child(i18n::tr("Lineage")))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(palette.primary)
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.fleet_focused_task_id = None;
                        this.fleet_captain_picker_open = false;
                        cx.notify();
                    }),
                )
                .child(format!("— {}", ws.project_name)),
        );

    for tk in ws.fleet.tasks.iter().take(5) {
        let tid = tk.id.clone();
        let col = phase_color(tk.phase, t, palette.primary);
        let is_cur = ws.fleet_focused_task_id.as_deref() == Some(tk.id.as_str());
        lineage_left = lineage_left
            .child(div().text_size(px(10.0)).text_color(t.text_muted).child("→"))
            .child(
                h_flex()
                    .px(px(6.0))
                    .py(px(1.5))
                    .gap(px(4.0))
                    .rounded(px(4.0))
                    .bg(if is_cur { palette.subtle_bg } else { t.bg_editor })
                    .border_1()
                    .border_color(if is_cur { palette.primary } else { col })
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.fleet.focus_task(&tid);
                            this.fleet_focused_task_id = Some(tid.clone());
                            this.fleet_captain_picker_open = false;
                            cx.notify();
                        }),
                    )
                    .child(div().text_size(px(9.5)).text_color(col).child(tk.phase.glyph()))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_secondary)
                            .child(tk.branch_name.clone()),
                    ),
            );
    }

    let col_btn = |n: u8, glyph: &'static str, cx: &mut Context<NakrothRootWindow>| {
        let active = ws.fleet_columns == n;
        div()
            .px(px(5.0))
            .py(px(2.0))
            .rounded(px(4.0))
            .bg(if active { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_panel } })
            .border_1()
            .border_color(if active { palette.primary } else { t.border_hairline })
            .cursor_pointer()
            .hover(|s| s.border_color(palette.primary))
            .text_size(px(10.0))
            .text_color(if active { palette.primary } else { t.text_muted })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.fleet_columns = n;
                    this.fleet.split_columns = n;
                    this.persist_fleet_ledger();
                    cx.notify();
                }),
            )
            .child(glyph)
    };

    let lineage_bar = h_flex()
        .h(px(34.0))
        .w_full()
        .flex_shrink_0()
        .px(px(14.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(lineage_left)
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .when(!ws.fleet.tasks.is_empty(), |el| {
                    el.child(col_btn(1, "□", cx))
                        .child(col_btn(2, "□□", cx))
                        .child(col_btn(3, "□□□", cx))
                })
                .child(
                    h_flex()
                        .ml(px(4.0))
                        .px(px(8.0))
                        .py(px(3.0))
                        .gap(px(5.0))
                        .items_center()
                        .rounded(px(5.0))
                        .bg(if ws.fleet_right_pane == Some(FleetRightPane::Formation) {
                            t.bg_elevated
                        } else {
                            Rgba { a: 0.0, ..t.bg_panel }
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(11.5))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.fleet_right_pane =
                                    if this.fleet_right_pane == Some(FleetRightPane::Formation) {
                                        None
                                    } else {
                                        Some(FleetRightPane::Formation)
                                    };
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/git-branch.svg")
                                .size(px(12.0))
                                .text_color(t.text_secondary),
                        )
                        .child(i18n::tr("Formation")),
                ),
        );

    let pane_tab = |target: FleetRightPane,
                    label: String,
                    extra_added: Option<(usize, usize)>,
                    focused_tid: Option<String>,
                    cx: &mut Context<NakrothRootWindow>| {
        let active = ws.fleet_right_pane == Some(target);
        let mut el = h_flex()
            .h(px(26.0))
            .px(px(9.0))
            .gap(px(5.0))
            .rounded(px(5.0))
            .bg(if active { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
            .border_1()
            .border_color(if active { t.border_subtle } else { Rgba { a: 0.0, ..t.bg_panel } })
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_elevated))
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    if this.fleet_right_pane == Some(target) {
                        this.fleet_right_pane = None;
                    } else {
                        this.fleet_right_pane = Some(target);
                        if target == FleetRightPane::Changes {
                            if let Some(tid) = &focused_tid {
                                this.refresh_fleet_task_diff(tid);
                            } else {
                                this.refresh_git_state();
                                if this.fleet_changes_selected.is_none() {
                                    if let Some(first) =
                                        this.git_changes.first().map(|g| g.path.clone())
                                    {
                                        this.load_fleet_change_diff(&first);
                                    }
                                }
                            }
                        } else if target == FleetRightPane::Terminal {
                            if let Some(tid) = &focused_tid {
                                this.open_fleet_task_terminal(tid);
                            } else {
                                this.ensure_primary_terminal_ready();
                            }
                        }
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(if active { t.text_primary } else { t.text_secondary })
                    .child(label),
            );
        if let Some((a, r)) = extra_added {
            el = el
                .child(div().text_size(px(11.0)).text_color(t.accent_emerald).child(format!("+{a}")))
                .child(div().text_size(px(11.0)).text_color(palette.primary).child(format!("−{r}")));
        }
        el
    };

    // Worktree Card Header (Exact v1.1.5 Crimson top accent + 5 Right-Pane Tabs!)
    let focused_tid_opt = focused_task.map(|tk| tk.id.clone());
    let (hdr_added, hdr_removed) = focused_task
        .map(|tk| (tk.lines_added, tk.lines_removed))
        .unwrap_or((total_added, total_removed));

    let card_header_left = if let Some(tk) = focused_task {
        let st_col = phase_color(tk.phase, t, palette.primary);
        let radar_col = match &tk.radar {
            RadarStatus::Clean => t.accent_emerald,
            RadarStatus::Conflicts(_) => t.accent_danger,
            RadarStatus::Error(_) => t.accent_secondary,
            RadarStatus::Unchecked => t.text_muted,
        };
        let tid_radar = tk.id.clone();
        let tid_next = tk.id.clone();
        let tid_del = tk.id.clone();
        let next_lbl = tk.phase.next_action_label(&tk.radar);
        h_flex()
            .gap(px(7.0))
            .items_center()
            .overflow_hidden()
            .child(div().text_size(px(11.0)).text_color(st_col).child(tk.phase.glyph()))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(t.text_primary)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(tk.title.clone()),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .whitespace_nowrap()
                    .child(format!("⎇ {}", tk.branch_name)),
            )
            .child(
                div()
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(radar_col)
                    .cursor_pointer()
                    .text_size(px(9.5))
                    .text_color(radar_col)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.run_fleet_conflict_radar(&tid_radar);
                            cx.notify();
                        }),
                    )
                    .child(tk.radar.short_badge()),
            )
            .child(
                div()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(st_col)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .text_size(px(10.0))
                    .text_color(t.bg_void)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.execute_fleet_task_next_action(&tid_next);
                            cx.notify();
                        }),
                    )
                    .child(next_lbl),
            )
            .child(
                div()
                    .px(px(5.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(t.bg_editor)
                    .cursor_pointer()
                    .hover(|s| s.text_color(t.accent_danger))
                    .text_size(px(10.0))
                    .text_color(t.text_muted)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.remove_fleet_task_with_cleanup(&tid_del, true);
                            cx.notify();
                        }),
                    )
                    .child("🗑"),
            )
    } else {
        h_flex()
            .gap(px(8.0))
            .items_center()
            .overflow_hidden()
            .child(div().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(palette.primary))
            .child(div().text_size(px(12.5)).text_color(t.text_primary).child(ws.project_name.clone()))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child(format!("⎇ {live_branch_owned}")),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(i18n::tr("Integration · protected")),
            )
    };

    let card_header = h_flex()
        .h(px(36.0))
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(card_header_left)
        .child(
            h_flex()
                .gap(px(4.0))
                .items_center()
                .flex_shrink_0()
                .child(pane_tab(
                    FleetRightPane::Formation,
                    "Formation".into(),
                    None,
                    focused_tid_opt.clone(),
                    cx,
                ))
                .child(pane_tab(
                    FleetRightPane::DecisionLog,
                    "Decision log".into(),
                    None,
                    focused_tid_opt.clone(),
                    cx,
                ))
                .child(pane_tab(
                    FleetRightPane::Changes,
                    if hdr_added == 0 && hdr_removed == 0 && !ws.git_changes.is_empty() && focused_task.is_none() {
                        format!("Changes ({})", ws.git_changes.len())
                    } else {
                        "Changes".into()
                    },
                    if hdr_added > 0 || hdr_removed > 0 {
                        Some((hdr_added, hdr_removed))
                    } else {
                        None
                    },
                    focused_tid_opt.clone(),
                    cx,
                ))
                .child(pane_tab(
                    FleetRightPane::Terminal,
                    "Terminal 1".into(),
                    None,
                    focused_tid_opt.clone(),
                    cx,
                ))
                .child(pane_tab(
                    FleetRightPane::Files,
                    "Files".into(),
                    None,
                    focused_tid_opt.clone(),
                    cx,
                )),
        );

    // Center-Left Pane: Multi-Column Pinned Tasks OR Focused Task Worktree Chat OR Exact v1.1.5 Captain/Thread Chat
    let max_cols = ws.fleet_columns.clamp(1, 3) as usize;
    let pinned_nodes: Vec<&FleetTaskNode> = ws
        .fleet
        .pinned_task_ids
        .iter()
        .filter_map(|id| ws.fleet.tasks.iter().find(|tk| tk.id == *id))
        .take(max_cols)
        .collect();

    let embedded_chat: Div = if pinned_nodes.len() > 1 && max_cols > 1 && !ws.fleet_captain_picker_open {
        let mut cols = h_flex()
            .flex_1()
            .h_full()
            .min_h_0()
            .w_full()
            .p(px(6.0))
            .gap(px(6.0))
            .bg(t.bg_void)
            .overflow_hidden();
        for tk in pinned_nodes {
            cols = cols.child(render_pinned_task_column(ws, tk, live_branch, cx));
        }
        cols
    } else if let Some(tk) = focused_task {
        render_focused_task_chat_pane(ws, tk, live_branch, cx)
    } else {
        render_v115_captain_chat_pane(ws, live_branch, cx)
    };

    let mut middle_split = div()
        .flex()
        .flex_row()
        .flex_1()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .child(embedded_chat);

    // Center-Right Sub-View Pane (Exact v1.1.5 side-by-side split with real draggable splitter!)
    if let Some(pane) = ws.fleet_right_pane {
        let right_view = match pane {
            FleetRightPane::Formation => render_fleet_formation_pane(ws, live_branch, cx),
            FleetRightPane::DecisionLog => render_fleet_decision_log_pane(ws, cx),
            FleetRightPane::Changes => render_fleet_changes_pane(ws, focused_task, cx),
            FleetRightPane::Terminal => render_fleet_terminal_pane(ws, focused_task, live_branch, cx),
            FleetRightPane::Files => render_fleet_files_pane(ws, focused_task, cx),
        };
        middle_split = middle_split
            .child(
                div()
                    .w(px(5.0))
                    .h_full()
                    .flex_shrink_0()
                    .cursor_col_resize()
                    .bg(t.border_hairline)
                    .hover(|s| s.bg(palette.primary))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, _win, _cx| {
                            let x: f32 = ev.position.x.into();
                            this.active_resize = Some((
                                crate::ResizeDragTarget::FleetRightPane,
                                x,
                                this.fleet_right_width,
                            ));
                        }),
                    ),
            )
            .child(
                v_flex()
                    .w(px(ws.fleet_right_width))
                    .h_full()
                    .min_h_0()
                    .flex_shrink_0()
                    .bg(t.bg_void)
                    .overflow_hidden()
                    .child(right_view),
            );
    }

    // Bottom Collapsible + Mouse-Draggable News / Terminal Drawer (Exact v1.1.5!)
    let mut bottom_drawer = v_flex()
        .w_full()
        .flex_shrink_0()
        .h(px(if ws.fleet_news_open {
            ws.fleet_bottom_height.clamp(80.0, 260.0)
        } else {
            30.0
        }))
        .bg(t.bg_panel)
        .border_t_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .h(px(28.0))
                .w_full()
                .flex_shrink_0()
                .px(px(12.0))
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(if ws.fleet_bottom_tab == 0 {
                                    t.bg_elevated
                                } else {
                                    Rgba { a: 0.0, ..t.bg_panel }
                                })
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(if ws.fleet_bottom_tab == 0 {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.fleet_bottom_tab = 0;
                                        this.fleet_news_open = true;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("News")),
                        )
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(if ws.fleet_bottom_tab == 1 {
                                    t.bg_elevated
                                } else {
                                    Rgba { a: 0.0, ..t.bg_panel }
                                })
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(if ws.fleet_bottom_tab == 1 {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.fleet_bottom_tab = 1;
                                        this.fleet_news_open = true;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Terminal")),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(i18n::tr(
                                    "task_events — Captain decisions land in the same log (auditable)",
                                )),
                        ),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .cursor_pointer()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.fleet_news_open = !this.fleet_news_open;
                                cx.notify();
                            }),
                        )
                        .child(if ws.fleet_news_open { "▾" } else { "▸" }),
                ),
        );

    if ws.fleet_news_open {
        let mut drawer_body = v_flex().w_full().px(px(12.0)).py(px(6.0)).gap(px(4.0));
        if ws.fleet_bottom_tab == 0 {
            if ws.fleet_news_events.is_empty() {
                drawer_body = drawer_body.child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child(i18n::tr("No activity")),
                );
            } else {
                for (title, detail) in ws.fleet_news_events.iter().rev().take(20) {
                    drawer_body = drawer_body.child(
                        h_flex()
                            .gap(px(8.0))
                            .child(div().text_size(px(11.0)).text_color(palette.primary).child(title.clone()))
                            .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(detail.clone())),
                    );
                }
            }
        } else {
            let term_focused = ws.input_target == InputTarget::TerminalInput;
            drawer_body = drawer_body
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::TerminalInput;
                        this.ensure_primary_terminal_ready();
                        cx.notify();
                    }),
                );
            if let Some(pty) = &ws.interactive_pty {
                let rows = pty.plain_rows();
                let last_non_empty = rows
                    .iter()
                    .rposition(|r| !r.is_empty())
                    .map(|i| i + 1)
                    .unwrap_or(1)
                    .max(1);
                let visible_start = last_non_empty.saturating_sub(10);
                for (idx, line) in rows[visible_start..last_non_empty].iter().enumerate() {
                    let is_last = visible_start + idx + 1 == last_non_empty;
                    let text = if is_last && term_focused {
                        format!("{line}█")
                    } else if line.is_empty() {
                        " ".to_string()
                    } else {
                        line.clone()
                    };
                    drawer_body = drawer_body.child(
                        div()
                            .font_family(ws.settings.terminal_font_family.clone())
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .whitespace_nowrap()
                            .child(text),
                    );
                }
            } else {
                let start = ws.terminal_lines.len().saturating_sub(12);
                for line in &ws.terminal_lines[start..] {
                    drawer_body = drawer_body.child(
                        div()
                            .font_family(ws.settings.terminal_font_family.clone())
                            .text_size(px(11.0))
                            .text_color(t.text_secondary)
                            .child(line.clone()),
                    );
                }
                drawer_body = drawer_body.child(
                    div()
                        .font_family(ws.settings.terminal_font_family.clone())
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Click to start interactive terminal…")),
                );
            }
        }
        bottom_drawer = bottom_drawer.child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("fleet-news-scroll")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .child(drawer_body),
                ),
        );
    }

    let mut right_main = v_flex()
        .flex_1()
        .size_full()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(lineage_bar);

    if ws.fleet_new_task_open {
        right_main = right_main.child(render_new_task_drawer(ws, cx));
    }

    if !ws.fleet.proposals.is_empty() {
        let mut prop_list = v_flex().w_full();
        for prop in &ws.fleet.proposals {
            prop_list = prop_list.child(render_captain_proposal_card(ws, prop, cx));
        }
        right_main = right_main.child(
            div()
                .id("fleet-proposals-scroll")
                .w_full()
                .max_h(px(200.0))
                .flex_shrink_0()
                .overflow_y_scroll()
                .border_b_1()
                .border_color(t.border_hairline)
                .child(prop_list),
        );
    }

    right_main = right_main
        .child(card_header)
        .child(middle_split)
        .child(
            // Real mouse-draggable horizontal divider for Fleet Bottom Drawer
            div()
                .h(px(5.0))
                .w_full()
                .flex_shrink_0()
                .cursor_row_resize()
                .bg(Rgba { a: 0.0, ..t.bg_panel })
                .hover(|s| s.bg(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &gpui::MouseDownEvent, _win, cx| {
                        let y: f32 = ev.position.y.into();
                        if !this.fleet_news_open {
                            this.fleet_news_open = true;
                            cx.notify();
                        }
                        this.active_resize = Some((
                            crate::ResizeDragTarget::FleetBottomDrawer,
                            y,
                            this.fleet_bottom_height,
                        ));
                    }),
                ),
        )
        .child(bottom_drawer);

    div()
        .flex()
        .flex_row()
        .flex_1()
        .size_full()
        .min_h_0()
        .items_start()
        .overflow_hidden()
        .child(left_sidebar)
        .child(
            // Real mouse-draggable vertical divider for Fleet Left Sidebar
            div()
                .w(px(5.0))
                .h_full()
                .flex_shrink_0()
                .cursor_col_resize()
                .bg(Rgba { a: 0.0, ..t.bg_panel })
                .hover(|s| s.bg(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &gpui::MouseDownEvent, _win, _cx| {
                        let x: f32 = ev.position.x.into();
                        this.active_resize = Some((
                            crate::ResizeDragTarget::FleetLeftSidebar,
                            x,
                            this.fleet_left_width,
                        ));
                    }),
                ),
        )
        .child(right_main)
}

/// Exact v1.1.5 Center-Left Captain / Embedded AI Chat Pane (`chat_subtabs` + Captain Picker OR Chat + Composer)
fn render_v115_captain_chat_pane(
    ws: &NakrothRootWindow,
    live_branch: &str,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let live_branch_owned = live_branch.to_string();

    let mut chat_subtabs = h_flex()
        .h(px(32.0))
        .w_full()
        .flex_shrink_0()
        .px(px(8.0))
        .gap(px(6.0))
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .h(px(26.0))
                .px(px(8.0))
                .gap(px(5.0))
                .rounded(px(5.0))
                .bg(if ws.fleet_captain_picker_open {
                    t.bg_elevated
                } else {
                    Rgba { a: 0.0, ..t.bg_panel }
                })
                .border_1()
                .border_color(if ws.fleet_captain_picker_open {
                    t.accent_danger
                } else {
                    Rgba { a: 0.0, ..t.bg_panel }
                })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .items_center()
                .text_size(px(11.5))
                .text_color(if ws.fleet_captain_picker_open {
                    t.text_primary
                } else {
                    t.text_muted
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.fleet_captain_picker_open = !this.fleet_captain_picker_open;
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("fluxicon/git-branch.svg")
                        .size(px(12.0))
                        .text_color(
                            if ws.fleet.captain_appointed.is_some() || ws.fleet_captain_picker_open {
                                t.accent_danger
                            } else {
                                t.text_muted
                            },
                        ),
                )
                .child(
                    ws.fleet
                        .captain_appointed
                        .clone()
                        .unwrap_or_else(|| "Appoint a Captain".to_string()),
                ),
        );

    for (ti, th) in ws.ai_threads.iter().enumerate().take(3) {
        let active = !ws.fleet_captain_picker_open && ti == ws.active_thread_idx;
        chat_subtabs = chat_subtabs.child(
            h_flex()
                .h(px(26.0))
                .px(px(8.0))
                .gap(px(5.0))
                .rounded(px(5.0))
                .bg(if active { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                .border_1()
                .border_color(if active { t.border_subtle } else { Rgba { a: 0.0, ..t.bg_panel } })
                .cursor_pointer()
                .items_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.fleet_captain_picker_open = false;
                        this.switch_ai_thread(ti);
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(px(3.0))
                        .bg(if active { palette.primary } else { t.text_muted }),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(if active { t.text_primary } else { t.text_secondary })
                        .child(th.title.clone()),
                ),
        );
    }
    chat_subtabs = chat_subtabs
        .child(
            div()
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .text_size(px(12.0))
                .text_color(t.text_secondary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.fleet_captain_picker_open = false;
                        this.create_new_ai_thread(None);
                        cx.notify();
                    }),
                )
                .child("+"),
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
                        this.open_thread_history();
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("fluxicon/clock.svg")
                        .size(px(13.0))
                        .text_color(t.text_muted),
                ),
        );

    if ws.fleet_captain_picker_open {
        let enabled_agents: Vec<_> = ws
            .synced_providers
            .iter()
            .filter(|p| {
                let key = acp_client::sync::agent_key_for_provider(&p.kind);
                p.installed && !ws.settings.disabled_agents.iter().any(|d| d == key)
            })
            .cloned()
            .collect();

        let mut agent_btns = h_flex().w_full().flex_wrap().gap(px(10.0)).items_center();
        if enabled_agents.is_empty() {
            agent_btns = agent_btns.child(
                v_flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_muted)
                            .child(i18n::tr(
                                "No AI agents are currently enabled. Turn on an agent under Settings › AI Agents first.",
                            )),
                    )
                    .child(
                        div()
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.open_settings_tab(crate::crash::SettingsTab::AiAgentsAndAcp);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Open Settings › AI Agents")),
                    ),
            );
        } else {
            for ag in enabled_agents {
                let kind_c = ag.kind.clone();
                let disp = ag.display_name.clone();
                let branch_c = live_branch_owned.clone();
                let is_cur = ws
                    .fleet
                    .captain_appointed
                    .as_deref()
                    .is_some_and(|c| c.contains(&disp));
                agent_btns = agent_btns.child(
                    h_flex()
                        .h(px(36.0))
                        .px(px(14.0))
                        .gap(px(9.0))
                        .rounded(px(7.0))
                        .bg(if is_cur { palette.subtle_bg } else { t.bg_elevated })
                        .border_1()
                        .border_color(if is_cur { palette.primary } else { t.border_subtle })
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary).bg(t.bg_popover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                let label = format!("{disp} · Captain");
                                this.fleet.appoint_captain(&label);
                                this.sync_provider_environment(kind_c.clone());
                                this.fleet_captain_picker_open = false;
                                this.fleet_decision_log.push((
                                    "Captain Appointed".into(),
                                    format!("{label} coordinating {branch_c}"),
                                ));
                                this.record_fleet_ledger_event(
                                    None,
                                    "User",
                                    "captain_appointed",
                                    &format!("Appointed {label} coordinating `{branch_c}`"),
                                );
                                this.play_mascot_chime(ChimeEvent::TurnDone);
                                cx.notify();
                            }),
                        )
                        .child(crate::settings_agents::render_colored_agent_logo(&ag.kind, 20.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(ag.display_name),
                        ),
                );
            }
        }

        v_flex()
            .flex_1()
            .h_full()
            .min_h_0()
            .bg(t.bg_editor)
            .overflow_hidden()
            .child(chat_subtabs)
            .child(
                v_flex()
                    .flex_1()
                    .w_full()
                    .px(px(36.0))
                    .justify_center()
                    .gap(px(14.0))
                    .child(
                        h_flex()
                            .gap(px(9.0))
                            .items_center()
                            .child(
                                svg()
                                    .path("fluxicon/git-branch.svg")
                                    .size(px(16.0))
                                    .text_color(t.accent_danger),
                            )
                            .child(
                                div()
                                    .text_size(px(17.0))
                                    .text_color(t.text_primary)
                                    .child(i18n::tr("Appoint a Captain")),
                            ),
                    )
                    .child(
                        div()
                            .max_w(px(520.0))
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(t.text_secondary)
                            .child(i18n::tr(
                                "Give it a goal and it splits the work into Tasks, starts them, and reports back. It writes no code itself.",
                            )),
                    )
                    .child(agent_btns),
            )
    } else {
        v_flex()
            .flex_1()
            .h_full()
            .min_h_0()
            .bg(t.bg_editor)
            .overflow_hidden()
            .child(chat_subtabs)
            .child(render_companion_bar_interactive(ws, cx))
            .child(render_transcript_body(ws, cx))
            .child(render_composer_box(ws, cx))
    }
}

/// Focused Worktree Task Chat + Direct Intervention Composer inside the v1.1.5 Center-Left pane
fn render_focused_task_chat_pane(
    ws: &NakrothRootWindow,
    task: &FleetTaskNode,
    live_branch: &str,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let tid_fix = task.id.clone();
    let tid_focus = task.id.clone();
    let tid_send = task.id.clone();
    let composer_focused = ws.input_target == InputTarget::FleetTaskComposer
        && ws.fleet_focused_task_id.as_deref() == Some(task.id.as_str());
    let draft_text = ws
        .fleet_task_drafts
        .get(&task.id)
        .cloned()
        .unwrap_or_default();

    let mut col = v_flex()
        .flex_1()
        .h_full()
        .min_h_0()
        .bg(t.bg_editor)
        .overflow_hidden();

    if let RadarStatus::Conflicts(files) = &task.radar {
        col = col.child(
            h_flex()
                .w_full()
                .flex_shrink_0()
                .px(px(10.0))
                .py(px(6.0))
                .justify_between()
                .items_center()
                .bg(rgba(0x991B1B33))
                .border_b_1()
                .border_color(t.accent_danger)
                .child(
                    div()
                        .flex_1()
                        .text_size(px(10.5))
                        .text_color(t.accent_danger)
                        .child(format!("Conflicts vs {live_branch}: {}", files.join(", "))),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.5))
                        .rounded(px(4.0))
                        .bg(t.accent_danger)
                        .cursor_pointer()
                        .text_size(px(10.0))
                        .text_color(t.bg_void)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.ask_fleet_task_fix_conflicts(&tid_fix);
                                cx.notify();
                            }),
                        )
                        .child("Ask Fix"),
                ),
        );
    } else if let Some(err) = &task.error_message {
        col = col.child(
            div()
                .w_full()
                .flex_shrink_0()
                .px(px(10.0))
                .py(px(6.0))
                .bg(rgba(0x991B1B26))
                .border_b_1()
                .border_color(t.accent_danger)
                .text_size(px(10.5))
                .text_color(t.accent_danger)
                .child(err.clone()),
        );
    }

    let mut feed = v_flex().w_full().p(px(10.0)).gap(px(6.0));
    feed = feed.child(
        div()
            .text_size(px(9.5))
            .text_color(t.text_muted)
            .child(format!("Worktree: {}", task.worktree_path.display())),
    );
    for entry in task.chat_log.iter().rev().take(24).rev() {
        let is_agent = entry.role != "user" && entry.role != "system";
        let (badge_lbl, badge_col, box_bg) = match entry.role.as_str() {
            "user" => ("You", palette.primary, palette.subtle_bg),
            "system" => ("Fleet", t.accent_secondary, t.bg_panel),
            _ => (task.agent_key.as_str(), t.accent_emerald, t.bg_panel),
        };
        let mut msg_card = v_flex()
            .w_full()
            .p(px(8.0))
            .gap(px(3.0))
            .rounded(px(5.0))
            .bg(box_bg)
            .border_1()
            .border_color(t.border_hairline)
            .child(
                h_flex()
                    .justify_between()
                    .child(div().text_size(px(10.0)).text_color(badge_col).child(badge_lbl.to_string()))
                    .child(div().text_size(px(9.5)).text_color(t.text_muted).child(entry.timestamp.clone())),
            );
        if is_agent {
            msg_card = msg_card.child(render_rich_assistant_markdown(&entry.text, ws, cx));
        } else {
            msg_card = msg_card.child(
                div()
                    .text_size(px(11.5))
                    .text_color(t.text_primary)
                    .child(entry.text.clone()),
            );
        }
        feed = feed.child(msg_card);
    }

    let tail = &task.output_lines[task.output_lines.len().saturating_sub(14)..];
    let current_run = tail.rsplit(String::is_empty).next().unwrap_or_default();
    if task.phase == TaskPhase::Working && !current_run.is_empty() {
        let live_tail = current_run.join("\n");
        feed = feed.child(
            v_flex()
                .w_full()
                .p(px(8.0))
                .gap(px(3.0))
                .rounded(px(5.0))
                .bg(t.bg_void)
                .border_1()
                .border_color(palette.primary)
                .child(div().text_size(px(9.5)).text_color(palette.primary).child("● LIVE WORKER OUTPUT"))
                .child(
                    div()
                        .font_family(ws.settings.terminal_font_family.clone())
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .child(live_tail),
                ),
        );
    }

    let feed_scroll = div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_col()
        .child(
            div()
                .id(gpui::SharedString::from(format!("fleet-task-feed-{}", task.id)))
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .child(feed),
        );

    let composer = h_flex()
        .w_full()
        .flex_shrink_0()
        .p(px(8.0))
        .gap(px(6.0))
        .items_center()
        .bg(t.bg_panel)
        .border_t_1()
        .border_color(t.border_hairline)
        .child(
            div()
                .flex_1()
                .min_h(px(30.0))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(if composer_focused { palette.primary } else { t.border_subtle })
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.fleet_focused_task_id = Some(tid_focus.clone());
                        this.input_target = InputTarget::FleetTaskComposer;
                        cx.notify();
                    }),
                )
                .text_size(px(11.0))
                .text_color(if draft_text.is_empty() {
                    t.text_muted
                } else {
                    t.text_primary
                })
                .child(if draft_text.is_empty() {
                    if composer_focused {
                        format!("│ Send follow-up to {} inside this worktree…", task.agent_key)
                    } else {
                        format!("Send follow-up to {} inside this worktree…", task.agent_key)
                    }
                } else if composer_focused {
                    format!("{draft_text}│")
                } else {
                    draft_text
                }),
        )
        .child(
            div()
                .h(px(30.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(palette.primary)
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(t.bg_void)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        let msg = this
                            .fleet_task_drafts
                            .remove(&tid_send)
                            .unwrap_or_default();
                        if !msg.trim().is_empty() {
                            this.send_fleet_task_followup(&tid_send, &msg);
                        }
                        cx.notify();
                    }),
                )
                .child("Send"),
        );

    col.child(feed_scroll).child(composer)
}

/// Multi-column pinned task column wrapper (used only when user explicitly pins >=2 tasks & chooses 2–3 cols)
fn render_pinned_task_column(
    ws: &NakrothRootWindow,
    task: &FleetTaskNode,
    live_branch: &str,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let st_col = phase_color(task.phase, t, palette.primary);
    let tid_next = task.id.clone();
    let tid_unpin = task.id.clone();
    let next_lbl = task.phase.next_action_label(&task.radar);

    v_flex()
        .flex_1()
        .min_w(px(260.0))
        .h_full()
        .min_h_0()
        .rounded(px(6.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border_subtle)
        .overflow_hidden()
        .child(
            h_flex()
                .h(px(32.0))
                .w_full()
                .flex_shrink_0()
                .px(px(8.0))
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(t.border_hairline)
                .child(
                    h_flex()
                        .gap(px(5.0))
                        .items_center()
                        .overflow_hidden()
                        .child(div().text_size(px(10.5)).text_color(st_col).child(task.phase.glyph()))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(task.title.clone()),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .items_center()
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .bg(st_col)
                                .cursor_pointer()
                                .text_size(px(9.5))
                                .text_color(t.bg_void)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.execute_fleet_task_next_action(&tid_next);
                                        cx.notify();
                                    }),
                                )
                                .child(next_lbl),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .bg(t.bg_editor)
                                .cursor_pointer()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.fleet.toggle_pin_task(&tid_unpin);
                                        this.persist_fleet_ledger();
                                        cx.notify();
                                    }),
                                )
                                .child("×"),
                        ),
                ),
        )
        .child(render_focused_task_chat_pane(ws, task, live_branch, cx))
}

/// Real `[+ Task]` inline worktree creation drawer
fn render_new_task_drawer(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let title_focused = ws.input_target == InputTarget::FleetNewTaskTitle;
    let prompt_focused = ws.input_target == InputTarget::FleetNewTaskPrompt;
    let slug_preview = git_ops::sanitize_branch_slug(if ws.fleet_new_task_title.trim().is_empty() {
        "new-task"
    } else {
        &ws.fleet_new_task_title
    });

    let agents = ["claude", "agy", "opencode", "omp", "codex", "gemini", "pi", "gh"];
    let mut agent_row = h_flex().gap(px(5.0)).flex_wrap().items_center();
    for ag in agents {
        let active = ws.fleet_new_task_agent == ag;
        let ag_s = ag.to_string();
        agent_row = agent_row.child(
            div()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .bg(if active { palette.subtle_bg } else { t.bg_editor })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .text_size(px(10.5))
                .text_color(if active { palette.primary } else { t.text_secondary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.fleet_new_task_agent = ag_s.clone();
                        cx.notify();
                    }),
                )
                .child(ag),
        );
    }

    v_flex()
        .w_full()
        .flex_shrink_0()
        .px(px(14.0))
        .py(px(10.0))
        .gap(px(7.0))
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(palette.primary)
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child("New Isolated Worktree Task"),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .bg(t.bg_editor)
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(format!("⎇ task/{slug_preview}")),
                        ),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.fleet_new_task_open = false;
                                this.input_target = InputTarget::None;
                                cx.notify();
                            }),
                        )
                        .child("×"),
                ),
        )
        .child(agent_row)
        .child(
            div()
                .w_full()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(if title_focused { palette.primary } else { t.border_subtle })
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::FleetNewTaskTitle;
                        cx.notify();
                    }),
                )
                .text_size(px(11.5))
                .text_color(if ws.fleet_new_task_title.is_empty() {
                    t.text_muted
                } else {
                    t.text_primary
                })
                .child(if ws.fleet_new_task_title.is_empty() {
                    if title_focused {
                        "│ Task title (e.g. Fix auth middleware)...".to_string()
                    } else {
                        "Task title (e.g. Fix auth middleware)...".to_string()
                    }
                } else if title_focused {
                    format!("{}│", ws.fleet_new_task_title)
                } else {
                    ws.fleet_new_task_title.clone()
                }),
        )
        .child(
            div()
                .w_full()
                .min_h(px(40.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(if prompt_focused { palette.primary } else { t.border_subtle })
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::FleetNewTaskPrompt;
                        cx.notify();
                    }),
                )
                .text_size(px(11.5))
                .text_color(if ws.fleet_new_task_prompt.is_empty() {
                    t.text_muted
                } else {
                    t.text_primary
                })
                .child(if ws.fleet_new_task_prompt.is_empty() {
                    if prompt_focused {
                        "│ Exact prompt for the CLI agent inside this isolated worktree (Enter to create & run)...".to_string()
                    } else {
                        "Exact prompt for the CLI agent inside this isolated worktree...".to_string()
                    }
                } else if prompt_focused {
                    format!("{}│", ws.fleet_new_task_prompt)
                } else {
                    ws.fleet_new_task_prompt.clone()
                }),
        )
        .when(!ws.fleet_new_task_error.is_empty(), |el| {
            el.child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.accent_danger)
                    .child(ws.fleet_new_task_error.clone()),
            )
        })
        .child(
            h_flex()
                .justify_end()
                .gap(px(8.0))
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(5.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.fleet_new_task_open = false;
                                this.input_target = InputTarget::None;
                                cx.notify();
                            }),
                        )
                        .child("Cancel"),
                )
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(5.0))
                        .rounded(px(5.0))
                        .bg(palette.primary)
                        .cursor_pointer()
                        .text_size(px(11.0))
                        .text_color(t.bg_void)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.submit_fleet_new_task_form();
                                cx.notify();
                            }),
                        )
                        .child("Create Worktree & Run"),
                ),
        )
}

/// Real Captain `<fleet_proposal>` approval card (only shown when Captain actually emits a proposal)
fn render_captain_proposal_card(
    ws: &NakrothRootWindow,
    prop: &fleet_core::CaptainProposal,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let pid_all = prop.id.clone();
    let pid_dismiss = prop.id.clone();
    let pending_n = prop
        .rows
        .iter()
        .filter(|r| matches!(r.status, ProposalRowStatus::Pending | ProposalRowStatus::Failed))
        .count();

    let mut card = v_flex()
        .w_full()
        .px(px(12.0))
        .py(px(8.0))
        .gap(px(6.0))
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.accent_secondary)
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .bg(t.accent_secondary)
                                .text_size(px(9.5))
                                .text_color(t.bg_void)
                                .child("CAPTAIN PROPOSAL"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(prop.goal.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(prop.created_at.clone()),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .when(pending_n > 0, |el| {
                            el.child(
                                div()
                                    .px(px(9.0))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .bg(t.accent_emerald)
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .text_color(t.bg_void)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            this.approve_all_captain_proposal(&pid_all);
                                            cx.notify();
                                        }),
                                    )
                                    .child(format!("Approve All ({pending_n})")),
                            )
                        })
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.dismiss_captain_proposal(&pid_dismiss);
                                        cx.notify();
                                    }),
                                )
                                .child("Dismiss"),
                        ),
                ),
        );

    for (r_idx, row) in prop.rows.iter().enumerate() {
        let pid_app = prop.id.clone();
        let pid_rej = prop.id.clone();
        let pid_cycle = prop.id.clone();
        let st_col = match row.status {
            ProposalRowStatus::Pending => t.accent_secondary,
            ProposalRowStatus::Running => palette.primary,
            ProposalRowStatus::Approved => t.accent_emerald,
            ProposalRowStatus::Rejected => t.text_muted,
            ProposalRowStatus::Failed => t.accent_danger,
        };
        let st_lbl = match row.status {
            ProposalRowStatus::Pending => "Pending",
            ProposalRowStatus::Running => "Spawning…",
            ProposalRowStatus::Approved => "Approved",
            ProposalRowStatus::Rejected => "Rejected",
            ProposalRowStatus::Failed => "Failed",
        };
        card = card.child(
            h_flex()
                .w_full()
                .px(px(8.0))
                .py(px(5.0))
                .gap(px(8.0))
                .justify_between()
                .items_center()
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_primary)
                                        .child(row.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(format!("⎇ task/{}", row.branch_slug)),
                                )
                                .child(
                                    div()
                                        .px(px(5.0))
                                        .py(px(1.0))
                                        .rounded(px(3.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .text_size(px(9.5))
                                        .text_color(palette.primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                let cycle = [
                                                    "claude", "agy", "opencode", "omp", "codex",
                                                    "gemini", "pi",
                                                ];
                                                if let Some(r) = this
                                                    .fleet
                                                    .proposals
                                                    .iter_mut()
                                                    .find(|p| p.id == pid_cycle)
                                                    .and_then(|p| p.rows.get_mut(r_idx))
                                                {
                                                    let cur = cycle
                                                        .iter()
                                                        .position(|k| *k == r.agent_key)
                                                        .unwrap_or(0);
                                                    r.agent_key =
                                                        cycle[(cur + 1) % cycle.len()].to_string();
                                                    cx.notify();
                                                }
                                            }),
                                        )
                                        .child(format!("agent: {}", row.agent_key)),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .text_size(px(10.0))
                                .text_color(if row.error.is_some() {
                                    t.accent_danger
                                } else {
                                    t.text_muted
                                })
                                .child(row.error.clone().unwrap_or_else(|| row.prompt.clone())),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(5.0))
                        .items_center()
                        .flex_shrink_0()
                        .child(div().text_size(px(10.0)).text_color(st_col).child(st_lbl))
                        .when(
                            matches!(row.status, ProposalRowStatus::Pending | ProposalRowStatus::Failed),
                            |el| {
                                el.child(
                                    div()
                                        .px(px(7.0))
                                        .py(px(2.5))
                                        .rounded(px(4.0))
                                        .bg(palette.primary)
                                        .cursor_pointer()
                                        .text_size(px(10.0))
                                        .text_color(t.bg_void)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.approve_captain_proposal_row(&pid_app, r_idx);
                                                cx.notify();
                                            }),
                                        )
                                        .child(if row.status == ProposalRowStatus::Failed {
                                            "Retry"
                                        } else {
                                            "Approve"
                                        }),
                                )
                                .child(
                                    div()
                                        .px(px(7.0))
                                        .py(px(2.5))
                                        .rounded(px(4.0))
                                        .bg(t.bg_elevated)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.reject_captain_proposal_row(&pid_rej, r_idx);
                                                cx.notify();
                                            }),
                                        )
                                        .child("Reject"),
                                )
                            },
                        ),
                ),
        );
    }

    card
}

fn close_right_pane_btn(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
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
                this.fleet_right_pane = None;
                cx.notify();
            }),
        )
        .child(svg().path("fluxicon/x.svg").size(px(12.0)).text_color(t.text_muted))
}

/// Exact v1.1.5 Side-by-Side Formation Sub-View (`Hub` | `Fan` | `Tree` | `Card`)
fn render_fleet_formation_pane(
    ws: &NakrothRootWindow,
    live_branch: &str,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let mode_pill = |kind: FleetFormationLayout, label: &'static str, cx: &mut Context<NakrothRootWindow>| {
        let active = ws.fleet.layout == kind;
        div()
            .px(px(8.0))
            .py(px(2.0))
            .rounded(px(4.0))
            .bg(if active { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_elevated))
            .text_size(px(11.5))
            .text_color(if active { t.text_primary } else { t.text_muted })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.fleet.layout = kind;
                    this.persist_fleet_ledger();
                    cx.notify();
                }),
            )
            .child(label)
    };

    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };

    let subheader = h_flex()
        .h(px(34.0))
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(panel_bg)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Formation")))
                .child(mode_pill(FleetFormationLayout::Hub, "Hub", cx))
                .child(mode_pill(FleetFormationLayout::Fan, "Fan", cx))
                .child(mode_pill(FleetFormationLayout::Tree, "Tree", cx))
                .child(mode_pill(FleetFormationLayout::Card, "Card", cx))
                .child(
                    div()
                        .pl(px(4.0))
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(format!("{} Tasks", ws.fleet.tasks.len())),
                ),
        )
        .child(close_right_pane_btn(ws, cx));

    let body = match ws.fleet.layout {
        FleetFormationLayout::Hub => {
            if ws.fleet.tasks.is_empty() {
                v_flex()
                    .flex_1()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .child(
                        v_flex()
                            .w(px(164.0))
                            .py(px(12.0))
                            .px(px(14.0))
                            .rounded(px(10.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(t.text_primary)
                                    .child(format!("⎇ {}", ws.project_name)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(format!("{live_branch} · 0 tasks")),
                            ),
                    )
            } else {
                let snap = compute_formation_layout(&ws.fleet, 440.0, 380.0);
                let mut canvas = div().relative().flex_1().size_full().overflow_hidden();
                for node in snap.nodes {
                    let is_hub = node.is_hub_root;
                    let nid = node.id.clone();
                    let sub_lbl = if is_hub {
                        format!("{live_branch} · {} tasks", ws.fleet.tasks.len())
                    } else {
                        ws.fleet
                            .tasks
                            .iter()
                            .find(|tk| tk.id == nid)
                            .map(|tk| format!("⎇ {}", tk.branch_name))
                            .unwrap_or_else(|| nid.clone())
                    };
                    canvas = canvas.child(
                        v_flex()
                            .absolute()
                            .left(px(node.pos.x.max(10.0)))
                            .top(px(node.pos.y.max(10.0)))
                            .w(px(node.pos.width.min(168.0)))
                            .p(px(10.0))
                            .rounded(px(8.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(if is_hub { t.border_focus } else { t.border_subtle })
                            .items_center()
                            .gap(px(2.0))
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    if is_hub {
                                        this.fleet_focused_task_id = None;
                                    } else {
                                        this.fleet.focus_task(&nid);
                                        this.fleet_focused_task_id = Some(nid.clone());
                                        this.fleet_captain_picker_open = false;
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(div().text_size(px(12.0)).text_color(t.text_primary).child(node.label))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(t.text_muted)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(sub_lbl),
                            ),
                    );
                }
                canvas
            }
        }
        FleetFormationLayout::Fan => {
            let mut fan = v_flex().flex_1().w_full().p(px(16.0)).gap(px(14.0)).child(
                h_flex()
                    .w_full()
                    .gap(px(10.0))
                    .items_center()
                    .child(div().w(px(24.0)).h(px(2.0)).bg(t.text_muted))
                    .child(
                        div()
                            .size(px(10.0))
                            .rounded(px(5.0))
                            .border_2()
                            .border_color(palette.primary),
                    )
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child("· · · · · · · · · · · · · · · · · · · · · · · · · ·"),
                    )
                    .child(
                        v_flex()
                            .items_end()
                            .child(div().text_size(px(12.0)).text_color(t.text_primary).child(live_branch.to_string()))
                            .child(div().text_size(px(10.5)).text_color(t.text_muted).child("IntegrationSpine")),
                    ),
            );
            for task in &ws.fleet.tasks {
                let tid = task.id.clone();
                fan = fan.child(
                    h_flex()
                        .pl(px(28.0))
                        .gap(px(10.0))
                        .items_center()
                        .child(div().w(px(24.0)).h(px(2.0)).bg(palette.primary))
                        .child(
                            h_flex()
                                .flex_1()
                                .p(px(8.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .justify_between()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.fleet.focus_task(&tid);
                                        this.fleet_focused_task_id = Some(tid.clone());
                                        this.fleet_captain_picker_open = false;
                                        cx.notify();
                                    }),
                                )
                                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(task.title.clone()))
                                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(task.branch_name.clone())),
                        ),
                );
            }
            fan
        }
        FleetFormationLayout::Tree => {
            let mut tree = v_flex().flex_1().w_full().p(px(16.0)).gap(px(8.0)).child(
                div()
                    .w(px(172.0))
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_subtle)
                    .text_size(px(12.0))
                    .text_color(t.text_primary)
                    .child(format!("⎇ {live_branch} (root)")),
            );
            for task in &ws.fleet.tasks {
                let tid = task.id.clone();
                tree = tree.child(
                    h_flex()
                        .pl(px(20.0))
                        .gap(px(8.0))
                        .items_center()
                        .child(div().text_size(px(12.0)).text_color(palette.primary).child("└─"))
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(palette.primary))
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.fleet.focus_task(&tid);
                                        this.fleet_focused_task_id = Some(tid.clone());
                                        this.fleet_captain_picker_open = false;
                                        cx.notify();
                                    }),
                                )
                                .child(format!("{} ({})", task.title, task.branch_name)),
                        ),
                );
            }
            tree
        }
        FleetFormationLayout::Card => {
            let mut grid = h_flex()
                .flex_1()
                .w_full()
                .p(px(18.0))
                .gap(px(12.0))
                .flex_wrap()
                .items_start()
                .child(
                    v_flex()
                        .w(px(140.0))
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .gap(px(4.0))
                        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(format!("⎇ {live_branch}")))
                        .child(div().text_size(px(11.0)).text_color(t.text_muted).child("base")),
                );
            for task in &ws.fleet.tasks {
                let tid = task.id.clone();
                grid = grid.child(
                    v_flex()
                        .w(px(156.0))
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .gap(px(4.0))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.fleet.focus_task(&tid);
                                this.fleet_focused_task_id = Some(tid.clone());
                                this.fleet_captain_picker_open = false;
                                cx.notify();
                            }),
                        )
                        .child(div().text_size(px(12.0)).text_color(t.text_primary).child(task.title.clone()))
                        .child(div().text_size(px(10.5)).text_color(t.text_muted).child(task.branch_name.clone())),
                );
            }
            grid
        }
    };

    v_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .bg(panel_bg)
        .overflow_hidden()
        .child(subheader)
        .child(body)
}

/// Exact v1.1.5 Decision Log Sub-View wired to real SQLite + Captain/User decisions
fn render_fleet_decision_log_pane(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };
    let subheader = h_flex()
        .h(px(32.0))
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(panel_bg)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Decision log")))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Coordination only · Integration and approvals require a human")),
                ),
        )
        .child(close_right_pane_btn(ws, cx));

    let mut body = v_flex().w_full().p(px(14.0)).gap(px(8.0));
    if ws.fleet.decision_log.is_empty() && ws.fleet_decision_log.is_empty() {
        body = body.child(
            div()
                .text_size(px(12.5))
                .text_color(t.text_muted)
                .child(i18n::tr("No decisions yet")),
        );
    } else {
        for dec in ws.fleet.decision_log.iter().rev().take(24) {
            body = body.child(
                v_flex()
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_hairline)
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_primary)
                            .child(format!("{} · {}", dec.actor, dec.kind)),
                    )
                    .child(div().text_size(px(11.0)).text_color(t.text_muted).child(dec.summary.clone())),
            );
        }
        for (title, detail) in ws.fleet_decision_log.iter().rev().take(12) {
            body = body.child(
                v_flex()
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_hairline)
                    .gap(px(2.0))
                    .child(div().text_size(px(12.0)).text_color(t.text_primary).child(title.clone()))
                    .child(div().text_size(px(11.0)).text_color(t.text_muted).child(detail.clone())),
            );
        }
    }

    v_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .bg(panel_bg)
        .overflow_hidden()
        .child(subheader)
        .child(
            div()
                .id("fleet-decisions-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .child(body),
        )
}

/// Exact v1.1.5 Vertical-Stacked Changes + Diff Drawer (supports BOTH focused Task worktree diff & Integration repo diff)
fn render_fleet_changes_pane(
    ws: &NakrothRootWindow,
    focused_task: Option<&FleetTaskNode>,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };
    let elev_bg = Rgba { a: 1.0, ..t.bg_elevated };
    let edit_bg = Rgba { a: 1.0, ..t.bg_editor };

    if let Some(task) = focused_task {
        let tid_ref = task.id.clone();
        let tid_int = task.id.clone();
        let wt_root = task.worktree_path.clone();

        let subheader = h_flex()
            .h(px(34.0))
            .w_full()
            .flex_shrink_0()
            .px(px(12.0))
            .justify_between()
            .items_center()
            .bg(panel_bg)
            .border_b_1()
            .border_color(t.border_hairline)
            .child(
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(svg().path("fluxicon/diff.svg").size(px(12.5)).text_color(palette.primary))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .child(format!("{} · Changes", task.branch_name)),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .bg(elev_bg)
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(9.5))
                            .text_color(t.text_secondary)
                            .child(format!("{}", task.changed_files.len())),
                    ),
            )
            .child(close_right_pane_btn(ws, cx));

        let toolbar = h_flex()
            .h(px(32.0))
            .w_full()
            .flex_shrink_0()
            .px(px(10.0))
            .gap(px(6.0))
            .items_center()
            .bg(panel_bg)
            .border_b_1()
            .border_color(t.border_hairline)
            .child(
                div()
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded(px(4.0))
                    .bg(elev_bg)
                    .border_1()
                    .border_color(t.border_subtle)
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary))
                    .flex()
                    .items_center()
                    .text_size(px(10.0))
                    .text_color(t.text_primary)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.refresh_fleet_task_diff(&tid_ref);
                            cx.notify();
                        }),
                    )
                    .child("Refresh Diff"),
            )
            .child(
                div()
                    .h(px(22.0))
                    .px(px(8.0))
                    .rounded(px(4.0))
                    .bg(t.accent_emerald)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .text_size(px(10.0))
                    .text_color(t.bg_void)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            let _ = this.integrate_fleet_task(&tid_int);
                            cx.notify();
                        }),
                    )
                    .child("Safe Integrate"),
            );

        let mut file_rows = v_flex().w_full().p(px(6.0)).gap(px(2.0));
        if task.changed_files.is_empty() {
            file_rows = file_rows.child(
                div()
                    .p(px(10.0))
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child("No changed files in this worktree yet."),
            );
        } else {
            for (rel, add_n, del_n) in task.changed_files.iter().take(60) {
                let full_p = wt_root.join(rel);
                file_rows = file_rows.child(
                    h_flex()
                        .h(px(25.0))
                        .w_full()
                        .px(px(8.0))
                        .gap(px(6.0))
                        .justify_between()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(elev_bg))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                if full_p.is_file() {
                                    this.mode = WorkspaceMode::Editor;
                                    this.open_path_in_editor(full_p.clone(), None);
                                    cx.notify();
                                }
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.0))
                                .text_color(t.text_primary)
                                .child(rel.clone()),
                        )
                        .child(
                            h_flex()
                                .gap(px(4.0))
                                .flex_shrink_0()
                                .child(div().text_size(px(9.5)).text_color(t.accent_emerald).child(format!("+{add_n}")))
                                .child(div().text_size(px(9.5)).text_color(palette.primary).child(format!("−{del_n}"))),
                        ),
                );
            }
        }

        let mut diff_lines = v_flex().w_full().py(px(4.0));
        if task.diff_preview.trim().is_empty() {
            diff_lines = diff_lines.child(
                div()
                    .p(px(12.0))
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child("Click Refresh Diff to inspect worktree changes."),
            );
        } else {
            for (ln, line) in task.diff_preview.lines().take(240).enumerate() {
                let is_hunk = line.starts_with("@@");
                let is_add = line.starts_with('+') && !line.starts_with("+++");
                let is_del = line.starts_with('-') && !line.starts_with("---");
                let row_bg = if is_add {
                    rgba(0x10b98120)
                } else if is_del {
                    rgba(0xe11d4822)
                } else if is_hunk {
                    elev_bg
                } else {
                    edit_bg
                };
                let txt_col = if is_add {
                    t.accent_emerald
                } else if is_del {
                    palette.primary
                } else if is_hunk {
                    t.accent_secondary
                } else {
                    t.text_secondary
                };
                diff_lines = diff_lines.child(
                    h_flex()
                        .min_h(px(19.0))
                        .w_full()
                        .px(px(8.0))
                        .gap(px(8.0))
                        .bg(row_bg)
                        .items_center()
                        .child(
                            div()
                                .w(px(26.0))
                                .flex_shrink_0()
                                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                .text_size(px(9.5))
                                .text_color(t.text_muted)
                                .child(format!("{}", ln + 1)),
                        )
                        .child(
                            div()
                                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                                .text_size(px(10.5))
                                .whitespace_nowrap()
                                .text_color(txt_col)
                                .child(line.to_string()),
                        ),
                );
            }
        }

        return v_flex()
            .flex_1()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .bg(panel_bg)
            .child(subheader)
            .child(toolbar)
            .child(
                div()
                    .id(gpui::SharedString::from(format!("fleet-wt-files-{}", task.id)))
                    .w_full()
                    .h(px(180.0))
                    .flex_shrink_0()
                    .overflow_y_scroll()
                    .bg(panel_bg)
                    .border_b_1()
                    .border_color(t.border_hairline)
                    .child(file_rows),
            )
            .child(
                div()
                    .id(gpui::SharedString::from(format!("fleet-wt-diff-{}", task.id)))
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_scroll()
                    .bg(edit_bg)
                    .child(diff_lines),
            );
    }

    // Integration Repo Changes Pane (Exact v1.1.5!)
    let subheader = h_flex()
        .h(px(34.0))
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(panel_bg)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .child(svg().path("fluxicon/diff.svg").size(px(12.5)).text_color(palette.primary))
                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Changed Files & Diff")))
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(elev_bg)
                        .font_family(crate::resolved_mono_font("JetBrains Mono"))
                        .text_size(px(9.5))
                        .text_color(t.text_secondary)
                        .child(format!("{}", ws.git_changes.len())),
                ),
        )
        .child(close_right_pane_btn(ws, cx));

    let toolbar = h_flex()
        .h(px(32.0))
        .w_full()
        .flex_shrink_0()
        .px(px(10.0))
        .gap(px(6.0))
        .items_center()
        .bg(panel_bg)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .h(px(22.0))
                .px(px(7.0))
                .gap(px(4.0))
                .rounded(px(4.0))
                .bg(elev_bg)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .items_center()
                .text_size(px(10.0))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.refresh_git_state();
                        if let Some(sel) = this.fleet_changes_selected.clone() {
                            this.load_fleet_change_diff(&sel);
                        } else if let Some(first) = this.git_changes.first().map(|g| g.path.clone()) {
                            this.load_fleet_change_diff(&first);
                        }
                        cx.notify();
                    }),
                )
                .child(svg().path("fluxicon/refresh-cw.svg").size(px(10.0)).text_color(t.text_secondary))
                .child(i18n::tr("HEAD · Uncommitted")),
        )
        .child(
            div()
                .h(px(22.0))
                .px(px(7.0))
                .rounded(px(4.0))
                .bg(if ws.fleet_ignore_ws { palette.subtle_bg } else { elev_bg })
                .border_1()
                .border_color(if ws.fleet_ignore_ws { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(10.0))
                .text_color(if ws.fleet_ignore_ws { t.text_primary } else { t.text_secondary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.fleet_ignore_ws = !this.fleet_ignore_ws;
                        if let Some(sel) = this.fleet_changes_selected.clone() {
                            this.load_fleet_change_diff(&sel);
                        }
                        cx.notify();
                    }),
                )
                .child(i18n::tr("Ignore WS")),
        );

    let mut file_rows = v_flex().w_full().p(px(6.0)).gap(px(2.0));
    if ws.git_changes.is_empty() {
        file_rows = file_rows.child(
            div()
                .p(px(10.0))
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(i18n::tr("Working tree clean — no uncommitted changes.")),
        );
    } else {
        for entry in ws.git_changes.iter().take(60) {
            let rel = entry.path.clone();
            let rel_open = entry.path.clone();
            let active = ws.fleet_changes_selected.as_deref() == Some(rel.as_str());
            let (badge, col) = match (entry.staged, entry.working) {
                (Some(git_ui::GitFileStatus::Deleted), _)
                | (_, Some(git_ui::GitFileStatus::Deleted)) => ("D", t.accent_danger),
                (Some(git_ui::GitFileStatus::Untracked), _)
                | (_, Some(git_ui::GitFileStatus::Untracked))
                | (Some(git_ui::GitFileStatus::Added), _)
                | (_, Some(git_ui::GitFileStatus::Added)) => ("U", t.accent_emerald),
                _ => ("M", t.accent_secondary),
            };
            let normalized = entry.path.replace('\\', "/");
            let (fname, dir_part) = match normalized.rsplit_once('/') {
                Some((d, f)) => (f.to_string(), d.to_string()),
                None => (normalized, String::new()),
            };
            file_rows = file_rows.child(
                h_flex()
                    .h(px(26.0))
                    .w_full()
                    .min_w_0()
                    .px(px(8.0))
                    .gap(px(6.0))
                    .rounded(px(5.0))
                    .bg(if active { palette.subtle_bg } else { Rgba { a: 0.0, ..panel_bg } })
                    .border_1()
                    .border_color(if active { palette.primary } else { Rgba { a: 0.0, ..panel_bg } })
                    .cursor_pointer()
                    .hover(|s| s.bg(elev_bg))
                    .items_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.load_fleet_change_diff(&rel);
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .w(px(14.0))
                            .flex_shrink_0()
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(10.0))
                            .text_color(col)
                            .child(badge),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .max_w(px(160.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .child(fname),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(9.5))
                            .text_color(t.text_muted)
                            .child(dir_part),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(3.0))
                            .bg(elev_bg)
                            .text_size(px(9.0))
                            .text_color(t.text_secondary)
                            .hover(|s| s.text_color(palette.primary))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    let pb = std::path::PathBuf::from(&this.project_path).join(&rel_open);
                                    if pb.is_file() {
                                        this.open_path_in_editor(pb, None);
                                        this.mode = WorkspaceMode::Editor;
                                        cx.notify();
                                    }
                                }),
                            )
                            .child(i18n::tr("Open")),
                    ),
            );
        }
    }

    let file_list_pane = div()
        .id("fleet-diff-files-scroll")
        .w_full()
        .h(px(210.0))
        .flex_shrink_0()
        .overflow_y_scroll()
        .bg(panel_bg)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(file_rows);

    let sel_file = ws.fleet_changes_selected.clone();
    let diff_header = h_flex()
        .h(px(28.0))
        .w_full()
        .flex_shrink_0()
        .px(px(10.0))
        .justify_between()
        .items_center()
        .bg(elev_bg)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                .text_size(px(10.5))
                .text_color(t.text_primary)
                .child(
                    sel_file
                        .clone()
                        .unwrap_or_else(|| "Click any file above to inspect diff".into()),
                ),
        )
        .when_some(sel_file, |el, fp| {
            el.child(
                div()
                    .flex_shrink_0()
                    .px(px(6.0))
                    .py(px(1.5))
                    .rounded(px(4.0))
                    .bg(palette.primary)
                    .cursor_pointer()
                    .text_size(px(9.5))
                    .text_color(t.text_on_accent)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            let pb = std::path::PathBuf::from(&this.project_path).join(&fp);
                            if pb.is_file() {
                                this.open_path_in_editor(pb, None);
                                this.mode = WorkspaceMode::Editor;
                                cx.notify();
                            }
                        }),
                    )
                    .child(i18n::tr("Edit")),
            )
        });

    let mut diff_lines = v_flex().w_full().py(px(4.0));
    if ws.fleet_changes_diff.is_empty() {
        diff_lines = diff_lines.child(
            div()
                .p(px(12.0))
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(i18n::tr(
                    "Select a file from the list above to inspect its live unified git diff.",
                )),
        );
    } else {
        for (ln, line) in ws.fleet_changes_diff.iter().take(200).enumerate() {
            let is_hunk = line.starts_with("@@");
            let is_add = line.starts_with('+') && !line.starts_with("+++");
            let is_del = line.starts_with('-') && !line.starts_with("---");
            let row_bg = if is_add {
                rgba(0x10b98120)
            } else if is_del {
                rgba(0xe11d4822)
            } else if is_hunk {
                elev_bg
            } else {
                edit_bg
            };
            let txt_col = if is_add {
                t.accent_emerald
            } else if is_del {
                palette.primary
            } else if is_hunk {
                t.accent_secondary
            } else {
                t.text_secondary
            };
            diff_lines = diff_lines.child(
                h_flex()
                    .min_h(px(19.0))
                    .w_full()
                    .px(px(8.0))
                    .gap(px(8.0))
                    .bg(row_bg)
                    .items_center()
                    .child(
                        div()
                            .w(px(26.0))
                            .flex_shrink_0()
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(9.5))
                            .text_color(t.text_muted)
                            .child(format!("{}", ln + 1)),
                    )
                    .child(
                        div()
                            .font_family(crate::resolved_mono_font("JetBrains Mono"))
                            .text_size(px(10.5))
                            .whitespace_nowrap()
                            .text_color(txt_col)
                            .child(line.clone()),
                    ),
            );
        }
    }

    let diff_scroll = div()
        .id("fleet-diff-body-scroll")
        .flex_1()
        .w_full()
        .min_h_0()
        .overflow_scroll()
        .bg(edit_bg)
        .child(diff_lines);

    v_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .bg(panel_bg)
        .child(subheader)
        .child(toolbar)
        .child(file_list_pane)
        .child(diff_header)
        .child(diff_scroll)
}

/// Exact v1.1.5 Embedded Interactive Terminal inside Fleet
fn render_fleet_terminal_pane(
    ws: &NakrothRootWindow,
    focused_task: Option<&FleetTaskNode>,
    live_branch: &str,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let focused = ws.input_target == InputTarget::TerminalInput;
    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };
    let branch_lbl = focused_task
        .map(|tk| tk.branch_name.clone())
        .unwrap_or_else(|| live_branch.to_string());
    let cwd_lbl = focused_task
        .map(|tk| tk.worktree_path.display().to_string())
        .unwrap_or_else(|| ws.project_path.clone());
    let focused_tid = focused_task.map(|tk| tk.id.clone());
    let clicked_tid = focused_tid.clone();

    let subheader = h_flex()
        .h(px(32.0))
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(panel_bg)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Terminal")))
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .text_size(px(11.0))
                        .text_color(t.text_primary)
                        .child("1"),
                )
                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(format!("⎇ {branch_lbl}"))),
        )
        .child(close_right_pane_btn(ws, cx));

    let mut term = v_flex()
        .flex_1()
        .w_full()
        .p(px(10.0))
        .gap(px(2.0))
        .bg(Rgba { a: 1.0, ..t.bg_elevated })
        .font_family(ws.settings.terminal_font_family.clone())
        .cursor_text()
        .overflow_hidden()
        .on_scroll_wheel(cx.listener(move |this, ev: &gpui::ScrollWheelEvent, _win, cx| {
            cx.stop_propagation();
            let dy: f32 = ev.delta.pixel_delta(px(20.0)).y.into();
            let target = focused_tid.as_ref()
                .and_then(|tid| this.fleet_task_ptys.get_mut(tid))
                .or_else(|| this.interactive_pty.as_mut());
            if let Some(pty) = target {
                if pty.is_alternate_screen() {
                    if dy != 0.0 {
                        if let Some(seq) = pty.wheel_sequence(dy > 0.0, 1, 1) {
                            let _ = pty.write_input(&seq);
                        }
                    }
                } else {
                    let cur = pty.scrollback();
                    if dy > 0.0 { pty.set_scrollback(cur.saturating_add(4)); }
                    else if dy < 0.0 { pty.set_scrollback(cur.saturating_sub(4)); }
                }
            }
            cx.notify();
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev, _win, cx| {
                this.input_target = InputTarget::TerminalInput;
                if let Some(tid) = &clicked_tid {
                    this.open_fleet_task_terminal(tid);
                } else {
                    this.ensure_primary_terminal_ready();
                }
                cx.notify();
            }),
        );

    if let Some(pty) = focused_task.and_then(|tk| ws.fleet_task_ptys.get(&tk.id)).or(ws.interactive_pty.as_ref()) {
        let rows = pty.plain_rows();
        let last_non_empty = rows
            .iter()
            .rposition(|r| !r.is_empty())
            .map(|i| i + 1)
            .unwrap_or(1)
            .max(1);
        let visible_start = last_non_empty.saturating_sub(24);
        for (idx, line) in rows[visible_start..last_non_empty].iter().enumerate() {
            let is_last = visible_start + idx + 1 == last_non_empty;
            let text = if is_last && focused {
                format!("{line}█")
            } else if line.is_empty() {
                " ".to_string()
            } else {
                line.clone()
            };
            term = term.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(t.text_primary)
                    .whitespace_nowrap()
                    .child(text),
            );
        }
    } else {
        let start = ws.terminal_lines.len().saturating_sub(18);
        for line in &ws.terminal_lines[start..] {
            term = term.child(div().text_size(px(12.0)).text_color(t.text_secondary).child(line.clone()));
        }
        term = term.child(
            h_flex()
                .mt(px(4.0))
                .gap(px(6.0))
                .child(div().text_size(px(12.0)).text_color(palette.primary).child(format!("PS {cwd_lbl}>")))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Click to start interactive terminal…")),
                ),
        );
    }

    v_flex().flex_1().size_full().min_h_0().child(subheader).child(term)
}

/// Exact v1.1.5 Clickable Files Tree inside Fleet (shows focused worktree files or main workspace tree)
fn render_fleet_files_pane(
    ws: &NakrothRootWindow,
    focused_task: Option<&FleetTaskNode>,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };

    let subheader = h_flex()
        .h(px(32.0))
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(panel_bg)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(div().text_size(px(12.0)).text_color(t.text_primary).child(i18n::tr("Files")))
                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(i18n::tr("Click to open in Editor"))),
        )
        .child(close_right_pane_btn(ws, cx));

    if let Some(task) = focused_task {
        let mut list = v_flex().w_full().py(px(6.0)).bg(panel_bg);
        let wt_root = &task.worktree_path;
        let mut entries: Vec<(String, std::path::PathBuf, bool, usize)> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(wt_root) {
            let mut top: Vec<(String, std::path::PathBuf, bool)> = rd
                .flatten()
                .filter_map(|ent| {
                    let name = ent.file_name().to_string_lossy().into_owned();
                    if name == ".git" || name == "target" || name == "node_modules" {
                        return None;
                    }
                    let p = ent.path();
                    Some((name, p.clone(), p.is_dir()))
                })
                .collect();
            top.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
            for (name, p, is_dir) in top.into_iter().take(40) {
                entries.push((name, p.clone(), is_dir, 0));
                if is_dir {
                    if let Ok(sub_rd) = std::fs::read_dir(&p) {
                        let mut kids: Vec<(String, std::path::PathBuf, bool)> = sub_rd
                            .flatten()
                            .filter_map(|ent| {
                                let kname = ent.file_name().to_string_lossy().into_owned();
                                if kname == ".git" || kname == "target" || kname == "node_modules" {
                                    return None;
                                }
                                let kp = ent.path();
                                Some((kname, kp.clone(), kp.is_dir()))
                            })
                            .collect();
                        kids.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
                        for (kname, kp, kis_dir) in kids.into_iter().take(15) {
                            entries.push((kname, kp, kis_dir, 1));
                        }
                    }
                }
            }
        }
        for (name, p, is_dir, depth) in entries.into_iter().take(90) {
            let indent = 12.0 + (depth as f32) * 14.0;
            list = list.child(
                h_flex()
                    .h(px(24.0))
                    .w_full()
                    .pl(px(indent))
                    .pr(px(10.0))
                    .gap(px(6.0))
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            if !is_dir && p.is_file() {
                                this.mode = WorkspaceMode::Editor;
                                this.open_path_in_editor(p.clone(), None);
                                cx.notify();
                            }
                        }),
                    )
                    .child(div().text_size(px(10.5)).text_color(t.text_muted).child(if is_dir { "▾" } else { "·" }))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(if is_dir { t.text_secondary } else { t.text_primary })
                            .child(name),
                    ),
            );
        }
        return v_flex()
            .flex_1()
            .size_full()
            .min_h_0()
            .bg(panel_bg)
            .child(subheader)
            .child(
                div()
                    .id(gpui::SharedString::from(format!("fleet-side-files-{}", task.id)))
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(list),
            );
    }

    let mut list = v_flex().w_full().py(px(6.0)).bg(panel_bg);
    for row in ws.explorer.rows().iter().take(80) {
        let p = row.path.clone();
        let is_dir = row.is_dir;
        let indent = 10.0 + (row.depth as f32) * 14.0;
        list = list.child(
            h_flex()
                .h(px(24.0))
                .w_full()
                .pl(px(indent))
                .pr(px(10.0))
                .gap(px(6.0))
                .items_center()
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        if is_dir {
                            let _ = this.explorer.toggle_expand(&p);
                        } else {
                            this.mode = WorkspaceMode::Editor;
                            this.open_path_in_editor(p.clone(), None);
                        }
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(10.0))
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .child(if is_dir {
                            if row.is_expanded { "▾" } else { "▸" }
                        } else {
                            ""
                        }),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(if row.is_ignored { t.text_muted } else { t.text_primary })
                        .child(row.name.clone()),
                ),
        );
    }

    v_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .bg(panel_bg)
        .child(subheader)
        .child(
            div()
                .id("fleet-files-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .child(list),
        )
}
