use crate::{InputTarget, NakrothRootWindow};
use agent_panel::sound::ChimeEvent;
use fleet_core::{
    git_ops, parse_captain_proposals_from_text, provider_from_agent_key, CaptainProposal,
    CaptainProposalRow, FleetSidePane, ProposalRowStatus, RadarStatus, TaskPhase,
};
use std::path::{Path, PathBuf};

/// System-level protocol instruction prepended when sending a directive to the Fleet Captain
/// so Captain can emit structured task proposals that Nakroth turns into interactive approval cards.
pub fn build_captain_directive_prompt(
    project_name: &str,
    integration_branch: &str,
    existing_tasks: &[fleet_core::FleetTaskNode],
    user_goal: &str,
) -> String {
    let mut task_summary = String::new();
    for t in existing_tasks {
        task_summary.push_str(&format!(
            "- {} [{}] branch=`{}` phase={:?} radar={} (+{} -{}) path={}\n",
            t.id,
            t.title,
            t.branch_name,
            t.phase,
            t.radar.short_badge(),
            t.lines_added,
            t.lines_removed,
            t.worktree_path.display()
        ));
    }
    if task_summary.is_empty() {
        task_summary.push_str("(no active Fleet tasks yet)\n");
    }

    format!(
        "[Nakroth Fleet Captain Protocol]\n\
You are the Fleet Captain coordinating project `{project_name}` (protected integration branch `{integration_branch}`).\n\
Rules:\n\
1. Never merge or commit directly onto `{integration_branch}` — only the human approves and clicks Integrate.\n\
2. When breaking down work into parallel tasks, emit ONE JSON block wrapped in <fleet_proposal>...</fleet_proposal> with this exact schema:\n\
<fleet_proposal>\n\
{{\n\
  \"goal\": \"Short goal title\",\n\
  \"tasks\": [\n\
    {{\"title\": \"Short task title\", \"agent\": \"claude\", \"branch_slug\": \"short-slug\", \"prompt\": \"Exact actionable implementation prompt for this isolated worktree\"}}\n\
  ]\n\
}}\n\
</fleet_proposal>\n\
Valid `agent` values: \"claude\", \"agy\", \"opencode\", \"omp\", \"codex\", \"gemini\", \"pi\", \"gh\".\n\
Active tasks in Fleet:\n{task_summary}\n\
User directive:\n{user_goal}"
    )
}

fn recovered_task_phase(phase: TaskPhase) -> TaskPhase {
    match phase {
        TaskPhase::Working | TaskPhase::Integrating => TaskPhase::Blocked,
        TaskPhase::MergeReady => TaskPhase::ReviewReady,
        other => other,
    }
}

fn task_followup_prompt(task: &fleet_core::FleetTaskNode, message: &str) -> String {
    let mut history = Vec::new();
    let mut remaining = 12_000usize;
    for entry in task.chat_log.iter().rev() {
        if remaining == 0 {
            break;
        }
        let text = entry.text.chars().take(remaining).collect::<String>();
        remaining = remaining.saturating_sub(text.chars().count());
        history.push(format!("{}: {}", entry.role, text));
    }
    history.reverse();
    format!(
        "[Fleet Task `{}` · branch `{}` · worktree `{}`]\nPrevious task conversation:\n{}\n\nFollow-up instruction from user:\n{}\nCommit your task changes on this branch before requesting review; do not commit unrelated changes.",
        task.title, task.branch_name, task.worktree_path.display(), history.join("\n"), message
    )
}

impl NakrothRootWindow {
    /// Persists the complete Fleet state & proposals into the SQLite ledger (`fleet_task_spaces` + `fleet_captain_proposals`).
    pub fn persist_fleet_ledger(&self) {
        let Some(db) = &self.db else {
            return;
        };
        if self.project_path.trim().is_empty() {
            return;
        }
        if let Ok(json) = serde_json::to_string(&self.fleet) {
            let _ = db.save_fleet_state_json(&self.project_path, &json);
        }
        for prop in &self.fleet.proposals {
            if let Ok(rows_json) = serde_json::to_string(&prop.rows) {
                let _ = db.save_fleet_proposal(&prop.id, &self.project_path, &prop.goal, &rows_json);
            }
        }
    }

