use crate::modes_views::{
    render_companion_bar_interactive, render_composer_box, render_transcript_body,
};
use crate::{FleetRightPane, InputTarget, NakrothRootWindow};
use agent_panel::sound::ChimeEvent;
use fleet_core::formation::compute_formation_layout;
use fleet_core::{
    git_ops, FleetFormationLayout, FleetSidePane, FleetTaskNode, ProposalRowStatus, RadarStatus,
    TaskPhase,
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

/// Clean-room Nakroth Fleet Mode (`Ctrl+2`):
/// 1 Task = 1 Branch = 1 Isolated Linked Git Worktree, Read-Only Conflict Radar,
/// Human-Only Safe Integrate, Structured Captain Proposals, Attention Queue, and 1–3 Column Stage.
pub fn render_fleet_mode(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let (total_added, total_removed) = ws.fleet.total_diff_counts();
    let captain_name = ws.fleet.captain_appointed.clone();
    let attention_items = ws.fleet.attention_queue();
    let pending_props = ws.fleet.pending_proposal_count();

    // =========================================================================
    // 1. LEFT FLEET SIDEBAR (Captain Bar -> Attention Queue -> Main + Tasks -> Other Worktrees -> Footer)
    // =========================================================================
    let mut left_sidebar = v_flex()
        .w(px(ws.fleet_left_width))
        .h_full()
        .min_h_0()
        .bg(t.bg_panel)
        .border_r_1()
        .border_color(t.border_hairline)
        .overflow_hidden()
        .child(
            // 1a. Captain Bar (Ctrl+0)
            h_flex()
                .h(px(40.0))
                .w_full()
                .px(px(12.0))
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(t.border_hairline)
                .bg(if ws.fleet_captain_panel_open {
                    palette.subtle_bg
                } else {
                    t.bg_panel
                })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.fleet_captain_panel_open = !this.fleet_captain_panel_open;
                        if this.fleet_captain_panel_open && this.fleet.captain_appointed.is_none() {
                            this.fleet_captain_picker_open = true;
                        }
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .gap(px(7.0))
                        .items_center()
                        .overflow_hidden()
                        .child(
                            svg()
                                .path("fluxicon/git-branch.svg")
                                .size(px(13.0))
                                .text_color(if captain_name.is_some() {
                                    palette.primary
                                } else {
                                    t.text_secondary
                                }),
                        )
                        .child(
                            v_flex()
                                .overflow_hidden()
                                .child(
                                    h_flex()
                                        .gap(px(5.0))
                                        .items_center()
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
                                                    .child(format!("{pending_props} prop")),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .child(
                                            captain_name
                                                .clone()
                                                .unwrap_or_else(|| "Click to appoint & orchestrate".into()),
                                        ),
                                ),
                        ),
                )
                .child(kbd_badge("Ctrl+0", t)),
        );

    let mut left_scroll_body = v_flex()
        .w_full()
        .p(px(10.0))
        .gap(px(10.0));

    // 1b. Attention Queue ("Perlu Tindakan")
    let attn_total = attention_items.len() + pending_props;
    let mut attn_section = v_flex().w_full().gap(px(5.0)).child(
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(if attn_total > 0 {
                        t.accent_secondary
                    } else {
                        t.text_muted
                    })
                    .child(format!("ATTENTION QUEUE · {attn_total}")),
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
                                    .filter(|t| t.phase != TaskPhase::Integrated)
                                    .map(|t| t.id.clone())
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

    if attention_items.is_empty() && pending_props == 0 {
        attn_section = attn_section.child(
            div()
                .w_full()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child("All quiet — no blocked, failed, or pending reviews."),
        );
    } else {
        if pending_props > 0 {
            attn_section = attn_section.child(
                h_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.accent_secondary)
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(11.0))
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
                            .text_size(px(10.0))
                            .text_color(t.bg_void)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    if let Some(pid) = this.fleet.proposals.first().map(|p| p.id.clone()) {
                                        this.approve_all_captain_proposal(&pid);
                                        cx.notify();
                                    }
                                }),
                            )
                            .child("Approve All"),
                    ),
            );
        }

        for item in attention_items.iter().take(6) {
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

            attn_section = attn_section.child(
                v_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(6.0))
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
                                    cx.notify();
                                }),
                            )
                            .child(
                                h_flex()
                                    .gap(px(5.0))
                                    .items_center()
                                    .overflow_hidden()
                                    .child(div().text_size(px(10.5)).text_color(col).child(item.phase.glyph()))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(t.text_primary)
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .child(item.title.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(col)
                                    .child(item.phase.label()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child(item.summary.clone()),
                    )
                    .child(
                        h_flex()
                            .gap(px(5.0))
                            .items_center()
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(col)
                                    .cursor_pointer()
                                    .text_size(px(10.0))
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
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(palette.primary))
                                    .text_size(px(10.0))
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
                                                if matches!(
                                                    phase_c,
                                                    TaskPhase::ReviewReady | TaskPhase::MergeReady
                                                ) {
                                                    this.refresh_fleet_task_diff(&tid_act2);
                                                    if let Some(tk) = this
                                                        .fleet
                                                        .tasks
                                                        .iter_mut()
                                                        .find(|x| x.id == tid_act2)
                                                    {
                                                        tk.side_pane = Some(FleetSidePane::Changes);
                                                    }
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
    }
    left_scroll_body = left_scroll_body.child(attn_section);

    // 1c. Protected Integration Row + Task List
    let mut tasks_section = v_flex()
        .w_full()
        .gap(px(6.0))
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
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(ws.project_name.clone()),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.accent_emerald)
                                .child(format!("+{total_added}")),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(palette.primary)
                                .child(format!("−{total_removed}")),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(format!("{} Tasks", ws.fleet.tasks.len())),
                        ),
                ),
        )
        .child(
            // Protected Integration Space Row
            v_flex()
                .w_full()
                .px(px(10.0))
                .py(px(7.0))
                .rounded(px(6.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(palette.primary)
                .gap(px(2.0))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .child(format!("⌂ {}", ws.fleet.integration_branch)),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(3.0))
                                .bg(t.bg_editor)
                                .text_size(px(9.5))
                                .text_color(t.accent_emerald)
                                .child("protected"),
                        ),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .child(format!(
                            "{} branched · {} integrated · human merge only",
                            ws.fleet.branched_today, ws.fleet.integrated_today
                        )),
                ),
        );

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

        tasks_section = tasks_section.child(
            v_flex()
                .w_full()
                .px(px(8.0))
                .py(px(6.0))
                .gap(px(3.0))
                .rounded(px(6.0))
                .bg(if is_focused { palette.subtle_bg } else { t.bg_editor })
                .border_1()
                .border_color(if is_pinned {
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
                        this.fleet_captain_panel_open = false;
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
    left_scroll_body = left_scroll_body.child(tasks_section);

    // 1d. Other Worktrees (not yet adopted)
    let unadopted: Vec<_> = ws
        .git_worktrees
        .iter()
        .filter(|wt| {
            wt.branch != ws.fleet.integration_branch
                && !ws
                    .fleet
                    .tasks
                    .iter()
                    .any(|t| t.worktree_path == wt.path || t.branch_name == wt.branch)
        })
        .collect();
    if !unadopted.is_empty() {
        let mut wt_sec = v_flex().w_full().gap(px(4.0)).child(
            div()
                .pt(px(2.0))
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(format!("OTHER WORKTREES ({})", unadopted.len())),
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
            wt_sec = wt_sec.child(
                h_flex()
                    .w_full()
                    .py(px(4.0))
                    .px(px(6.0))
                    .justify_between()
                    .items_center()
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .child(
                        v_flex()
                            .overflow_hidden()
                            .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(wt_name))
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(t.text_muted)
                                    .child(format!("⎇ {}", wt.branch)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(22.0))
                            .px(px(8.0))
                            .rounded(px(4.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(palette.primary))
                            .flex()
                            .items_center()
                            .text_size(px(10.5))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    let tid = this.fleet.adopt_worktree(wt_path.clone(), &wt_branch);
                                    this.fleet_focused_task_id = Some(tid.clone());
                                    this.run_fleet_conflict_radar(&tid);
                                    this.record_fleet_ledger_event(
                                        Some(&tid),
                                        "User",
                                        "worktree_adopted",
                                        &format!("Adopted existing worktree `{wt_branch}`"),
                                    );
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Adopt")),
                    ),
            );
        }
        left_scroll_body = left_scroll_body.child(wt_sec);
    }

    let left_scroll_wrap = div()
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
                .child(left_scroll_body),
        );

    // 1e. Sidebar Footer: Real [+ Task] Form Trigger + [+ Mission] Captain Proposal Trigger
    let left_footer = v_flex()
        .w_full()
        .p(px(10.0))
        .gap(px(6.0))
        .border_t_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .flex_1()
                        .h(px(30.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(6.0))
                        .bg(palette.primary)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .text_size(px(11.5))
                        .text_color(t.bg_void)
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
                        .flex_1()
                        .h(px(30.0))
                        .justify_center()
                        .items_center()
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .hover(|s| s.border_color(t.accent_secondary))
                        .text_size(px(11.5))
                        .text_color(t.accent_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                let goal = if !this.fleet.captain_last_directive.trim().is_empty() {
                                    this.fleet.captain_last_directive.clone()
                                } else {
                                    format!("Parallel implementation on {}", this.project_name)
                                };
                                this.create_captain_mission_proposal(&goal);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("+ Proposal")),
                ),
        )
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .text_size(px(9.5))
                .text_color(t.text_muted)
                .child("● Working")
                .child("▲ Blocked")
                .child("✓ Merge Ready")
                .child("✔ Integrated"),
        );

    left_sidebar = left_sidebar.child(left_scroll_wrap).child(left_footer);

    // =========================================================================
    // 2. MAIN RIGHT FLEET AREA: Thin Lineage Strip -> Form/Proposals -> 1–3 Column Stage -> News Drawer
    // =========================================================================
    let mut lineage_chips = h_flex()
        .gap(px(6.0))
        .items_center()
        .overflow_hidden()
        .child(
            div()
                .px(px(7.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(palette.primary)
                .text_size(px(10.5))
                .text_color(t.text_primary)
                .child(format!("⌂ {}", ws.fleet.integration_branch)),
        );

    for tk in ws.fleet.tasks.iter().take(6) {
        let tid = tk.id.clone();
        let col = phase_color(tk.phase, t, palette.primary);
        lineage_chips = lineage_chips
            .child(div().text_size(px(10.0)).text_color(t.text_muted).child("→"))
            .child(
                h_flex()
                    .px(px(6.0))
                    .py(px(2.0))
                    .gap(px(4.0))
                    .rounded(px(4.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(col)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.fleet.focus_task(&tid);
                            this.fleet_focused_task_id = Some(tid.clone());
                            this.fleet_captain_panel_open = false;
                            cx.notify();
                        }),
                    )
                    .child(div().text_size(px(9.5)).text_color(col).child(tk.phase.glyph()))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(t.text_secondary)
                            .child(tk.branch_name.clone()),
                    ),
            );
    }

    let col_btn = |n: u8, glyph: &'static str, cx: &mut Context<NakrothRootWindow>| {
        let active = ws.fleet_columns == n;
        div()
            .px(px(6.0))
            .py(px(2.0))
            .rounded(px(4.0))
            .bg(if active { palette.subtle_bg } else { t.bg_editor })
            .border_1()
            .border_color(if active { palette.primary } else { t.border_hairline })
            .cursor_pointer()
            .hover(|s| s.border_color(palette.primary))
            .text_size(px(10.5))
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

    let lineage_strip = h_flex()
        .h(px(34.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(lineage_chips)
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .child(col_btn(1, "□", cx))
                .child(col_btn(2, "□□", cx))
                .child(col_btn(3, "□□□", cx))
                .child(
                    div()
                        .ml(px(4.0))
                        .px(px(7.0))
                        .py(px(2.5))
                        .rounded(px(4.0))
                        .bg(if ws.fleet_captain_panel_open {
                            palette.subtle_bg
                        } else {
                            t.bg_editor
                        })
                        .border_1()
                        .border_color(if ws.fleet_captain_panel_open {
                            palette.primary
                        } else {
                            t.border_hairline
                        })
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(if ws.fleet_captain_panel_open {
                            palette.primary
                        } else {
                            t.text_secondary
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.fleet_captain_panel_open = !this.fleet_captain_panel_open;
                                cx.notify();
                            }),
                        )
                        .child("⚑ Captain"),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.5))
                        .rounded(px(4.0))
                        .bg(if ws.fleet_right_pane == Some(FleetRightPane::Formation) {
                            t.bg_elevated
                        } else {
                            t.bg_editor
                        })
                        .border_1()
                        .border_color(if ws.fleet_right_pane == Some(FleetRightPane::Formation) {
                            palette.primary
                        } else {
                            t.border_hairline
                        })
                        .cursor_pointer()
                        .text_size(px(10.5))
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
                        .child("Formation"),
                ),
        );

    let mut stage_stack = v_flex()
        .flex_1()
        .min_h_0()
        .w_full()
        .bg(t.bg_void)
        .overflow_hidden()
        .child(lineage_strip);

    // 2a. Interactive [+ Task] Creation Drawer (Real Worktree + Agent Selector + Prompt)
    if ws.fleet_new_task_open {
        stage_stack = stage_stack.child(render_new_task_drawer(ws, cx));
    }

    // 2b. Captain Structured Proposal Cards (render ALL pending proposals, not just first!)
    for prop in &ws.fleet.proposals {
        stage_stack = stage_stack.child(render_captain_proposal_card(ws, prop, cx));
    }

    // 2c. Optional Expandable Formation Graph Strip (only when explicitly toggled on!)
    if ws.fleet_right_pane == Some(FleetRightPane::Formation) {
        stage_stack = stage_stack.child(
            div()
                .w_full()
                .h(px(210.0))
                .border_b_1()
                .border_color(t.border_hairline)
                .child(render_fleet_formation_strip(ws, cx)),
        );
    }

    // 2d. 1–3 Column Stage (Pinned Task Cards + Captain Command Card)
    let max_cols = ws.fleet_columns.clamp(1, 3) as usize;
    let mut pinned_nodes: Vec<&FleetTaskNode> = ws
        .fleet
        .pinned_task_ids
        .iter()
        .filter_map(|id| ws.fleet.tasks.iter().find(|tk| tk.id == *id))
        .take(max_cols)
        .collect();
    if pinned_nodes.is_empty() && !ws.fleet.tasks.is_empty() && !ws.fleet_captain_panel_open {
        pinned_nodes.push(&ws.fleet.tasks[0]);
    }

    let mut stage_row = h_flex()
        .flex_1()
        .min_h_0()
        .w_full()
        .p(px(8.0))
        .gap(px(8.0))
        .overflow_hidden();

    let show_captain_card = ws.fleet_captain_panel_open || pinned_nodes.is_empty();
    if show_captain_card {
        stage_row = stage_row.child(render_captain_stage_card(ws, cx));
    }

    let task_slots = if show_captain_card {
        max_cols.saturating_sub(1)
    } else {
        max_cols
    };
    for task in pinned_nodes.into_iter().take(task_slots.max(if show_captain_card { 0 } else { 1 })) {
        stage_row = stage_row.child(render_fleet_task_stage_card(ws, task, cx));
    }

    stage_stack = stage_stack.child(stage_row);

    // 2e. Bottom Collapsible News | Decisions Audit Drawer
    stage_stack = stage_stack.child(render_fleet_bottom_drawer(ws, cx));

    // =========================================================================
    // 3. ROOT FLEET LAYOUT WITH DRAGGABLE SIDEBAR DIVIDER
    // =========================================================================
    h_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .bg(t.bg_void)
        .overflow_hidden()
        .child(left_sidebar)
        .child(
            div()
                .w(px(4.0))
                .h_full()
                .cursor_col_resize()
                .hover(|s| s.bg(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &gpui::MouseDownEvent, _win, _cx| {
                        this.active_resize = Some((
                            crate::ResizeDragTarget::FleetLeftSidebar,
                            f32::from(ev.position.x),
                            this.fleet_left_width,
                        ));
                    }),
                ),
        )
        .child(stage_stack)
}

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
                .hover(|s| s.border_color(palette.primary))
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
        .px(px(14.0))
        .py(px(10.0))
        .gap(px(8.0))
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(palette.primary)
        .child(
            h_flex()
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
                                .text_color(t.accent_emerald)
                                .child(format!("⎇ task/{slug_preview}")),
                        ),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.fleet_new_task_open = false;
                                this.input_target = InputTarget::None;
                                cx.notify();
                            }),
                        )
                        .child("✕"),
                ),
        )
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .h(px(30.0))
                        .px(px(9.0))
                        .flex()
                        .items_center()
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
                                "│ Task title (e.g. Fix auth token refresh)...".to_string()
                            } else {
                                "Task title (e.g. Fix auth token refresh)...".to_string()
                            }
                        } else if title_focused {
                            format!("{}│", ws.fleet_new_task_title)
                        } else {
                            ws.fleet_new_task_title.clone()
                        }),
                )
                .child(agent_row),
        )
        .child(
            div()
                .w_full()
                .min_h(px(46.0))
                .px(px(9.0))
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
                        .overflow_hidden()
                        .gap(px(2.0))
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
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
                                                let cycle = ["claude", "agy", "opencode", "omp", "codex", "gemini", "pi"];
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
                                                    r.agent_key = cycle[(cur + 1) % cycle.len()].to_string();
                                                    cx.notify();
                                                }
                                            }),
                                        )
                                        .child(format!("agent: {}", row.agent_key)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(if row.error.is_some() {
                                    t.accent_danger
                                } else {
                                    t.text_muted
                                })
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(
                                    row.error
                                        .clone()
                                        .unwrap_or_else(|| row.prompt.chars().take(120).collect()),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(5.0))
                        .items_center()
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

fn render_captain_stage_card(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let header = h_flex()
        .h(px(36.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(7.0))
                .items_center()
                .child(div().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(palette.primary))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .child(
                            ws.fleet
                                .captain_appointed
                                .clone()
                                .unwrap_or_else(|| "Fleet Captain (Unappointed)".into()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .child("Proposes parallel worktrees · Human approves & integrates"),
                ),
        )
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.fleet_captain_picker_open = !this.fleet_captain_picker_open;
                                cx.notify();
                            }),
                        )
                        .child(if ws.fleet.captain_appointed.is_some() {
                            "Switch Captain"
                        } else {
                            "Appoint Captain"
                        }),
                ),
        );

    let body = if ws.fleet_captain_picker_open {
        let enabled_agents: Vec<_> = ws
            .synced_providers
            .iter()
            .filter(|p| {
                let key = acp_client::sync::agent_key_for_provider(&p.kind);
                p.installed && !ws.settings.disabled_agents.iter().any(|d| d == key)
            })
            .cloned()
            .collect();

        let mut agent_btns = h_flex().w_full().flex_wrap().gap(px(8.0)).items_center();
        for ag in enabled_agents {
            let kind_c = ag.kind.clone();
            let disp = ag.display_name.clone();
            let is_cur = ws
                .fleet
                .captain_appointed
                .as_deref()
                .is_some_and(|c| c.contains(&disp));
            agent_btns = agent_btns.child(
                h_flex()
                    .h(px(34.0))
                    .px(px(12.0))
                    .gap(px(8.0))
                    .rounded(px(6.0))
                    .bg(if is_cur { palette.subtle_bg } else { t.bg_elevated })
                    .border_1()
                    .border_color(if is_cur { palette.primary } else { t.border_subtle })
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.border_color(palette.primary))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            let label = format!("{disp} · Captain");
                            this.fleet.appoint_captain(&label);
                            this.sync_provider_environment(kind_c.clone());
                            this.fleet_captain_picker_open = false;
                            this.record_fleet_ledger_event(
                                None,
                                "User",
                                "captain_appointed",
                                &format!("Appointed {label}"),
                            );
                            this.play_mascot_chime(ChimeEvent::TurnDone);
                            cx.notify();
                        }),
                    )
                    .child(crate::settings_agents::render_colored_agent_logo(&ag.kind, 18.0))
                    .child(div().text_size(px(12.0)).text_color(t.text_primary).child(ag.display_name)),
            );
        }

        v_flex()
            .flex_1()
            .w_full()
            .p(px(20.0))
            .gap(px(12.0))
            .bg(t.bg_editor)
            .child(
                div()
                    .text_size(px(15.0))
                    .text_color(t.text_primary)
                    .child("Appoint a Fleet Captain"),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(t.text_muted)
                    .child("Captain plans parallel tasks and emits structured <fleet_proposal> approval cards. Captain never merges directly into your integration branch."),
            )
            .child(agent_btns)
    } else {
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(t.bg_editor)
            .overflow_hidden()
            .child(render_companion_bar_interactive(ws, cx))
            .child(render_transcript_body(ws, cx))
            .child(render_composer_box(ws, cx))
    };

    v_flex()
        .flex_1()
        .min_w(px(320.0))
        .h_full()
        .min_h_0()
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(palette.primary)
        .overflow_hidden()
        .child(header)
        .child(body)
}

