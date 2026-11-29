use crate::modes_views::{
    render_companion_bar_interactive, render_composer_box, render_transcript_body,
};
use crate::{FleetRightPane, InputTarget, NakrothRootWindow};
use agent_panel::sound::ChimeEvent;
use fleet_core::formation::compute_formation_layout;
use fleet_core::{FleetFormationLayout, WorkerStatus};
use gpui::{div, prelude::*, px, rgba, svg, Context, Div, MouseButton, Rgba};
use theme_core::WorkspaceMode;
use ui::{h_flex, kbd_badge, v_flex};

/// Nakroth Fleet Mode (Captain + Workers + Formations) in Abyssal Crimson & Dark Steel.
pub fn render_fleet_mode(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let (added, removed) = ws.fleet.total_diff_counts();
    let total_added = added + ws.git_changes.len() * 14;
    let total_removed = removed + ws.git_changes.len() * 3;
    let captain_name = ws.fleet.captain_appointed.clone();

    // =========================================================================
    // 1. LEFT FLEET SIDEBAR (Resizable via drag handle!) — Captain Bar, Worktrees, Tasks, [+ Task]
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
            // Captain Bar (Exact Image 5: ⚑ Captain | Not appointed — click to appoint | Ctrl+0)
            h_flex()
                .h(px(38.0))
                .w_full()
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
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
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
        .flex_1()
        .w_full()
        .p(px(12.0))
        .gap(px(10.0))
        .overflow_hidden()
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(format!("Attention  {}", ws.fleet.attention_count())),
        )
        .child(
            // Project Header Row (● ProjectName ⎇ branch | N Tasks)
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
                                .child(format!("⎇ {}", ws.git_branch)),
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
            // Active Integration Worktree Row
            v_flex()
                .w_full()
                .pl(px(12.0))
                .py(px(6.0))
                .pr(px(8.0))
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
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(ws.git_branch.clone()),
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
                            ws.fleet.tasks.len(),
                            ws.fleet
                                .tasks
                                .iter()
                                .filter(|x| x.status == WorkerStatus::Done)
                                .count()
                        )),
                ),
        );

    // Spawned Worker Tasks
    if !ws.fleet.tasks.is_empty() {
        let mut tlist = v_flex().w_full().gap(px(4.0));
        for (idx, task) in ws.fleet.tasks.iter().enumerate().take(6) {
            let st_col = match task.status {
                WorkerStatus::Working => palette.primary,
                WorkerStatus::Waiting => t.accent_secondary,
                WorkerStatus::Done => t.accent_emerald,
                WorkerStatus::Idle => t.text_muted,
            };
            let st_lbl = match task.status {
                WorkerStatus::Working => "Working",
                WorkerStatus::Waiting => "Waiting",
                WorkerStatus::Done => "Done",
                WorkerStatus::Idle => "Idle",
            };
            tlist = tlist.child(
                h_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(6.0))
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
                            if let Some(t_node) = this.fleet.tasks.get_mut(idx) {
                                t_node.status = match t_node.status {
                                    WorkerStatus::Working => WorkerStatus::Waiting,
                                    WorkerStatus::Waiting => WorkerStatus::Done,
                                    WorkerStatus::Done => WorkerStatus::Working,
                                    WorkerStatus::Idle => WorkerStatus::Working,
                                };
                                let title = t_node.title.clone();
                                let st = format!("{:?}", t_node.status);
                                this.record_fleet_event("Task", &format!("{title} -> {st}"));
                                cx.notify();
                            }
                        }),
                    )
                    .child(
                        v_flex()
                            .overflow_hidden()
                            .child(div().text_size(px(11.5)).text_color(t.text_primary).child(task.title.clone()))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(t.text_muted)
                                    .child(format!("⎇ {}", task.branch_name)),
                            ),
                    )
                    .child(div().text_size(px(10.5)).text_color(st_col).child(st_lbl)),
            );
        }
        left_body = left_body.child(tlist);
    }

    // Other Worktrees (N) with crisp Adopt outline button (Exact Image 5)
    left_body = left_body.child(
        div()
            .pt(px(4.0))
            .text_size(px(11.0))
            .text_color(t.text_muted)
            .child(format!("▾ Other worktrees ({})", ws.git_worktrees.len())),
    );
    for wt in ws.git_worktrees.iter().take(5) {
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
                                this.fleet.adopt_worktree(wt_path.clone(), &wt_branch);
                                this.fleet_decision_log.push((
                                    "Worktree Adopted".to_string(),
                                    format!("Adopted branch `{wt_branch}` into Fleet"),
                                ));
                                this.record_fleet_event("Worktree", &format!("Adopted {wt_branch}"));
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("Adopt")),
                ),
        );
    }

    // Pinned Bottom Footer ([+ Task] + legend Working · Waiting · Done · Idle)
    let left_footer = v_flex()
        .w_full()
        .p(px(10.0))
        .gap(px(8.0))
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
                                let idx = this.fleet.tasks.len() + 1;
                                let branch = format!("fleet/task-{idx}");
                                let path = std::path::PathBuf::from(&this.project_path);
                                let task_title = format!("Task #{idx}");
                                let task_id = this.fleet.spawn_task(
                                    &task_title,
                                    &branch,
                                    path,
                                    this.active_thread.provider.clone(),
                                    None,
                                );
                                this.launch_real_fleet_worker(
                                    task_id,
                                    format!("Inspect workspace status for {task_title} on branch {branch}"),
                                );
                                this.record_fleet_event("Task", &format!("Spawned live worker {task_title} ({branch})"));
                                this.play_mascot_chime(ChimeEvent::SkillOrCompact);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("+ Task")),
                )
                .child(
                    h_flex()
                        .px(px(10.0))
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
                                let base = this.fleet.tasks.len();
                                let path = std::path::PathBuf::from(&this.project_path);
                                for (k, role) in ["Architect", "Implementer", "Verifier"].iter().enumerate() {
                                    let task_title = format!("SDLC {role} #{}", base + k + 1);
                                    let branch = format!("sdlc/{}", role.to_ascii_lowercase());
                                    let tid = this.fleet.spawn_task(
                                        &task_title,
                                        &branch,
                                        path.clone(),
                                        this.active_thread.provider.clone(),
                                        None,
                                    );
                                    this.launch_real_fleet_worker(
                                        tid,
                                        format!("SDLC {role} lane ({branch}): inspect and plan/execute your scope for {}", this.project_name),
                                    );
                                }
                                this.fleet_decision_log.push((
                                    "SDLC Mission Decomposed".to_string(),
                                    "Created 3 parallel lanes: Architect, Implementer, Verifier".into(),
                                ));
                                this.record_fleet_event("Mission", "Decomposed 3 SDLC workers");
                                this.play_mascot_chime(ChimeEvent::SkillOrCompact);
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("+ Mission")),
                ),
        )
        .child(
            h_flex()
                .gap(px(10.0))
                .items_center()
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child(i18n::tr("● Working"))
                .child(i18n::tr("▲ Waiting"))
                .child(i18n::tr("● Done"))
                .child(i18n::tr("○ Idle")),
        );

    left_sidebar = left_sidebar.child(left_body).child(left_footer);

    // =========================================================================
    // 2. MAIN RIGHT FLEET AREA: Lineage Bar + Worktree Card (Chat | Right Pane) + Bottom News
    // =========================================================================
    let lineage_bar = h_flex()
        .h(px(34.0))
        .w_full()
        .px(px(14.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(div().text_size(px(12.0)).text_color(t.text_muted).child(i18n::tr("Lineage")))
                .child(div().text_size(px(12.0)).text_color(palette.primary).child(format!("— {}", ws.project_name))),
        )
        .child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .child(
                    h_flex()
                        .ml(px(6.0))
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
                                this.fleet_right_pane = Some(FleetRightPane::Formation);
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

    let pane_tab = |target: FleetRightPane, label: String, extra_added: Option<(usize, usize)>, cx: &mut Context<NakrothRootWindow>| {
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
                    this.fleet_right_pane = Some(target);
                    if target == FleetRightPane::Changes {
                        this.refresh_git_state();
                        if this.fleet_changes_selected.is_none() {
                            if let Some(first) = this.git_changes.first().map(|g| g.path.clone()) {
                                this.load_fleet_change_diff(&first);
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

    // Worktree Card Header (2px solid Crimson top accent border — Exact Images 5-12!)
    let card_header = h_flex()
        .h(px(36.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_1()
        .border_color(palette.primary)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .overflow_hidden()
                .child(div().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(palette.primary))
                .child(div().text_size(px(12.5)).text_color(t.text_primary).child(ws.project_name.clone()))
                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(format!("⎇ {}", ws.git_branch)))
                .child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("Integration · protected"))),
        )
        .child(
            h_flex()
                .gap(px(4.0))
                .items_center()
                .child(pane_tab(FleetRightPane::Formation, "Formation".into(), None, cx))
                .child(pane_tab(FleetRightPane::DecisionLog, "Decision log".into(), None, cx))
                .child(pane_tab(
                    FleetRightPane::Changes,
                    "Changes".into(),
                    Some((total_added, total_removed)),
                    cx,
                ))
                .child(pane_tab(FleetRightPane::Terminal, "Terminal 1".into(), None, cx))
                .child(pane_tab(FleetRightPane::Files, "Files".into(), None, cx)),
        );

    // Center-Left Embedded AI Chat Pane (Exact Image 5 + Image 7 Appoint a Captain Picker!)
    let mut chat_subtabs = h_flex()
        .h(px(32.0))
        .w_full()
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
                        .text_color(if ws.fleet.captain_appointed.is_some() || ws.fleet_captain_picker_open {
                            t.accent_danger
                        } else {
                            t.text_muted
                        }),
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
                .border_color(if active { palette.primary } else { Rgba { a: 0.0, ..t.bg_panel } })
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
                .child(div().w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(if active { palette.primary } else { t.text_muted }))
                .child(div().text_size(px(11.5)).text_color(if active { t.text_primary } else { t.text_secondary }).child(th.title.clone())),
        );
    }
    chat_subtabs = chat_subtabs.child(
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

    let embedded_chat = if ws.fleet_captain_picker_open {
        // Exact Image 7: Appoint a Captain picker — ONLY shows agents that are installed AND enabled in Settings -> AI Agents!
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
                            .child(i18n::tr("No AI agents are currently enabled. Turn on an agent under Settings › AI Agents first.")),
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
                                    format!("{label} coordinating {}", this.git_branch),
                                ));
                                this.record_fleet_event("Captain", &format!("Appointed {label}"));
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
                            .child(i18n::tr("Give it a goal and it splits the work into Tasks, starts them, and reports back. It writes no code itself.")),
                    )
                    .child(agent_btns)
                    .child(
                        div()
                            .pt(px(4.0))
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(i18n::tr("Coordination only · Integration and approvals require a human")),
                    ),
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
    };

    let mut middle_split = div()
        .flex()
        .flex_row()
        .flex_1()
        .size_full()
        .overflow_hidden()
        .child(embedded_chat);

    // Center-Right Sub-View Pane (Images 6, 7, 8, 9, 10, 11, 12) with real drag splitter!
    if let Some(pane) = ws.fleet_right_pane {
        let right_view = match pane {
            FleetRightPane::Formation => render_fleet_formation_pane(ws, cx),
            FleetRightPane::DecisionLog => render_fleet_decision_log_pane(ws, cx),
            FleetRightPane::Changes => render_fleet_changes_pane(ws, cx),
            FleetRightPane::Terminal => render_fleet_terminal_pane(ws, cx),
            FleetRightPane::Files => render_fleet_files_pane(ws, cx),
        };
        middle_split = middle_split
            .child(
                div()
                    .w(px(5.0))
                    .h_full()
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
                    .bg(t.bg_void)
                    .overflow_hidden()
                    .child(right_view),
            );
    }

    // Bottom Collapsible + Mouse-Draggable Audit / Terminal Drawer (Exact Image 5 + Resizable!)
    let mut bottom_drawer = v_flex()
        .w_full()
        .h(px(if ws.fleet_news_open { ws.fleet_bottom_height } else { 30.0 }))
        .bg(t.bg_panel)
        .border_t_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .h(px(28.0))
                .w_full()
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
                                .bg(if ws.fleet_bottom_tab == 0 { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(if ws.fleet_bottom_tab == 0 { t.text_primary } else { t.text_muted })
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
                                .bg(if ws.fleet_bottom_tab == 1 { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                                .cursor_pointer()
                                .text_size(px(11.0))
                                .text_color(if ws.fleet_bottom_tab == 1 { t.text_primary } else { t.text_muted })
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
                                .child(i18n::tr("task_events — Captain decisions land in the same log (auditable)")),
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
        let mut drawer_body = v_flex().flex_1().w_full().px(px(12.0)).py(px(6.0)).gap(px(4.0)).overflow_hidden();
        if ws.fleet_bottom_tab == 0 {
            if ws.fleet_news_events.is_empty() {
                drawer_body = drawer_body.child(
                    div().text_size(px(11.5)).text_color(t.text_muted).child(i18n::tr("No activity")),
                );
            } else {
                for (title, detail) in ws.fleet_news_events.iter().rev().take(5) {
                    drawer_body = drawer_body.child(
                        h_flex()
                            .gap(px(8.0))
                            .child(div().text_size(px(11.0)).text_color(palette.primary).child(title.clone()))
                            .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(detail.clone())),
                    );
                }
            }
        } else {
            let start = ws.terminal_lines.len().saturating_sub(4);
            for line in &ws.terminal_lines[start..] {
                drawer_body = drawer_body.child(
                    div().text_size(px(11.0)).text_color(t.text_secondary).child(line.clone()),
                );
            }
        }
        bottom_drawer = bottom_drawer.child(drawer_body);
    }

    div()
        .flex()
        .flex_row()
        .flex_1()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .child(left_sidebar)
        .child(
            // Real mouse-draggable vertical divider for Fleet Left Sidebar
            div()
                .w(px(5.0))
                .h_full()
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
        .child(
            v_flex()
                .flex_1()
                .size_full()
                .min_h_0()
                .overflow_hidden()
                .child(lineage_bar)
                .child(card_header)
                .child(middle_split)
                .child(
                    // Real mouse-draggable horizontal divider for Fleet Bottom Terminal/News Drawer
                    div()
                        .h(px(5.0))
                        .w_full()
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
                .child(bottom_drawer),
        )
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

/// Images 10, 11, 12 — Formation Sub-View (`Hub` | `Fan` | `Tree` | `Card`)
pub(crate) fn render_fleet_formation_pane(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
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
                    cx.notify();
                }),
            )
            .child(label)
    };

    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };

    let subheader = h_flex()
        .h(px(34.0))
        .w_full()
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
            // Exact Image 10: Centered crimson-bordered root card + radial worker cards
            if ws.fleet.tasks.is_empty() {
                v_flex()
                    .flex_1()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .child(
                        v_flex()
                            .w(px(156.0))
                            .py(px(12.0))
                            .px(px(14.0))
                            .rounded(px(10.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(palette.primary)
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
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .child(i18n::tr("0 agents")),
                            ),
                    )
            } else {
                let snap = compute_formation_layout(&ws.fleet, 440.0, 380.0);
                let mut canvas = div().relative().flex_1().size_full().overflow_hidden();
                for node in snap.nodes {
                    canvas = canvas.child(
                        v_flex()
                            .absolute()
                            .left(px(node.pos.x.max(10.0)))
                            .top(px(node.pos.y.max(10.0)))
                            .w(px(node.pos.width.min(164.0)))
                            .p(px(10.0))
                            .rounded(px(8.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(if node.is_hub_root { palette.primary } else { t.border_subtle })
                            .items_center()
                            .gap(px(2.0))
                            .child(div().text_size(px(12.0)).text_color(t.text_primary).child(node.label))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(if node.is_hub_root {
                                        format!("{} agents", ws.fleet.tasks.len())
                                    } else {
                                        node.id
                                    }),
                            ),
                    );
                }
                canvas
            }
        }
        FleetFormationLayout::Fan => {
            // Exact Image 11: Dotted Integration Spine `──○··············· main / IntegrationSpine` + fanned rows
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
                            .child(div().text_size(px(12.0)).text_color(t.text_primary).child(ws.git_branch.clone()))
                            .child(div().text_size(px(10.5)).text_color(t.text_muted).child("IntegrationSpine")),
                    ),
            );
            for task in &ws.fleet.tasks {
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
                                .justify_between()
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
                    .w(px(160.0))
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(palette.primary)
                    .text_size(px(12.0))
                    .text_color(t.text_primary)
                    .child(format!("⎇ {} (root)", ws.git_branch)),
            );
            for task in &ws.fleet.tasks {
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
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(format!("{} ({})", task.title, task.branch_name)),
                        ),
                );
            }
            tree
        }
        FleetFormationLayout::Card => {
            // Exact Image 12: Clean card grid starting with `⎇ main / base`
            let mut grid = h_flex().flex_1().w_full().p(px(18.0)).gap(px(12.0)).flex_wrap().items_start().child(
                v_flex()
                    .w(px(140.0))
                    .p(px(12.0))
                    .rounded(px(8.0))
                    .bg(t.bg_elevated)
                    .border_1()
                    .border_color(t.border_subtle)
                    .gap(px(4.0))
                    .child(div().text_size(px(12.5)).text_color(t.text_primary).child(format!("⎇ {}", ws.git_branch)))
                    .child(div().text_size(px(11.0)).text_color(t.text_muted).child("base")),
            );
            for task in &ws.fleet.tasks {
                grid = grid.child(
                    v_flex()
                        .w(px(156.0))
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(palette.primary)
                        .gap(px(4.0))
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

/// Image 6 — Decision Log Sub-View
fn render_fleet_decision_log_pane(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let subheader = h_flex()
        .h(px(32.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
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

    let mut body = v_flex().flex_1().w_full().p(px(14.0)).gap(px(8.0)).overflow_hidden();
    if ws.fleet_decision_log.is_empty() && ws.fleet.decision_log.is_empty() {
        body = body.child(
            div().text_size(px(12.5)).text_color(t.text_muted).child(i18n::tr("No decisions yet")),
        );
    } else {
        for (title, detail) in ws.fleet_decision_log.iter().rev().take(16) {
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

    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };
    v_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .bg(panel_bg)
        .overflow_hidden()
        .child(subheader)
        .child(body)
}

/// Redesigned Vertical-Stacked Changes + Diff Drawer (crisp, zero overlap at 420-480px width)
pub(crate) fn render_fleet_changes_pane(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };
    let elev_bg = Rgba { a: 1.0, ..t.bg_elevated };
    let edit_bg = Rgba { a: 1.0, ..t.bg_editor };

    let subheader = h_flex()
        .h(px(34.0))
        .w_full()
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
                        .font_family("JetBrains Mono")
                        .text_size(px(9.5))
                        .text_color(t.text_secondary)
                        .child(format!("{}", ws.git_changes.len())),
                ),
        )
        .child(close_right_pane_btn(ws, cx));

    let toolbar = h_flex()
        .h(px(32.0))
        .w_full()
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

    // Top scrollable file list (single-line rows, basename + muted dir, ZERO text overlap!)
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
                            .font_family("JetBrains Mono")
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

    // Bottom scrollable full-width diff viewer
    let sel_file = ws.fleet_changes_selected.clone();
    let diff_header = h_flex()
        .h(px(28.0))
        .w_full()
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
                .font_family("JetBrains Mono")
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
                .child(i18n::tr("Select a file from the list above to inspect its live unified git diff.")),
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
                            .font_family("JetBrains Mono")
                            .text_size(px(9.5))
                            .text_color(t.text_muted)
                            .child(format!("{}", ln + 1)),
                    )
                    .child(
                        div()
                            .font_family("JetBrains Mono")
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

/// Image 8 — Embedded Interactive PowerShell Terminal inside Fleet
pub(crate) fn render_fleet_terminal_pane(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let focused = ws.input_target == InputTarget::TerminalInput;

    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };
    let void_bg = Rgba { a: 1.0, ..t.bg_void };
    let subheader = h_flex()
        .h(px(32.0))
        .w_full()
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
                .child(div().text_size(px(11.0)).text_color(t.text_muted).child(format!("⎇ {}", ws.git_branch))),
        )
        .child(close_right_pane_btn(ws, cx));

    let mut term = v_flex()
        .flex_1()
        .w_full()
        .p(px(10.0))
        .gap(px(2.0))
        .bg(void_bg)
        .font_family(ws.settings.terminal_font_family.clone())
        .cursor_text()
        .overflow_hidden()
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
                .child(div().text_size(px(12.0)).text_color(palette.primary).child(format!("PS {}>", ws.project_path)))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Click to start interactive terminal…")),
                ),
        );
    }

    v_flex().flex_1().size_full().child(subheader).child(term)
}

/// Image 9 — Clickable Workspace Files Tree inside Fleet (`Click to open in Editor`)
pub(crate) fn render_fleet_files_pane(ws: &NakrothRootWindow, cx: &mut Context<NakrothRootWindow>) -> Div {
    let t = &ws.theme;
    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };

    let subheader = h_flex()
        .h(px(32.0))
        .w_full()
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

    let mut list = v_flex().flex_1().w_full().py(px(6.0)).bg(panel_bg).overflow_hidden();
    for row in ws.explorer.rows().iter().take(28) {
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

    v_flex().flex_1().size_full().child(subheader).child(list)
}