    /// Loads persisted Fleet tasks, proposals, and recent News ledger events for `self.project_path`.
    pub fn load_fleet_ledger_for_project(&mut self) {
        if !self.git_branch.is_empty() {
            self.fleet.integration_branch = self.git_branch.clone();
        }
        let Some(db) = self.db.clone() else {
            return;
        };
        if self.project_path.trim().is_empty() {
            return;
        }
        if let Ok(Some(raw)) = db.load_fleet_state_json(&self.project_path) {
            if let Ok(mut restored) = serde_json::from_str::<fleet_core::FleetState>(&raw) {
                restored.project_name = self.project_name.clone();
                if !self.git_branch.is_empty() {
                    restored.integration_branch = self.git_branch.clone();
                }
                // A restarted process has no live worker or valid prior merge review.
                for t in &mut restored.tasks {
                    let old_phase = t.phase;
                    t.phase = recovered_task_phase(old_phase);
                    if t.phase == TaskPhase::Blocked && t.phase != old_phase {
                        t.status = fleet_core::WorkerStatus::Waiting;
                        t.error_message = Some("Worker interrupted by restart — resume to continue.".into());
                    }
                    if old_phase == TaskPhase::MergeReady {
                        t.radar = RadarStatus::Unchecked;
                    }
                }
                self.fleet = restored;
                self.fleet_columns = self.fleet.split_columns.clamp(1, 3);
            }
        }
        if !self.git_branch.is_empty() {
            self.fleet.integration_branch = self.git_branch.clone();
        }
        if let Ok(events) = db.list_fleet_task_events(&self.project_path, 80) {
            self.fleet_news_events = events
                .into_iter()
                .map(|ev| {
                    let label = format!("{} · {}", ev.created_at, ev.actor);
                    (label, ev.summary)
                })
                .collect();
        }
    }

    /// Records a Fleet audit event both in-memory (`News` drawer + decision log) and in SQLite `fleet_task_events`.
    pub fn record_fleet_ledger_event(
        &mut self,
        task_id: Option<&str>,
        actor: &str,
        kind: &str,
        summary: &str,
    ) {
        let ts = chrono::Utc::now().format("%H:%M:%S").to_string();
        self.record_fleet_event(&format!("{ts} · {actor}"), summary);
        self.fleet.record_activity(actor, summary.to_string(), 0);
        self.fleet.record_decision(
            actor,
            kind,
            summary.to_string(),
            task_id.map(|s| s.to_string()),
        );
        self.fleet_decision_log
            .push((format!("{actor} · {kind}"), summary.to_string()));
        if self.fleet_decision_log.len() > 80 {
            let ex = self.fleet_decision_log.len() - 80;
            self.fleet_decision_log.drain(..ex);
        }
        if let Some(db) = &self.db {
            if !self.project_path.trim().is_empty() {
                let _ = db.append_fleet_task_event(
                    &self.project_path,
                    task_id,
                    actor,
                    kind,
                    summary,
                );
            }
        }
        self.persist_fleet_ledger();
    }

    /// Spawns a REAL isolated Fleet Task (`1 Task = 1 Branch = 1 Linked Git Worktree`)
    /// and immediately starts the chosen CLI agent inside that isolated worktree directory.
    pub fn spawn_fleet_task_with_worktree(
        &mut self,
        title: &str,
        agent_key: &str,
        prompt: &str,
        parent_id: Option<String>,
    ) -> Result<String, String> {
        if self.project_path.trim().is_empty() {
            return Err("Open a Git project folder first before creating a Fleet worktree task.".to_string());
        }
        let title_clean = title.trim();
        let final_title = if title_clean.is_empty() {
            format!("Task #{}", self.fleet.tasks.len() + 1)
        } else {
            title_clean.to_string()
        };
        let repo_root = PathBuf::from(&self.project_path);
        let integration_branch = git_ops::current_branch(&repo_root)
            .or_else(|| {
                if !self.git_branch.trim().is_empty() {
                    Some(self.git_branch.clone())
                } else if !self.fleet.integration_branch.trim().is_empty() {
                    Some(self.fleet.integration_branch.clone())
                } else {
                    None
                }
            })
            .unwrap_or_default();
        if !integration_branch.is_empty() {
            self.fleet.integration_branch = integration_branch.clone();
        }

        let created = git_ops::create_task_worktree(
            &repo_root,
            &integration_branch,
            &final_title,
            None,
        )?;

        let provider = provider_from_agent_key(agent_key);
        let task_id = self.fleet.spawn_panel_task(
            &final_title,
            &created.branch_name,
            created.worktree_path.clone(),
            provider,
            parent_id,
            fleet_core::FleetPanelKind::AgentWorktree,
            None,
        );

        let effective_prompt = if prompt.trim().is_empty() {
            format!(
                "You are working in isolated Git worktree `{}` on branch `{}` for task `{}`. Inspect the codebase and report your implementation plan.",
                created.worktree_path.display(),
                created.branch_name,
                final_title
            )
        } else {
            prompt.trim().to_string()
        };

        let effective_prompt = format!("{effective_prompt}\n\nCommit your task changes on this branch before requesting review; do not commit unrelated changes.");
        if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
            t.prompt = effective_prompt.clone();
            t.agent_key = agent_key.to_string();
            t.phase = TaskPhase::Working;
            t.radar = RadarStatus::Unchecked;
        }
        self.fleet.push_task_chat(&task_id, "user", effective_prompt.clone());
        if !created.copied_includes.is_empty() {
            self.fleet.push_task_chat(
                &task_id,
                "system",
                format!("Copied .worktreeinclude files: {}", created.copied_includes.join(", ")),
            );
        }

        self.launch_real_fleet_worker_in_worktree(
            task_id.clone(),
            agent_key,
            &created.worktree_path,
            effective_prompt,
        );