fn render_fleet_task_stage_card(
    ws: &NakrothRootWindow,
    task: &FleetTaskNode,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let st_col = phase_color(task.phase, t, palette.primary);
    let radar_col = match &task.radar {
        RadarStatus::Clean => t.accent_emerald,
        RadarStatus::Conflicts(_) => t.accent_danger,
        RadarStatus::Error(_) => t.accent_secondary,
        RadarStatus::Unchecked => t.text_muted,
    };

    let tid_next = task.id.clone();
    let tid_radar = task.id.clone();
    let tid_changes = task.id.clone();
    let tid_term = task.id.clone();
    let tid_files = task.id.clone();
    let tid_unpin = task.id.clone();
    let tid_del = task.id.clone();
    let tid_focus = task.id.clone();
    let tid_send = task.id.clone();
    let tid_fix = task.id.clone();

    let next_lbl = task.phase.next_action_label(&task.radar);
    let composer_focused = ws.input_target == InputTarget::FleetTaskComposer
        && ws.fleet_focused_task_id.as_deref() == Some(task.id.as_str());
    let draft_text = ws
        .fleet_task_drafts
        .get(&task.id)
        .cloned()
        .unwrap_or_default();

    let side_pill = |pane: FleetSidePane,
                     label: String,
                     tid_c: String,
                     active: bool,
                     cx: &mut Context<NakrothRootWindow>| {
        div()
            .px(px(7.0))
            .py(px(2.5))
            .rounded(px(4.0))
            .bg(if active { palette.subtle_bg } else { t.bg_editor })
            .border_1()
            .border_color(if active { palette.primary } else { t.border_hairline })
            .cursor_pointer()
            .hover(|s| s.border_color(palette.primary))
            .text_size(px(10.0))
            .text_color(if active { palette.primary } else { t.text_secondary })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    cx.stop_propagation();
                    let next_pane = if active { None } else { Some(pane) };
                    if pane == FleetSidePane::Changes && next_pane.is_some() {
                        this.refresh_fleet_task_diff(&tid_c);
                    }
                    if pane == FleetSidePane::Terminal && next_pane.is_some() {
                        this.open_fleet_task_terminal(&tid_c);
                    } else if let Some(tk) = this.fleet.tasks.iter_mut().find(|x| x.id == tid_c) {
                        tk.side_pane = next_pane;
                    }
                    this.persist_fleet_ledger();
                    cx.notify();
                }),
            )
            .child(label)
    };

    // Card Header
    let card_header = v_flex()
        .w_full()
        .px(px(10.0))
        .py(px(7.0))
        .gap(px(5.0))
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .overflow_hidden()
                        .child(div().text_size(px(11.0)).text_color(st_col).child(task.phase.glyph()))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(task.title.clone()),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(3.0))
                                .bg(t.bg_editor)
                                .text_size(px(9.5))
                                .text_color(t.text_muted)
                                .child(task.agent_key.clone()),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(5.0))
                        .items_center()
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .bg(st_col)
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .text_size(px(10.5))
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
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(t.bg_editor)
                                .cursor_pointer()
                                .hover(|s| s.bg(t.bg_elevated))
                                .text_size(px(10.5))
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
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .overflow_hidden()
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(format!("⎇ {}", task.branch_name)),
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
                                .child(task.radar.short_badge()),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .items_center()
                        .child(side_pill(
                            FleetSidePane::Changes,
                            format!("Changes +{} −{}", task.lines_added, task.lines_removed),
                            tid_changes,
                            task.side_pane == Some(FleetSidePane::Changes),
                            cx,
                        ))
                        .child(side_pill(
                            FleetSidePane::Terminal,
                            "Terminal".to_string(),
                            tid_term,
                            task.side_pane == Some(FleetSidePane::Terminal),
                            cx,
                        ))
                        .child(side_pill(
                            FleetSidePane::Files,
                            "Files".to_string(),
                            tid_files,
                            task.side_pane == Some(FleetSidePane::Files),
                            cx,
                        )),
                ),
        );

    // Left body: conflict/error banner + live task stream + direct intervention composer
    let mut left_col = v_flex()
        .flex_1()
        .min_w(px(220.0))
        .h_full()
        .min_h_0()
        .bg(t.bg_editor)
        .overflow_hidden();

    if let RadarStatus::Conflicts(files) = &task.radar {
        left_col = left_col.child(
            h_flex()
                .w_full()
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
                        .child(format!("Conflicts vs {}: {}", ws.fleet.integration_branch, files.join(", "))),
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
                                this.ask_fleet_task_fix_conflicts(&tid_fix);
                                cx.notify();
                            }),
                        )
                        .child("Ask Fix"),
                ),
        );
    } else if let Some(err) = &task.error_message {
        left_col = left_col.child(
            div()
                .w_full()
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

    // Stream & chat transcript inside this Task Card
    let mut feed = v_flex().w_full().p(px(10.0)).gap(px(6.0));
    feed = feed.child(
        div()
            .text_size(px(9.5))
            .text_color(t.text_muted)
            .child(format!("Worktree: {}", task.worktree_path.display())),
    );
    for entry in task.chat_log.iter().rev().take(16).rev() {
        let (badge_lbl, badge_col, box_bg) = match entry.role.as_str() {
            "user" => ("You", palette.primary, palette.subtle_bg),
            "system" => ("Fleet", t.accent_secondary, t.bg_panel),
            _ => (task.agent_key.as_str(), t.accent_emerald, t.bg_panel),
        };
        feed = feed.child(
            v_flex()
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
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_primary)
                        .child(entry.text.clone()),
                ),
        );
    }
    if task.phase == TaskPhase::Working && !task.output_lines.is_empty() {
        let live_tail = task.output_lines[task.output_lines.len().saturating_sub(14)..].join("\n");
        feed = feed.child(
            v_flex()
                .w_full()
                .p(px(8.0))
                .gap(px(3.0))
                .rounded(px(5.0))
                .bg(t.bg_void)
                .border_1()
                .border_color(palette.primary)
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(palette.primary)
                        .child("● LIVE WORKER OUTPUT"),
                )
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

    // Per-Task Direct Intervention Composer (sends straight to THIS task's worktree!)
    let composer = h_flex()
        .w_full()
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
                        "│ Intervene directly in this worktree (Enter to send)...".to_string()
                    } else {
                        "Intervene directly in this worktree...".to_string()
                    }
                } else if composer_focused {
                    format!("{draft_text}│")
                } else {
                    draft_text
                }),
        )
        .child(
            div()
                .px(px(9.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .bg(palette.primary)
                .cursor_pointer()
                .text_size(px(10.5))
                .text_color(t.bg_void)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        let msg = this.fleet_task_drafts.remove(&tid_send).unwrap_or_default();
                        if !msg.trim().is_empty() {
                            this.send_fleet_task_followup(&tid_send, &msg);
                            cx.notify();
                        }
                    }),
                )
                .child("Send"),
        );

    left_col = left_col.child(feed_scroll).child(composer);

    let mut body_row = h_flex()
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_hidden()
        .child(left_col);

    // Toggleable Right Side Pane inside THIS Task Card (Changes | Terminal | Files)
    if let Some(side) = task.side_pane {
        body_row = body_row.child(render_task_side_pane(ws, task, side, cx));
    }

    v_flex()
        .flex_1()
        .min_w(px(300.0))
        .h_full()
        .min_h_0()
        .rounded(px(8.0))
        .bg(t.bg_panel)
        .border_1()
        .border_color(st_col)
        .overflow_hidden()
        .child(card_header)
        .child(body_row)
}

fn render_task_side_pane(
    ws: &NakrothRootWindow,
    task: &FleetTaskNode,
    side: FleetSidePane,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let tid_c = task.id.clone();

    let mut pane = v_flex()
        .w(px(300.0))
        .h_full()
        .min_h_0()
        .bg(t.bg_panel)
        .border_l_1()
        .border_color(t.border_hairline)
        .overflow_hidden();

    match side {
        FleetSidePane::Changes => {
            pane = pane.child(
                h_flex()
                    .h(px(28.0))
                    .w_full()
                    .px(px(8.0))
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(t.border_hairline)
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_primary)
                            .child(format!(
                                "Changes ({} files · +{} −{})",
                                task.changed_files.len(),
                                task.lines_added,
                                task.lines_removed
                            )),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.5))
                            .rounded(px(3.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(9.5))
                            .text_color(t.text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.refresh_fleet_task_diff(&tid_c);
                                    cx.notify();
                                }),
                            )
                            .child("Refresh"),
                    ),
            );

            let mut content = v_flex().w_full().p(px(8.0)).gap(px(4.0));
            for (path, add, del) in &task.changed_files {
                let full_p = task.worktree_path.join(path);
                content = content.child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .px(px(6.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_editor)
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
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
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(10.5))
                                .text_color(t.text_primary)
                                .child(path.clone()),
                        )
                        .child(
                            h_flex()
                                .gap(px(4.0))
                                .child(div().text_size(px(9.5)).text_color(t.accent_emerald).child(format!("+{add}")))
                                .child(div().text_size(px(9.5)).text_color(palette.primary).child(format!("−{del}"))),
                        ),
                );
            }

            if task.diff_preview.trim().is_empty() {
                content = content.child(
                    div()
                        .pt(px(6.0))
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child("No diff yet in this worktree."),
                );
            } else {
                let mut diff_box = v_flex()
                    .w_full()
                    .mt(px(4.0))
                    .p(px(6.0))
                    .rounded(px(4.0))
                    .bg(t.bg_void)
                    .font_family(ws.settings.terminal_font_family.clone());
                for line in task.diff_preview.lines().take(160) {
                    let col = if line.starts_with('+') && !line.starts_with("+++") {
                        t.accent_emerald
                    } else if line.starts_with('-') && !line.starts_with("---") {
                        palette.primary
                    } else if line.starts_with("@@") {
                        t.accent_secondary
                    } else {
                        t.text_secondary
                    };
                    diff_box = diff_box.child(
                        div()
                            .text_size(px(10.0))
                            .line_height(px(14.0))
                            .text_color(col)
                            .whitespace_nowrap()
                            .child(line.to_string()),
                    );
                }
                content = content.child(diff_box);
            }

            pane = pane.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!("fleet-side-changes-{}", task.id)))
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .overflow_scroll()
                            .child(content),
                    ),
            );
        }
        FleetSidePane::Terminal => {
            let active_pty_here = ws.fleet_task_ptys.contains_key(&task.id);
            let tid_focus_pty = task.id.clone();
            pane = pane.child(
                h_flex()
                    .h(px(28.0))
                    .w_full()
                    .px(px(8.0))
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(t.border_hairline)
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_primary)
                            .child(format!("PTY · {}", task.branch_name)),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.5))
                            .rounded(px(3.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(9.5))
                            .text_color(palette.primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.open_fleet_task_terminal(&tid_c);
                                    cx.notify();
                                }),
                            )
                            .child(if active_pty_here { "Restart PTY" } else { "Start PTY here" }),
                    ),
            );

            let mut term = v_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .p(px(8.0))
                .gap(px(2.0))
                .bg(t.bg_void)
                .font_family(ws.settings.terminal_font_family.clone())
                .cursor_text()
                .overflow_hidden()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.fleet_active_terminal_task_id = Some(tid_focus_pty.clone());
                        this.input_target = InputTarget::TerminalInput;
                        cx.notify();
                    }),
                );

            if let Some(pty) = ws.fleet_task_ptys.get(&task.id) {
                let rows = pty.plain_rows();
                let last = rows
                    .iter()
                    .rposition(|r| !r.is_empty())
                    .map(|i| i + 1)
                    .unwrap_or(1);
                let start = last.saturating_sub(24);
                for line in &rows[start..last] {
                    term = term.child(
                        div()
                            .text_size(px(10.5))
                            .line_height(px(15.0))
                            .text_color(t.text_primary)
                            .whitespace_nowrap()
                            .child(if line.is_empty() { " ".to_string() } else { line.clone() }),
                    );
                }
            } else {
                term = term.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(format!(
                            "Click 'Start PTY here' to launch an independent interactive shell in:\n{}",
                            task.worktree_path.display()
                        )),
                );
            }
            pane = pane.child(term);
        }
        FleetSidePane::Files => {
            pane = pane.child(
                h_flex()
                    .h(px(28.0))
                    .w_full()
                    .px(px(8.0))
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(t.border_hairline)
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_primary)
                            .child("Worktree Files (click to edit)"),
                    ),
            );
            let files = git_ops::list_worktree_files_detailed(&task.worktree_path, 45);
            let mut list = v_flex().w_full().p(px(6.0)).gap(px(2.0));
            for (rel, badge) in files {
                let full_p = task.worktree_path.join(rel.trim_end_matches('/'));
                let badge_col = match badge.as_str() {
                    "A" | "??" | "?" => t.accent_emerald,
                    "D" => t.accent_danger,
                    _ => t.accent_secondary,
                };
                list = list.child(
                    h_flex()
                        .w_full()
                        .px(px(6.0))
                        .py(px(3.0))
                        .justify_between()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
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
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(10.5))
                                .text_color(t.text_primary)
                                .child(rel),
                        )
                        .when(!badge.is_empty(), |el| {
                            el.child(div().text_size(px(9.5)).text_color(badge_col).child(badge))
                        }),
                );
            }
            pane = pane.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!("fleet-side-files-{}", task.id)))
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .overflow_y_scroll()
                            .child(list),
                    ),
            );
        }
    }

    pane
}