        self.refresh_git_state();
        self.record_fleet_ledger_event(
            Some(&task_id),
            "Fleet",
            "worktree_created",
            &format!(
                "Created `{}` (`{}`) with `{agent_key}` at {}",
                final_title,
                created.branch_name,
                created.worktree_path.display()
            ),
        );
        self.play_mascot_chime(ChimeEvent::SkillOrCompact);
        Ok(task_id)
    }

    /// Runs the selected CLI worker binary (or active BYOK HTTP connection fallback)
    /// directly inside the task's isolated `worktree_path`.
    pub fn launch_real_fleet_worker_in_worktree(
        &mut self,
        task_id: String,
        agent_key: &str,
        worktree_path: &Path,
        prompt: String,
    ) {
        let key_lower = agent_key.trim().to_ascii_lowercase();
        let bin = match key_lower.as_str() {
            "agy" | "antigravity" => "agy",
            "omp" => "omp",
            "pi" => "pi",
            "codex" => "codex",
            "opencode" => "opencode",
            "gemini" => "gemini",
            "hermes" => "hermes",
            "qwen" => "qwen",
            "kimi" => "kimi",
            "grok" => "grok",
            "goose" => "goose",
            "aider" => "aider",
            "cursor" | "cursor-agent" => "cursor-agent",
            "gh" | "copilot" => "gh",
            _ => "claude",
        };
        let cwd_str = if worktree_path.is_dir() {
            worktree_path.to_string_lossy().into_owned()
        } else {
            self.project_path.clone()
        };
        let prompt = format!("{}\n\n{prompt}", agent_skills::todos::instructions_for_cli(Path::new(&self.project_path)));
        let final_prompt = if let Some(cu) = computer_use::build_agent_computer_use_prompt_prefix() {
            format!("{cu}{prompt}")
        } else {
            prompt
        };
        let active_model = self.raw_model_id_for_active_thread();
        let mut extra_env: Vec<(String, String)> = vec![("NAKROTH_TODOS_PATH".into(),
            agent_skills::todos::todos_path(Path::new(&self.project_path)).to_string_lossy().into_owned())];
        if let Some(cid) = self.settings.agent_connections.get(&key_lower) {
            if let Some(conn) = self.settings.saved_connections.iter().find(|c| c.id == *cid) {
                let api_k = self.secret_box.get(&conn.id).map(|s| s.to_string()).unwrap_or_default();
                if !conn.base_url.trim().is_empty() {
                    extra_env.push(("OPENAI_BASE_URL".into(), conn.base_url.clone()));
                    extra_env.push(("ANTHROPIC_BASE_URL".into(), conn.base_url.clone()));
                }
                if !api_k.trim().is_empty() {
                    extra_env.push(("OPENAI_API_KEY".into(), api_k.clone()));
                    extra_env.push(("ANTHROPIC_AUTH_TOKEN".into(), api_k));
                }
            }
        }

        if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
            // Live output excludes blank lines. Separate retries without losing previous output.
            if t.output_lines.last().is_some_and(|line| !line.is_empty()) {
                t.output_lines.push(String::new());
            }
            t.last_output_preview.clear();
            t.radar = RadarStatus::Unchecked;
        }
        if let Some(bin_path) = crate::persistent_agent::resolve_cli_path_cached(bin) {
            if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                t.phase = TaskPhase::Working;
                t.status = fleet_core::WorkerStatus::Working;
                t.error_message = None;
                t.unread_done = false;
            }
            let worker_model = active_model.as_deref().filter(|_| {
                acp_client::sync::agent_key_for_provider(&self.current_thread().provider) == bin
            });
            self.fleet_worker_runner.spawn_cli_worker_with_env(
                task_id,
                bin_path,
                cwd_str,
                final_prompt,
                worker_model,
                &extra_env,
                &self.settings.disabled_mcp_servers,
            );
        } else if let Some(conn) = self.settings.saved_connections.first().cloned() {
            let api_key = self
                .secret_box
                .get(&conn.id)
                .map(|s| s.to_string())
                .unwrap_or_default();
            let model = active_model
                .filter(|m| !m.trim().is_empty())
                .or_else(|| conn.fetched_models.first().cloned())
                .unwrap_or_else(|| if conn.api_format.to_ascii_lowercase().contains("gemini") {
                    "gemini-2.5-flash".to_string()
                } else { "gpt-4o".to_string() });
            if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                t.phase = TaskPhase::Working;
                t.status = fleet_core::WorkerStatus::Working;
                t.error_message = None;
                t.unread_done = false;
            }
            self.fleet.push_task_chat(
                &task_id,
                "system",
                format!("CLI `{bin}` unavailable — running via BYOK `{}` ({model}).", conn.name),
            );
            self.fleet_worker_runner.spawn_byok_http_worker(
                task_id,
                conn.base_url,
                api_key,
                model,
                conn.api_format,
                cwd_str,
                final_prompt,
                worktree_path.is_dir(),
            );
        } else {
            let msg = format!(
                "CLI `{bin}` not found on PATH and no BYOK connection configured. Install `{bin}` or add a provider in Settings › Connections."
            );
            if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                t.phase = TaskPhase::Failed;
                t.status = fleet_core::WorkerStatus::Waiting;
                t.error_message = Some(msg.clone());
                t.last_output_preview = msg.clone();
            }
            self.fleet.push_task_chat(&task_id, "system", msg.clone());
            self.record_fleet_ledger_event(Some(&task_id), "Fleet", "worker_missing_cli", &msg);
        }
    }

    /// Stops a running Fleet worker process and marks the task `Blocked`.
    pub fn stop_fleet_task_worker(&mut self, task_id: &str) {
        self.fleet_worker_runner.kill_worker(task_id);
        self.fleet.set_task_phase(task_id, TaskPhase::Blocked);
        if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
            t.error_message = Some("Paused by user — send a follow-up or click Resume".to_string());
        }
        self.fleet.push_task_chat(
            task_id,
            "system",
            "Worker stopped by user.".to_string(),
        );
        self.record_fleet_ledger_event(
            Some(task_id),
            "User",
            "worker_stopped",
            &format!("Stopped worker `{task_id}`"),
        );
    }

    /// Recomputes real git diff stats & unified diff for a task worktree against the integration branch.
    pub fn refresh_fleet_task_diff(&mut self, task_id: &str) {
        let base_branch = self.fleet.integration_branch.clone();
        let wt_opt = self
            .fleet
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .map(|t| t.worktree_path.clone());
        let Some(wt_path) = wt_opt else {
            return;
        };
        let summary = git_ops::worktree_diff_summary(&wt_path, &base_branch);
        if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
            t.lines_added = summary.lines_added;
            t.lines_removed = summary.lines_removed;
            t.changed_files = summary.files;
            t.diff_preview = summary.unified_diff;
        }
    }

    /// Runs 100% read-only Conflict Radar (`git merge-tree --write-tree`) for a task against `main`.
    /// Also refreshes the task's real git diff counts.
    pub fn run_fleet_conflict_radar(&mut self, task_id: &str) {
        self.refresh_fleet_task_diff(task_id);
        if self.project_path.trim().is_empty() {
            if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                t.radar = RadarStatus::Error("Open a Git project folder first.".to_string());
            }
            return;
        }
        let repo_root = PathBuf::from(&self.project_path);
        let integration_branch = git_ops::current_branch(&repo_root)
            .or_else(|| {
                if !self.git_branch.trim().is_empty() {
                    Some(self.git_branch.clone())
                } else if !self.fleet.integration_branch.trim().is_empty() {
                    Some(self.fleet.integration_branch.clone())
                } else {
                    None
                }
            })
            .unwrap_or_default();
        if !integration_branch.is_empty() {
            self.fleet.integration_branch = integration_branch.clone();
        }
        let Some((task_branch, task_title, wt_path)) = self
            .fleet
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .map(|t| (t.branch_name.clone(), t.title.clone(), t.worktree_path.clone()))
        else {
            return;
        };

        let res = match git_ops::task_worktree_has_uncommitted_changes(&wt_path) {
            Ok(false) => git_ops::check_conflict_radar(&repo_root, &integration_branch, &task_branch),
            Ok(true) => git_ops::RadarResult::Unavailable("Task worktree has uncommitted changes. Commit task changes before review.".into()),
            Err(err) => git_ops::RadarResult::Unavailable(err),
        };
        let (new_radar, summary_msg, promote_merge_ready) = match res {
            git_ops::RadarResult::Clean => (
                RadarStatus::Clean,
                format!("Conflict Radar ✓ clean: `{task_branch}` merges cleanly into `{integration_branch}`"),
                true,
            ),
            git_ops::RadarResult::Conflicts(files) => (
                RadarStatus::Conflicts(files.clone()),
                format!(
                    "Conflict Radar ✗ detected {} conflict(s) in `{task_branch}`: {}",
                    files.len(),
                    files.join(", ")
                ),
                false,
            ),
            git_ops::RadarResult::Unavailable(reason) => (
                RadarStatus::Error(reason.clone()),
                format!("Conflict Radar unavailable for `{task_title}`: {reason}"),
                false,
            ),
        };

        if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
            t.radar = new_radar;
            if promote_merge_ready && t.phase == TaskPhase::ReviewReady {
                t.phase = TaskPhase::MergeReady;
            } else if !promote_merge_ready && t.phase == TaskPhase::MergeReady {
                t.phase = TaskPhase::ReviewReady;
            }
        }
        self.record_fleet_ledger_event(Some(task_id), "Radar", "conflict_radar", &summary_msg);
    }

    /// Human-only Safe Integrate (`git merge --no-ff`) with main protection gate and auto-abort.
    pub fn integrate_fleet_task(&mut self, task_id: &str) -> Result<String, String> {
        if self.project_path.trim().is_empty() {
            return Err("Open a Git project folder first before integrating.".to_string());
        }
        let repo_root = PathBuf::from(&self.project_path);
        let integration_branch = git_ops::current_branch(&repo_root)
            .or_else(|| {
                if !self.git_branch.trim().is_empty() {
                    Some(self.git_branch.clone())
                } else if !self.fleet.integration_branch.trim().is_empty() {
                    Some(self.fleet.integration_branch.clone())
                } else {
                    None
                }
            })
            .unwrap_or_default();
        if integration_branch.is_empty() {
            return Err("Could not determine the active integration branch.".to_string());
        }
        self.fleet.integration_branch = integration_branch.clone();
        let Some((task_branch, task_title, wt_path)) = self
            .fleet
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .map(|t| (t.branch_name.clone(), t.title.clone(), t.worktree_path.clone()))
        else {
            return Err(format!("Task `{task_id}` not found"));
        };

        if !matches!(self.fleet.tasks.iter().find(|t| t.id == task_id).map(|t| t.phase), Some(TaskPhase::ReviewReady | TaskPhase::MergeReady)) {
            return Err("Task must finish work before integration.".into());
        }
        self.run_fleet_conflict_radar(task_id);
        if !matches!(self.fleet.tasks.iter().find(|t| t.id == task_id), Some(t) if t.phase == TaskPhase::MergeReady && t.radar == RadarStatus::Clean) {
            return Err("Conflict Radar has not cleared this task for integration.".into());
        }
        self.fleet.set_task_phase(task_id, TaskPhase::Integrating);
        let outcome = git_ops::safe_integrate_task(
            &repo_root,
            &integration_branch,
            &task_branch,
            &task_title,
            Some(&wt_path),
        );

        match outcome {
            Ok(ok) => {
                self.fleet.set_task_phase(task_id, TaskPhase::Integrated);
                if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                    t.radar = RadarStatus::Clean;
                    t.error_message = None;
                }
                self.fleet.push_task_chat(task_id, "system", ok.summary.clone());
                self.record_fleet_ledger_event(
                    Some(task_id),
                    "User",
                    "integrated",
                    &ok.summary,
                );
                self.refresh_git_state();

                // Re-check Conflict Radar on all other non-integrated tasks because `main` just advanced!
                let other_ids: Vec<String> = self
                    .fleet
                    .tasks
                    .iter()
                    .filter(|t| {
                        t.id != task_id
                            && matches!(t.phase, TaskPhase::ReviewReady | TaskPhase::MergeReady)
                    })
                    .map(|t| t.id.clone())
                    .collect();
                for oid in other_ids {
                    self.run_fleet_conflict_radar(&oid);
                }

                self.play_mascot_chime(ChimeEvent::TurnDone);
                Ok(ok.summary)
            }
            Err(err) => {
                self.fleet.set_task_phase(task_id, TaskPhase::ReviewReady);
                if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                    t.error_message = Some(err.clone());
                }
                self.fleet.push_task_chat(task_id, "system", format!("Integrate blocked: {err}"));
                self.record_fleet_ledger_event(
                    Some(task_id),
                    "Fleet",
                    "integrate_blocked",
                    &err,
                );
                Err(err)
            }
        }
    }

    /// Direct human intervention: sends a follow-up prompt directly to the task's isolated worktree.
    pub fn send_fleet_task_followup(&mut self, task_id: &str, message: &str) {
        let msg = message.trim();
        if msg.is_empty() {
            return;
        }
        if self.fleet.tasks.iter().any(|t| t.id == task_id && t.phase == TaskPhase::Working) {
            self.fleet.push_task_chat(task_id, "system", "Wait for this worker to finish or pause it before sending a follow-up.".into());
            return;
        }
        let Some((agent_key, wt_path, title, wrapped)) = self
            .fleet
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .map(|t| {
                (
                    if t.agent_key.is_empty() {
                        acp_client::sync::agent_key_for_provider(&t.provider).to_string()
                    } else {
                        t.agent_key.clone()
                    },
                    t.worktree_path.clone(),
                    t.title.clone(),
                    task_followup_prompt(t, msg),
                )
            })
        else {
            return;
        };

        self.fleet.push_task_chat(task_id, "user", msg.to_string());
        self.launch_real_fleet_worker_in_worktree(
            task_id.to_string(),
            &agent_key,
            &wt_path,
            wrapped,
        );
        self.record_fleet_ledger_event(
            Some(task_id),
            "User",
            "task_followup",
            &format!("Sent follow-up to `{title}`: {}", msg.chars().take(72).collect::<String>()),
        );
    }

    /// Asks the task worker inside its own worktree to rebase/resolve conflicts detected by Conflict Radar.
    pub fn ask_fleet_task_fix_conflicts(&mut self, task_id: &str) {
        let integration_branch = self.fleet.integration_branch.clone();
        let conflict_list = self
            .fleet
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .map(|t| match &t.radar {
                RadarStatus::Conflicts(files) => files.join(", "),
                _ => "conflicting files".to_string(),
            })
            .unwrap_or_else(|| "conflicting files".to_string());

        self.fleet.set_task_phase(task_id, TaskPhase::ChangesRequested);
        let prompt = format!(
            "Conflict Radar reported merge conflicts against `{integration_branch}` in: {conflict_list}. \
Rebase or merge `{integration_branch}` into this task branch cleanly, resolve all conflicts without losing functionality, verify the build/tests pass, and commit your task changes before review."
        );
        self.send_fleet_task_followup(task_id, &prompt);
    }

    /// Opens an independent interactive PTY terminal for THIS task's isolated worktree.
    pub fn open_fleet_task_terminal(&mut self, task_id: &str) {
        let Some((wt_path, title)) = self
            .fleet
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .map(|t| (t.worktree_path.clone(), t.title.clone()))
        else {
            return;
        };
        if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
            t.side_pane = Some(FleetSidePane::Terminal);
        }
        if self.fleet_task_ptys.contains_key(task_id) {
            self.fleet_active_terminal_task_id = Some(task_id.to_string());
            self.input_target = InputTarget::TerminalInput;
            return;
        }
        if !wt_path.is_dir() {
            let msg = format!(
                "Cannot open terminal: worktree directory missing at `{}`",
                wt_path.display()
            );
            if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                t.error_message = Some(msg.clone());
            }
            self.fleet.push_task_chat(task_id, "system", msg);
            return;
        }
        let (cols, rows) = self.compute_terminal_grid_size();
        let profile = self.terminal_shell_profile.clone();
        let cwd_str = wt_path.to_string_lossy().into_owned();
        match crate::pty_terminal::InteractivePtySession::spawn_with_scrollback(
            &profile,
            &cwd_str,
            cols,
            rows,
            None,
            self.settings.terminal_scrollback,
        ) {
            Ok(sess) => {
                self.terminal_lines
                    .push(format!("--- Fleet Worktree Terminal ({title} · {cwd_str}) ---"));
                self.fleet_task_ptys.insert(task_id.to_string(), sess);
                self.fleet_active_terminal_task_id = Some(task_id.to_string());
                self.input_target = InputTarget::TerminalInput;
            }
            Err(err) => {
                let msg = format!("Failed to start worktree terminal in `{cwd_str}`: {err}");
                if let Some(t) = self.fleet.tasks.iter_mut().find(|t| t.id == task_id) {
                    t.error_message = Some(msg.clone());
                }
                self.fleet.push_task_chat(task_id, "system", msg);
            }
        }
    }

    /// Removes a Fleet task and optionally cleans up its Git worktree + task branch.
    pub fn remove_fleet_task_with_cleanup(&mut self, task_id: &str, delete_worktree: bool) {
        self.fleet_worker_runner.kill_worker(task_id);
        if let Some(mut pty) = self.fleet_task_ptys.remove(task_id) {
            pty.close();
        }
        let Some(idx) = self.fleet.tasks.iter().position(|t| t.id == task_id) else {
            return;
        };
        let Some(removed) = self.fleet.remove_task(idx) else {
            return;
        };
        if delete_worktree {
            let repo_root = PathBuf::from(&self.project_path);
            let _ = git_ops::remove_task_worktree(
                &repo_root,
                &removed.worktree_path,
                Some(&removed.branch_name),
            );
            self.refresh_git_state();
        }
        self.fleet_task_drafts.remove(task_id);
        self.record_fleet_ledger_event(
            Some(task_id),
            "User",
            "task_removed",
            &format!(
                "Removed task `{}`{}",
                removed.title,
                if delete_worktree { " + cleaned worktree" } else { "" }
            ),
        );
    }

    /// Executes the single context-aware Next Action button for a Fleet Task Card.
    pub fn execute_fleet_task_next_action(&mut self, task_id: &str) {
        let Some((phase, radar, prompt, agent_key, wt_path)) = self
            .fleet
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .map(|t| {
                (
                    t.phase,
                    t.radar.clone(),
                    t.prompt.clone(),
                    t.agent_key.clone(),
                    t.worktree_path.clone(),
                )
            })
        else {
            return;
        };

        match phase {
            TaskPhase::Planned | TaskPhase::Blocked | TaskPhase::Failed | TaskPhase::ChangesRequested => {
                let p = if prompt.trim().is_empty() {
                    "Continue working on this task in the isolated worktree.".to_string()
                } else {
                    prompt
                };
                self.launch_real_fleet_worker_in_worktree(
                    task_id.to_string(),
                    &agent_key,
                    &wt_path,
                    p,
                );
            }
            TaskPhase::Working => {
                self.stop_fleet_task_worker(task_id);
            }
            TaskPhase::ReviewReady => match radar {
                RadarStatus::Clean => {
                    let _ = self.integrate_fleet_task(task_id);
                }
                RadarStatus::Conflicts(_) => {
                    self.ask_fleet_task_fix_conflicts(task_id);
                }
                RadarStatus::Unchecked | RadarStatus::Error(_) => {
                    self.run_fleet_conflict_radar(task_id);
                }
            },
            TaskPhase::MergeReady => match radar {
                RadarStatus::Conflicts(_) => {
                    self.ask_fleet_task_fix_conflicts(task_id);
                }
                _ => {
                    let _ = self.integrate_fleet_task(task_id);
                }
            },
            TaskPhase::Integrating => {}
            TaskPhase::Integrated => {
                self.remove_fleet_task_with_cleanup(task_id, true);
            }
        }
    }

    /// Submits the interactive `+ Task` form, creating a real Git worktree and running the selected CLI agent.
    pub fn submit_fleet_new_task_form(&mut self) {
        let title = self.fleet_new_task_title.trim().to_string();
        let prompt = self.fleet_new_task_prompt.trim().to_string();
        let agent = self.fleet_new_task_agent.trim().to_string();
        let agent_key = if agent.is_empty() {
            acp_client::sync::agent_key_for_provider(&self.active_thread.provider).to_string()
        } else {
            agent
        };

        if title.is_empty() && prompt.is_empty() {
            self.fleet_new_task_error = "Enter a task title or prompt first.".to_string();
            return;
        }
        let final_title = if title.is_empty() {
            prompt.chars().take(34).collect::<String>()
        } else {
            title
        };

        match self.spawn_fleet_task_with_worktree(&final_title, &agent_key, &prompt, None) {
            Ok(_) => {
                self.fleet_new_task_open = false;
                self.fleet_new_task_title.clear();
                self.fleet_new_task_prompt.clear();
                self.fleet_new_task_error.clear();
                self.input_target = InputTarget::None;
            }
            Err(err) => {
                self.fleet_new_task_error = err;
            }
        }
    }

    /// Creates a structured Captain Proposal card with 3 reviewable lanes (user approves/rejects each row).
    pub fn create_captain_mission_proposal(&mut self, goal_raw: &str) {
        let goal = if goal_raw.trim().is_empty() {
            format!("Mission for {}", self.project_name)
        } else {
            goal_raw.trim().to_string()
        };
        let default_agent = acp_client::sync::agent_key_for_provider(&self.active_thread.provider)
            .to_string();
        let ts = chrono::Utc::now();
        let prop = CaptainProposal {
            id: format!("prop-{}", ts.timestamp_millis()),
            goal: goal.clone(),
            created_at: ts.format("%H:%M:%S").to_string(),
            rows: vec![
                CaptainProposalRow {
                    id: "row-1".to_string(),
                    title: format!("Core & Data: {}", goal.chars().take(24).collect::<String>()),
                    agent_key: default_agent.clone(),
                    branch_slug: git_ops::sanitize_branch_slug(&format!("core-{goal}")),
                    prompt: format!(
                        "Implement the core logic, data models, and error handling for: {goal}. Keep changes scoped and compile-checked."
                    ),
                    status: ProposalRowStatus::Pending,
                    task_id: None,
                    error: None,
                },
                CaptainProposalRow {
                    id: "row-2".to_string(),
                    title: format!("UI & Wiring: {}", goal.chars().take(24).collect::<String>()),
                    agent_key: default_agent.clone(),
                    branch_slug: git_ops::sanitize_branch_slug(&format!("ui-{goal}")),
                    prompt: format!(
                        "Wire the interactive UI views, actions, and state updates for: {goal}. Ensure clean layout and zero warnings."
                    ),
                    status: ProposalRowStatus::Pending,
                    task_id: None,
                    error: None,
                },
                CaptainProposalRow {
                    id: "row-3".to_string(),
                    title: format!("Tests & QA: {}", goal.chars().take(24).collect::<String>()),
                    agent_key: default_agent,
                    branch_slug: git_ops::sanitize_branch_slug(&format!("tests-{goal}")),
                    prompt: format!(
                        "Add focused unit and integration tests verifying all edge cases for: {goal}, and run the test suite."
                    ),
                    status: ProposalRowStatus::Pending,
                    task_id: None,
                    error: None,
                },
            ],
        };
        self.fleet.captain_last_directive = goal.clone();
        self.fleet.proposals.insert(0, prop);
        self.record_fleet_ledger_event(
            None,
            "Captain",
            "proposal_created",
            &format!("Proposed 3 parallel worktree tasks for `{goal}` — awaiting user approval"),
        );
        self.play_mascot_chime(ChimeEvent::SkillOrCompact);
    }

    /// Approves a single row in a Captain Proposal: creates its real Git worktree and spawns the CLI agent.
    pub fn approve_captain_proposal_row(&mut self, proposal_id: &str, row_idx: usize) {
        let Some((title, agent_key, prompt)) = self
            .fleet
            .proposals
            .iter()
            .find(|p| p.id == proposal_id)
            .and_then(|p| p.rows.get(row_idx))
            .map(|r| (r.title.clone(), r.agent_key.clone(), r.prompt.clone()))
        else {
            return;
        };

        if let Some(row) = self
            .fleet
            .proposals
            .iter_mut()
            .find(|p| p.id == proposal_id)
            .and_then(|p| p.rows.get_mut(row_idx))
        {
            row.status = ProposalRowStatus::Running;
            row.error = None;
        }

        match self.spawn_fleet_task_with_worktree(&title, &agent_key, &prompt, None) {
            Ok(tid) => {
                if let Some(row) = self
                    .fleet
                    .proposals
                    .iter_mut()
                    .find(|p| p.id == proposal_id)
                    .and_then(|p| p.rows.get_mut(row_idx))
                {
                    row.status = ProposalRowStatus::Approved;
                    row.task_id = Some(tid);
                    row.error = None;
                }
            }
            Err(err) => {
                if let Some(row) = self
                    .fleet
                    .proposals
                    .iter_mut()
                    .find(|p| p.id == proposal_id)
                    .and_then(|p| p.rows.get_mut(row_idx))
                {
                    row.status = ProposalRowStatus::Failed;
                    row.error = Some(err.clone());
                }
                self.record_fleet_ledger_event(None, "Captain", "proposal_failed", &err);
            }
        }
        self.persist_fleet_ledger();
    }

    /// Approves all Pending / Failed rows of a Captain Proposal.
    pub fn approve_all_captain_proposal(&mut self, proposal_id: &str) {
        let indices: Vec<usize> = self
            .fleet
            .proposals
            .iter()
            .find(|p| p.id == proposal_id)
            .map(|p| {
                p.rows
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| matches!(r.status, ProposalRowStatus::Pending | ProposalRowStatus::Failed))
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default();
        for idx in indices {
            self.approve_captain_proposal_row(proposal_id, idx);
        }
    }

    /// Rejects a single row in a Captain Proposal.
    pub fn reject_captain_proposal_row(&mut self, proposal_id: &str, row_idx: usize) {
        let mut title = String::new();
        if let Some(row) = self
            .fleet
            .proposals
            .iter_mut()
            .find(|p| p.id == proposal_id)
            .and_then(|p| p.rows.get_mut(row_idx))
        {
            row.status = ProposalRowStatus::Rejected;
            title = row.title.clone();
        }
        if !title.is_empty() {
            self.record_fleet_ledger_event(
                None,
                "User",
                "proposal_rejected",
                &format!("Rejected proposed task `{title}`"),
            );
        } else {
            self.persist_fleet_ledger();
        }
    }

    /// Dismisses a completed/reviewed proposal card from the Stage.
    pub fn dismiss_captain_proposal(&mut self, proposal_id: &str) {
        self.fleet.proposals.retain(|p| p.id != proposal_id);
        self.persist_fleet_ledger();
    }

    /// Scans the most recent AssistantMarkdown block on the active thread
    /// and automatically converts any `<fleet_proposal>...</fleet_proposal>` JSON emitted by
    /// the Captain into a live interactive approval card (even if user temporarily switched tabs).
    pub fn maybe_ingest_captain_proposal_from_active_thread(&mut self) {
        let last_assistant = self
            .active_thread
            .blocks
            .iter()
            .rev()
            .find_map(|b| match b {
                agent_panel::chat::TranscriptBlock::AssistantMarkdown { message_id, text } => {
                    Some((message_id.clone(), text.clone()))
                }
                _ => None,
            });
        let Some((msg_id, text)) = last_assistant else {
            return;
        };
        if self.fleet_last_parsed_captain_msg_id == msg_id {
            return;
        }
        if let Some(mut prop) = parse_captain_proposals_from_text(&text) {
            self.fleet_last_parsed_captain_msg_id = msg_id;
            let row_count = prop.rows.len();
            let goal = prop.goal.clone();
            // Deduplicate identical goal proposals if Captain repeated
            prop.id = format!("prop-{}", chrono::Utc::now().timestamp_millis());
            self.fleet.captain_last_directive = goal.clone();
            self.fleet.proposals.insert(0, prop);
            self.record_fleet_ledger_event(
                None,
                "Captain",
                "captain_proposed",
                &format!("Captain proposed {row_count} task(s) for `{goal}` — click Approve to spawn"),
            );
        }
    }
}