fn render_fleet_formation_strip(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let snap = compute_formation_layout(&ws.fleet, 780.0, 170.0);

    let mode_btn = |layout: FleetFormationLayout, label: &'static str, cx: &mut Context<NakrothRootWindow>| {
        let active = ws.fleet.layout == layout;
        div()
            .px(px(7.0))
            .py(px(2.0))
            .rounded(px(4.0))
            .bg(if active { palette.subtle_bg } else { t.bg_editor })
            .border_1()
            .border_color(if active { palette.primary } else { t.border_hairline })
            .cursor_pointer()
            .text_size(px(10.0))
            .text_color(if active { palette.primary } else { t.text_muted })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.fleet.layout = layout;
                    this.persist_fleet_ledger();
                    cx.notify();
                }),
            )
            .child(label)
    };

    let mut canvas = div().relative().w_full().flex_1().overflow_hidden().bg(t.bg_void);
    for node in &snap.nodes {
        let is_hub = node.is_hub_root;
        let nid = node.id.clone();
        let branch_lbl = if is_hub {
            format!("⌂ {}", ws.fleet.integration_branch)
        } else {
            ws.fleet
                .tasks
                .iter()
                .find(|tk| tk.id == nid)
                .map(|tk| format!("⎇ {}", tk.branch_name))
                .unwrap_or_else(|| "worktree".to_string())
        };
        let nx = (node.pos.x - node.pos.width * 0.5).clamp(8.0, 620.0);
        let ny = (node.pos.y - node.pos.height * 0.5).clamp(6.0, 126.0);
        canvas = canvas.child(
            v_flex()
                .absolute()
                .left(px(nx))
                .top(px(ny))
                .w(px(148.0))
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .bg(if is_hub { palette.subtle_bg } else { t.bg_editor })
                .border_1()
                .border_color(if is_hub { palette.primary } else { t.border_subtle })
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        if !is_hub {
                            this.fleet.focus_task(&nid);
                            this.fleet_focused_task_id = Some(nid.clone());
                            cx.notify();
                        }
                    }),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(node.label.clone()),
                )
                .child(
                    div()
                        .text_size(px(9.0))
                        .text_color(t.text_muted)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(branch_lbl),
                ),
        );
    }

    v_flex()
        .size_full()
        .bg(t.bg_panel)
        .child(
            h_flex()
                .h(px(28.0))
                .px(px(12.0))
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(t.border_hairline)
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "Fleet Topology ({:?} · {} worktree nodes · {} links)",
                            ws.fleet.layout,
                            snap.nodes.len(),
                            snap.edges.len()
                        )),
                )
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .child(mode_btn(FleetFormationLayout::Hub, "Hub", cx))
                        .child(mode_btn(FleetFormationLayout::Fan, "Fan", cx))
                        .child(mode_btn(FleetFormationLayout::Tree, "Tree", cx))
                        .child(mode_btn(FleetFormationLayout::Card, "Card", cx)),
                ),
        )
        .child(canvas)
}

fn render_fleet_bottom_drawer(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let header = h_flex()
        .h(px(28.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_t_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(1.5))
                        .rounded(px(4.0))
                        .bg(if ws.fleet_bottom_tab == 0 {
                            palette.subtle_bg
                        } else {
                            t.bg_panel
                        })
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(if ws.fleet_bottom_tab == 0 {
                            palette.primary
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
                        .child(format!("News ({})", ws.fleet_news_events.len())),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(1.5))
                        .rounded(px(4.0))
                        .bg(if ws.fleet_bottom_tab == 1 {
                            palette.subtle_bg
                        } else {
                            t.bg_panel
                        })
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(if ws.fleet_bottom_tab == 1 {
                            palette.primary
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
                        .child(format!("Decisions ({})", ws.fleet.decision_log.len())),
                ),
        )
        .child(
            div()
                .px(px(6.0))
                .cursor_pointer()
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.fleet_news_open = !this.fleet_news_open;
                        cx.notify();
                    }),
                )
                .child(if ws.fleet_news_open { "▾ Hide" } else { "▸ Show" }),
        );

    if !ws.fleet_news_open {
        return header;
    }

    let mut list = v_flex().w_full().p(px(8.0)).gap(px(3.0));
    if ws.fleet_bottom_tab == 0 {
        if ws.fleet_news_events.is_empty() {
            list = list.child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child("Persistent SQLite Fleet ledger — worktree creations, radar scans, and integrations appear here."),
            );
        } else {
            for (tag, detail) in ws.fleet_news_events.iter().rev().take(30) {
                list = list.child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(div().text_size(px(10.0)).text_color(palette.primary).child(tag.clone()))
                        .child(div().text_size(px(10.5)).text_color(t.text_secondary).child(detail.clone())),
                );
            }
        }
    } else if ws.fleet.decision_log.is_empty() {
        list = list.child(
            div()
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child("No Captain/User decisions recorded yet."),
        );
    } else {
        for dec in ws.fleet.decision_log.iter().rev().take(30) {
            list = list.child(
                h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(t.accent_secondary)
                            .child(format!("{} · {}", dec.actor, dec.kind)),
                    )
                    .child(div().text_size(px(10.5)).text_color(t.text_secondary).child(dec.summary.clone())),
            );
        }
    }

    v_flex()
        .w_full()
        .h(px(ws.fleet_bottom_height.clamp(96.0, 260.0)))
        .bg(t.bg_editor)
        .child(header)
        .child(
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
                        .child(list),
                ),
        )
}