#[cfg(test)]
mod fleet_behavior_tests {
    use super::*;

    #[test]
    fn interrupted_worker_needs_review_before_integration() {
        assert_eq!(recovered_task_phase(TaskPhase::Working), TaskPhase::Blocked);
        assert_eq!(recovered_task_phase(TaskPhase::Integrating), TaskPhase::Blocked);
        assert_eq!(recovered_task_phase(TaskPhase::MergeReady), TaskPhase::ReviewReady);
        assert_eq!(recovered_task_phase(TaskPhase::Integrated), TaskPhase::Integrated);
    }

    #[test]
    fn followup_carries_prior_task_conversation() {
        let mut fleet = fleet_core::FleetState::new("project", "main");
        let id = fleet.spawn_task("Implement search", "task/search", PathBuf::from("search-wt"),
            acp_client::AgentProviderKind::CodexCli, None);
        fleet.push_task_chat(&id, "user", "Build search indexing".into());
        fleet.push_task_chat(&id, "agent", "Indexed documents; query is unfinished".into());
        let prompt = task_followup_prompt(&fleet.tasks[0], "Finish query");
        assert!(prompt.contains("Build search indexing"));
        assert!(prompt.contains("Indexed documents; query is unfinished"));
        assert!(prompt.contains("Finish query"));
    }
}
