pub mod formation;
pub mod git_ops;
pub mod sdlc;

use acp_client::{AgentActivityState, AgentProviderKind};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Canonical Fleet Formation Layout (Contract 2.2)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FleetFormationLayout {
    Hub,
    Fan,
    Tree,
    Card,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FleetTabKind {
    Formation,
    DecisionLog,
    ChangesDiff,
    Terminal,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkerStatus {
    Working,
    Waiting,
    Done,
    Idle,
}

/// Real Fleet task lifecycle state machine (1 Task = 1 Branch = 1 Worktree).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TaskPhase {
    #[default]
    Planned,
    Working,
    Blocked,
    ReviewReady,
    MergeReady,
    Integrating,
    Integrated,
    ChangesRequested,
    Failed,
}

impl TaskPhase {
    pub fn label(&self) -> &'static str {
        match self {
            TaskPhase::Planned => "Planned",
            TaskPhase::Working => "Working",
            TaskPhase::Blocked => "Blocked",
            TaskPhase::ReviewReady => "Review Ready",
            TaskPhase::MergeReady => "Merge Ready",
            TaskPhase::Integrating => "Integrating",
            TaskPhase::Integrated => "Integrated",
            TaskPhase::ChangesRequested => "Fix Requested",
            TaskPhase::Failed => "Failed",
        }
    }

    pub fn glyph(&self) -> &'static str {
        match self {
            TaskPhase::Planned => "○",
            TaskPhase::Working => "●",
            TaskPhase::Blocked => "▲",
            TaskPhase::ReviewReady => "◆",
            TaskPhase::MergeReady => "✓",
            TaskPhase::Integrating => "⟳",
            TaskPhase::Integrated => "✔",
            TaskPhase::ChangesRequested => "↺",
            TaskPhase::Failed => "✕",
        }
    }

    /// Single context-aware primary Next Action label for a task card.
    pub fn next_action_label(&self, radar: &RadarStatus) -> &'static str {
        match self {
            TaskPhase::Planned => "Run Worker",
            TaskPhase::Working => "Stop",
            TaskPhase::Blocked => "Resume",
            TaskPhase::ReviewReady => match radar {
                RadarStatus::Clean => "Integrate → main",
                RadarStatus::Conflicts(_) => "Ask Fix Conflicts",
                RadarStatus::Unchecked | RadarStatus::Error(_) => "Check Radar",
            },
            TaskPhase::MergeReady => match radar {
                RadarStatus::Conflicts(_) => "Ask Fix Conflicts",
                _ => "Integrate → main",
            },
            TaskPhase::Integrating => "Integrating…",
            TaskPhase::Integrated => "Clean Worktree",
            TaskPhase::ChangesRequested => "Run Fix",
            TaskPhase::Failed => "Retry",
        }
    }
}

/// Read-only Conflict Radar status (`git merge-tree --write-tree`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RadarStatus {
    #[default]
    Unchecked,
    Clean,
    Conflicts(Vec<String>),
    Error(String),
}

impl RadarStatus {
    pub fn short_badge(&self) -> String {
        match self {
            RadarStatus::Unchecked => "Radar —".to_string(),
            RadarStatus::Clean => "Radar ✓".to_string(),
            RadarStatus::Conflicts(files) => format!("Radar ✗ ({})", files.len()),
            RadarStatus::Error(_) => "Radar !".to_string(),
        }
    }
}

/// Per-task toggleable side pane inside each pinned Stage Card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FleetSidePane {
    Changes,
    Terminal,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ProposalRowStatus {
    #[default]
    Pending,
    Running,
    Approved,
    Rejected,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptainProposalRow {
    pub id: String,
    pub title: String,
    pub agent_key: String,
    pub branch_slug: String,
    pub prompt: String,
    #[serde(default)]
    pub status: ProposalRowStatus,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptainProposal {
    pub id: String,
    pub goal: String,
    pub created_at: String,
    pub rows: Vec<CaptainProposalRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskChatEntry {
    pub role: String, // "user" | "agent" | "system"
    pub timestamp: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttentionItem {
    pub task_id: String,
    pub title: String,
    pub branch_name: String,
    pub phase: TaskPhase,
    pub radar: RadarStatus,
    pub lines_added: usize,
    pub lines_removed: usize,
    pub summary: String,
    pub priority: u8, // 0=Blocked, 1=Failed, 2=ReviewReady/MergeReady, 3=UnreadDone
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FleetPanelKind {
    #[default]
    AgentHere,
    AgentWorktree,
    Terminal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetActivityEntry {
    pub timestamp: String,
    pub actor: String,
    pub summary: String,
    pub accent_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetTaskNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub title: String,
    pub worktree_path: PathBuf,
    pub branch_name: String,
    pub provider: AgentProviderKind,
    pub status: WorkerStatus,
    pub activity: AgentActivityState,
    pub lines_added: usize,
    pub lines_removed: usize,
    pub is_adopted_worktree: bool,
    #[serde(default)]
    pub accent_index: usize,
    #[serde(default)]
    pub panel_kind: FleetPanelKind,
    #[serde(default)]
    pub thread_id: Option<String>,
    #[serde(default)]
    pub used_tokens: u64,
    #[serde(default = "default_fleet_max_tokens")]
    pub max_tokens: u64,
    #[serde(default)]
    pub last_output_preview: String,
    #[serde(default)]
    pub phase: TaskPhase,
    #[serde(default)]
    pub radar: RadarStatus,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub agent_key: String,
    #[serde(default)]
    pub unread_done: bool,
    #[serde(default)]
    pub side_pane: Option<FleetSidePane>,
    #[serde(default)]
    pub output_lines: Vec<String>,
    #[serde(default)]
    pub chat_log: Vec<TaskChatEntry>,
    #[serde(default)]
    pub changed_files: Vec<(String, usize, usize)>,
    #[serde(default)]
    pub diff_preview: String,
    #[serde(default)]
    pub error_message: Option<String>,
}

fn default_fleet_max_tokens() -> u64 {
    200_000
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptainDecisionEvent {
    pub id: u64,
    pub timestamp: String,
    pub actor: String,
    pub kind: String,
    pub summary: String,
    pub task_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetState {
    pub project_name: String,
    pub integration_branch: String,
    pub captain_appointed: Option<String>,
    pub active_tab: FleetTabKind,
    pub layout: FleetFormationLayout,
    pub split_columns: u8, // 1 ([0]), 2 ([00]), 3 ([000])
    pub tasks: Vec<FleetTaskNode>,
    pub decision_log: Vec<CaptainDecisionEvent>,
    pub branched_today: usize,
    pub integrated_today: usize,
    #[serde(default)]
    pub lineage_collapsed: bool,
    #[serde(default)]
    pub selected_task_idx: usize,
    #[serde(default)]
    pub expanded_task_idx: Option<usize>,
    #[serde(default)]
    pub activity_feed: Vec<FleetActivityEntry>,
    #[serde(default)]
    pub pinned_task_ids: Vec<String>,
    #[serde(default)]
    pub proposals: Vec<CaptainProposal>,
    #[serde(default)]
    pub captain_last_directive: String,
    #[serde(default)]
    pub captain_used_tokens: u64,
}

impl FleetState {
    pub fn new(project_name: &str, integration_branch: &str) -> Self {
        Self {
            project_name: project_name.to_string(),
            integration_branch: integration_branch.to_string(),
            captain_appointed: None,
            active_tab: FleetTabKind::Formation,
            layout: FleetFormationLayout::Fan,
            split_columns: 2,
            tasks: Vec::new(),
            decision_log: Vec::new(),
            branched_today: 0,
            integrated_today: 0,
            lineage_collapsed: false,
            selected_task_idx: 0,
            expanded_task_idx: None,
            activity_feed: Vec::new(),
            pinned_task_ids: Vec::new(),
            proposals: Vec::new(),
            captain_last_directive: String::new(),
            captain_used_tokens: 0,
        }
    }

    pub fn appoint_captain(&mut self, agent_label: &str) {
        self.captain_appointed = Some(agent_label.to_string());
        self.record_decision(
            "User",
            "captain_appointed",
            format!("Appointed {agent_label} as Fleet Captain for {}", self.project_name),
            None,
        );
    }

    pub fn adopt_worktree(&mut self, path: PathBuf, branch: &str) -> String {
        if let Some(existing) = self
            .tasks
            .iter()
            .find(|t| t.worktree_path == path || t.branch_name == branch)
        {
            return existing.id.clone();
        }
        let idx = self.tasks.len();
        let id = format!("wt-{}", idx + 1);
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("worktree")
            .to_string();
        self.tasks.push(FleetTaskNode {
            id: id.clone(),
            parent_id: None,
            title: title.clone(),
            worktree_path: path,
            branch_name: branch.to_string(),
            provider: AgentProviderKind::ClaudeCodeCli,
            status: WorkerStatus::Idle,
            activity: AgentActivityState::Idle,
            lines_added: 0,
            lines_removed: 0,
            is_adopted_worktree: true,
            accent_index: idx % 8,
            panel_kind: FleetPanelKind::AgentWorktree,
            thread_id: None,
            used_tokens: 0,
            max_tokens: default_fleet_max_tokens(),
            last_output_preview: String::new(),
            phase: TaskPhase::ReviewReady,
            radar: RadarStatus::Unchecked,
            prompt: String::new(),
            agent_key: "claude".to_string(),
            unread_done: false,
            side_pane: None,
            output_lines: Vec::new(),
            chat_log: Vec::new(),
            changed_files: Vec::new(),
            diff_preview: String::new(),
            error_message: None,
        });
        self.pin_task_if_room(&id);
        let actor = self
            .captain_appointed
            .clone()
            .unwrap_or_else(|| "Fleet".to_string());
        self.record_activity(&actor, format!("Adopted worktree `{title}` ({branch})"), idx % 8);
        self.record_decision(
            &actor,
            "worktree_adopted",
            format!("Adopted worktree `{title}` ({branch}) into Fleet"),
            Some(id.clone()),
        );
        id
    }

    pub fn spawn_task(
        &mut self,
        title: &str,
        branch_name: &str,
        worktree_path: PathBuf,
        provider: AgentProviderKind,
        parent_id: Option<String>,
    ) -> String {
        self.spawn_panel_task(
            title,
            branch_name,
            worktree_path,
            provider,
            parent_id,
            FleetPanelKind::AgentWorktree,
            None,
        )
    }

    pub fn spawn_panel_task(
        &mut self,
        title: &str,
        branch_name: &str,
        worktree_path: PathBuf,
        provider: AgentProviderKind,
        parent_id: Option<String>,
        panel_kind: FleetPanelKind,
        thread_id: Option<String>,
    ) -> String {
        let next_num = self
            .tasks
            .iter()
            .filter_map(|t| t.id.strip_prefix("task-").and_then(|n| n.parse::<usize>().ok()))
            .max()
            .unwrap_or(self.tasks.len())
            + 1;
        let idx = self.tasks.len();
        let id = format!("task-{next_num}");
        let accent = idx % 8;
        let agent_key = acp_client::sync::agent_key_for_provider(&provider).to_string();
        self.tasks.push(FleetTaskNode {
            id: id.clone(),
            parent_id,
            title: title.to_string(),
            worktree_path,
            branch_name: branch_name.to_string(),
            provider,
            status: WorkerStatus::Working,
            activity: AgentActivityState::Thinking,
            lines_added: 0,
            lines_removed: 0,
            is_adopted_worktree: panel_kind == FleetPanelKind::AgentWorktree,
            accent_index: accent,
            panel_kind,
            thread_id,
            used_tokens: 0,
            max_tokens: default_fleet_max_tokens(),
            last_output_preview: String::new(),
            phase: TaskPhase::Working,
            radar: RadarStatus::Unchecked,
            prompt: String::new(),
            agent_key,
            unread_done: false,
            side_pane: None,
            output_lines: Vec::new(),
            chat_log: Vec::new(),
            changed_files: Vec::new(),
            diff_preview: String::new(),
            error_message: None,
        });
        self.selected_task_idx = idx;
        self.pin_task_if_room(&id);
        self.branched_today += 1;
        let actor = self
            .captain_appointed
            .clone()
            .unwrap_or_else(|| "Captain".to_string());
        self.record_activity(
            title,
            format!("Spawned {:?} on `{branch_name}`", panel_kind),
            accent,
        );
        self.record_decision(
            &actor,
            "task_spawned",
            format!("Spawned worker `{title}` on branch `{branch_name}`"),
            Some(id.clone()),
        );
        id
    }

    pub fn pin_task_if_room(&mut self, task_id: &str) {
        if self.pinned_task_ids.iter().any(|p| p == task_id) {
            return;
        }
        let max_pins = (self.split_columns.clamp(1, 3)) as usize;
        if self.pinned_task_ids.len() < max_pins {
            self.pinned_task_ids.push(task_id.to_string());
        }
    }

    /// Pins or unpins a task on the 1–3 column Stage. Always keeps at most 3 pinned cards.
    pub fn toggle_pin_task(&mut self, task_id: &str) -> bool {
        if let Some(pos) = self.pinned_task_ids.iter().position(|p| p == task_id) {
            self.pinned_task_ids.remove(pos);
            return false;
        }
        if !self.tasks.iter().any(|t| t.id == task_id) {
            return false;
        }
        while self.pinned_task_ids.len() >= 3 {
            self.pinned_task_ids.remove(0);
        }
        self.pinned_task_ids.push(task_id.to_string());
        if (self.split_columns as usize) < self.pinned_task_ids.len() {
            self.split_columns = (self.pinned_task_ids.len() as u8).clamp(1, 3);
        }
        true
    }

    pub fn is_pinned(&self, task_id: &str) -> bool {
        self.pinned_task_ids.iter().any(|p| p == task_id)
    }

    /// Ensures a task is visible on Stage and selected.
    pub fn focus_task(&mut self, task_id: &str) {
        if let Some(idx) = self.tasks.iter().position(|t| t.id == task_id) {
            self.selected_task_idx = idx;
            if let Some(t) = self.tasks.get_mut(idx) {
                t.unread_done = false;
            }
            if !self.is_pinned(task_id) {
                let max_cols = (self.split_columns.clamp(1, 3)) as usize;
                while self.pinned_task_ids.len() >= max_cols {
                    self.pinned_task_ids.remove(0);
                }
                self.pinned_task_ids.push(task_id.to_string());
            }
        }
    }

    pub fn set_task_phase(&mut self, task_id: &str, phase: TaskPhase) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            t.phase = phase;
            t.status = match phase {
                TaskPhase::Working | TaskPhase::Integrating => WorkerStatus::Working,
                TaskPhase::Blocked | TaskPhase::Failed | TaskPhase::ChangesRequested => {
                    WorkerStatus::Waiting
                }
                TaskPhase::ReviewReady | TaskPhase::MergeReady | TaskPhase::Integrated => {
                    WorkerStatus::Done
                }
                TaskPhase::Planned => WorkerStatus::Idle,
            };
            if matches!(phase, TaskPhase::ReviewReady | TaskPhase::MergeReady) {
                t.unread_done = true;
            }
            if phase == TaskPhase::Integrated {
                t.unread_done = false;
                self.integrated_today += 1;
            }
        }
    }

    pub fn append_task_output(&mut self, task_id: &str, line: &str) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            let trimmed = line.trim_end();
            if trimmed.is_empty() {
                return;
            }
            t.last_output_preview = trimmed.chars().take(120).collect();
            t.output_lines.push(trimmed.to_string());
            if t.output_lines.len() > 400 {
                let drain = t.output_lines.len() - 400;
                t.output_lines.drain(0..drain);
            }
        }
    }

    pub fn push_task_chat(&mut self, task_id: &str, role: &str, text: String) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            t.chat_log.push(TaskChatEntry {
                role: role.to_string(),
                timestamp: Utc::now().format("%H:%M:%S").to_string(),
                text,
            });
            if t.chat_log.len() > 120 {
                let drain = t.chat_log.len() - 120;
                t.chat_log.drain(0..drain);
            }
        }
    }

    /// Prioritized Attention Queue ("Perlu Tindakan"):
    /// 0: Blocked -> 1: Failed -> 2: ReviewReady / MergeReady -> 3: Unread Done
    pub fn attention_queue(&self) -> Vec<AttentionItem> {
        let mut items = Vec::new();
        for t in &self.tasks {
            let (priority, summary) = match t.phase {
                TaskPhase::Blocked => (
                    0u8,
                    t.error_message
                        .clone()
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Waiting for user decision / permission".to_string()),
                ),
                TaskPhase::Failed => (
                    1u8,
                    t.error_message
                        .clone()
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            if t.last_output_preview.is_empty() {
                                "Worker exited with error".to_string()
                            } else {
                                t.last_output_preview.clone()
                            }
                        }),
                ),
                TaskPhase::ReviewReady | TaskPhase::MergeReady => (
                    2u8,
                    match &t.radar {
                        RadarStatus::Clean => format!(
                            "Radar ✓ · +{} −{} ready to integrate",
                            t.lines_added, t.lines_removed
                        ),
                        RadarStatus::Conflicts(files) => {
                            format!("Radar ✗ · {} conflict(s): {}", files.len(), files.join(", "))
                        }
                        RadarStatus::Unchecked => {
                            format!("Finished (+{} −{}) — run Radar", t.lines_added, t.lines_removed)
                        }
                        RadarStatus::Error(e) => format!("Radar warning: {e}"),
                    },
                ),
                _ if t.unread_done => (
                    3u8,
                    format!("Completed on {}", t.branch_name),
                ),
                _ => continue,
            };
            items.push(AttentionItem {
                task_id: t.id.clone(),
                title: t.title.clone(),
                branch_name: t.branch_name.clone(),
                phase: t.phase,
                radar: t.radar.clone(),
                lines_added: t.lines_added,
                lines_removed: t.lines_removed,
                summary,
                priority,
            });
        }
        items.sort_by_key(|a| a.priority);
        items
    }

    pub fn pending_proposal_count(&self) -> usize {
        self.proposals
            .iter()
            .flat_map(|p| p.rows.iter())
            .filter(|r| r.status == ProposalRowStatus::Pending)
            .count()
    }

    pub fn remove_task(&mut self, idx: usize) -> Option<FleetTaskNode> {
        if idx >= self.tasks.len() {
            return None;
        }
        let removed = self.tasks.remove(idx);
        self.pinned_task_ids.retain(|id| id != &removed.id);
        if self.selected_task_idx >= self.tasks.len() && !self.tasks.is_empty() {
            self.selected_task_idx = self.tasks.len() - 1;
        }
        if self.expanded_task_idx == Some(idx) {
            self.expanded_task_idx = None;
        } else if let Some(exp) = self.expanded_task_idx {
            if exp > idx {
                self.expanded_task_idx = Some(exp - 1);
            }
        }
        self.record_activity(
            "Fleet",
            format!("Removed task `{}`", removed.title),
            removed.accent_index,
        );
        Some(removed)
    }

    pub fn update_task_diff(&mut self, task_id: &str, added: usize, removed: usize) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            t.lines_added = added;
            t.lines_removed = removed;
        }
    }

    pub fn attention_count(&self) -> usize {
        self.attention_queue().len() + self.pending_proposal_count()
    }

    pub fn total_diff_counts(&self) -> (usize, usize) {
        let added = self.tasks.iter().map(|t| t.lines_added).sum();
        let removed = self.tasks.iter().map(|t| t.lines_removed).sum();
        (added, removed)
    }

    pub fn record_activity(&mut self, actor: &str, summary: String, accent_index: usize) {
        self.activity_feed.push(FleetActivityEntry {
            timestamp: Utc::now().format("%H:%M:%S").to_string(),
            actor: actor.to_string(),
            summary,
            accent_index,
        });
        if self.activity_feed.len() > 120 {
            let drain = self.activity_feed.len() - 120;
            self.activity_feed.drain(0..drain);
        }
    }

    pub fn record_decision(
        &mut self,
        actor: &str,
        kind: &str,
        summary: String,
        task_id: Option<String>,
    ) {
        let id = self.decision_log.len() as u64 + 1;
        self.decision_log.push(CaptainDecisionEvent {
            id,
            timestamp: Utc::now().to_rfc3339(),
            actor: actor.to_string(),
            kind: kind.to_string(),
            summary,
            task_id,
        });
    }
}

/// Parses a structured Captain task proposal emitted inside `<fleet_proposal>...</fleet_proposal>`
/// or a fenced ```` ```fleet_proposal ... ``` ```` JSON block.
pub fn parse_captain_proposals_from_text(text: &str) -> Option<CaptainProposal> {
    let raw_json = if let (Some(s), Some(e)) = (
        text.find("<fleet_proposal>"),
        text.find("</fleet_proposal>"),
    ) {
        let start = s + "<fleet_proposal>".len();
        if start < e {
            Some(text[start..e].trim())
        } else {
            None
        }
    } else if let Some(s) = text.find("```fleet_proposal") {
        let after = &text[s + "```fleet_proposal".len()..];
        after.find("```").map(|end| after[..end].trim())
    } else {
        None
    }?;

    let val: serde_json::Value = serde_json::from_str(raw_json).ok()?;
    let goal = val
        .get("goal")
        .and_then(|v| v.as_str())
        .unwrap_or("Captain Fleet Mission")
        .trim()
        .to_string();
    let tasks_arr = val.get("tasks").and_then(|v| v.as_array())?;
    let mut rows = Vec::new();
    for (idx, item) in tasks_arr.iter().enumerate() {
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Subtask")
            .to_string();
        let prompt = item
            .get("prompt")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&title)
            .to_string();
        let raw_agent = item
            .get("agent")
            .and_then(|v| v.as_str())
            .unwrap_or("claude")
            .trim()
            .to_ascii_lowercase();
        let agent_key = match raw_agent.as_str() {
            "claude" | "agy" | "opencode" | "omp" | "codex" | "gemini" | "pi" | "gh" => raw_agent,
            _ => "claude".to_string(),
        };
        let branch_slug = git_ops::sanitize_branch_slug(
            item.get("branch_slug")
                .and_then(|v| v.as_str())
                .unwrap_or(&title),
        );
        rows.push(CaptainProposalRow {
            id: format!("row-{}", idx + 1),
            title,
            agent_key,
            branch_slug,
            prompt,
            status: ProposalRowStatus::Pending,
            task_id: None,
            error: None,
        });
    }
    if rows.is_empty() {
        return None;
    }
    let ts = Utc::now();
    Some(CaptainProposal {
        id: format!("prop-{}", ts.timestamp_millis()),
        goal,
        created_at: ts.format("%H:%M:%S").to_string(),
        rows,
    })
}

/// Maps a short CLI agent key (`claude`, `agy`, `opencode`, `omp`, `codex`, `gemini`, `pi`, `gh`)
/// back to its `AgentProviderKind`.
pub fn provider_from_agent_key(key: &str) -> AgentProviderKind {
    match key.trim().to_ascii_lowercase().as_str() {
        "agy" => AgentProviderKind::AntigravityCli,
        "opencode" => AgentProviderKind::OpenCodeCli,
        "omp" => AgentProviderKind::OmpCli,
        "codex" => AgentProviderKind::CodexCli,
        "gemini" => AgentProviderKind::GeminiCli,
        "pi" => AgentProviderKind::PiCli,
        "dsh-tui" | "dsh" | "dst" => AgentProviderKind::DshTuiCli,
        "gh" | "copilot" => AgentProviderKind::GitHubCopilotCli,
        _ => AgentProviderKind::ClaudeCodeCli,
    }
}

fn hidden_git_cmd(repo_root: &std::path::Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("git");
    cmd.current_dir(repo_root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Creates a real isolated Git worktree (`git worktree add -b <branch> <dir>`),
/// then applies `.worktreeinclude` ignored-file copying (e.g. `.env`, secrets) and
/// optional `.nakroth/worktree-setup.sh` / `.ps1` setup script.
pub fn create_git_worktree_with_includes(
    repo_root: &std::path::Path,
    branch_name: &str,
    worktree_dir: &std::path::Path,
    setup_script: Option<&str>,
) -> Result<Vec<String>, String> {
    if let Some(parent) = worktree_dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let out = hidden_git_cmd(repo_root)
        .args([
            "worktree",
            "add",
            "-b",
            branch_name,
            &worktree_dir.to_string_lossy(),
        ])
        .output()
        .map_err(|e| format!("git worktree failed: {e}"))?;
    if !out.status.success() {
        // Retry without -b if branch already exists
        let out2 = hidden_git_cmd(repo_root)
            .args([
                "worktree",
                "add",
                &worktree_dir.to_string_lossy(),
                branch_name,
            ])
            .output()
            .map_err(|e| format!("git worktree fallback failed: {e}"))?;
        if !out2.status.success() {
            let err = String::from_utf8_lossy(&out2.stderr);
            return Err(format!("git worktree add error: {}", err.trim()));
        }
    }

    let copied = apply_worktree_include(repo_root, worktree_dir);

    if let Some(script) = setup_script.map(str::trim).filter(|s| !s.is_empty()) {
        let mut sc = if cfg!(windows) {
            let mut c = std::process::Command::new("powershell.exe");
            c.args(["-NoLogo", "-NoProfile", "-Command", script]);
            c
        } else {
            let mut c = std::process::Command::new("sh");
            c.args(["-lc", script]);
            c
        };
        sc.current_dir(worktree_dir);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            sc.creation_flags(0x0800_0000);
        }
        let _ = sc.spawn();
    }

    Ok(copied)
}

/// Copies relative paths listed in `<repo_root>/.worktreeinclude` (e.g. `.env`, `.env.local`,
/// `config/secrets.json`) into a newly created worktree.
pub fn apply_worktree_include(
    repo_root: &std::path::Path,
    worktree_dir: &std::path::Path,
) -> Vec<String> {
    let mut copied = Vec::new();
    let inc_path = repo_root.join(".worktreeinclude");
    let Ok(raw) = std::fs::read_to_string(&inc_path) else {
        return copied;
    };
    for line in raw.lines() {
        let entry = line.trim();
        if entry.is_empty() || entry.starts_with('#') || entry.contains("..") {
            continue;
        }
        let src = repo_root.join(entry);
        let dst = worktree_dir.join(entry);
        if src.is_file() {
            if let Some(parent) = dst.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if std::fs::copy(&src, &dst).is_ok() {
                copied.push(entry.to_string());
            }
        } else if src.is_dir() && copy_dir_recursive(&src, &dst).is_ok() {
            copied.push(format!("{entry}/"));
        }
    }
    copied
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)?.flatten() {
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else {
            std::fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

/// Removes a Git worktree and optionally deletes its local branch (Task Cleanup / Batch Cleanup).
pub fn remove_git_worktree(
    repo_root: &std::path::Path,
    worktree_dir: &std::path::Path,
    branch_name: Option<&str>,
) -> Result<(), String> {
    if worktree_dir != repo_root && worktree_dir.exists() {
        let out = hidden_git_cmd(repo_root)
            .args([
                "worktree",
                "remove",
                "--force",
                &worktree_dir.to_string_lossy(),
            ])
            .output()
            .map_err(|e| format!("git worktree remove failed: {e}"))?;
        if !out.status.success() {
            let _ = std::fs::remove_dir_all(worktree_dir);
            let _ = hidden_git_cmd(repo_root)
                .args(["worktree", "prune"])
                .output();
        }
    }
    if let Some(br) = branch_name {
        if !matches!(br, "main" | "master" | "HEAD" | "") {
            let _ = hidden_git_cmd(repo_root)
                .args(["branch", "-D", br])
                .output();
        }
    }
    Ok(())
}

/// Lists top-level files and git-modified paths inside a Fleet worktree for the left sidebar.
pub fn list_worktree_files(worktree_dir: &std::path::Path, limit: usize) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Ok(status) = hidden_git_cmd(worktree_dir)
        .args(["status", "--porcelain"])
        .output()
    {
        if status.status.success() {
            for line in String::from_utf8_lossy(&status.stdout).lines() {
                if line.len() > 3 {
                    let rel = line[3..].trim().to_string();
                    if !rel.is_empty() && seen.insert(rel.clone()) {
                        out.push((rel, true));
                        if out.len() >= limit {
                            return out;
                        }
                    }
                }
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(worktree_dir) {
        let mut names: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != ".git" && n != "target" && n != "node_modules")
            .collect();
        names.sort();
        for name in names {
            if seen.insert(name.clone()) {
                out.push((name, false));
                if out.len() >= limit {
                    break;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captain_appoint_worktree_adopt_spawn_and_decision_log_work() {
        let mut fleet = FleetState::new("Nakroth", "master");
        fleet.appoint_captain("Claude Code Opus");
        let wt_id = fleet.adopt_worktree(PathBuf::from(r"D:\Nakroth\wt-auth"), "feat/auth");
        assert_eq!(fleet.tasks.len(), 1);
        assert!(fleet.tasks[0].is_adopted_worktree);

        let t_id = fleet.spawn_task(
            "Build LSP Hover",
            "task/lsp-hover",
            PathBuf::from(r"D:\Nakroth\wt-lsp"),
            AgentProviderKind::CodexCli,
            Some(wt_id),
        );
        fleet.update_task_diff(&t_id, 142, 18);
        assert_eq!(fleet.total_diff_counts(), (142, 18));
        assert_eq!(fleet.branched_today, 1);
        assert_eq!(fleet.decision_log.len(), 3);
    }

    #[test]
    fn formation_computes_hub_fan_tree_and_card_positions() {
        let mut fleet = FleetState::new("Nakroth", "master");
        for i in 0..3 {
            fleet.spawn_task(
                &format!("Worker {i}"),
                &format!("task/w{i}"),
                PathBuf::from(format!("wt-{i}")),
                AgentProviderKind::ClaudeCodeCli,
                None,
            );
        }
        for layout in [
            FleetFormationLayout::Hub,
            FleetFormationLayout::Fan,
            FleetFormationLayout::Tree,
            FleetFormationLayout::Card,
        ] {
            fleet.layout = layout;
            let snap = formation::compute_formation_layout(&fleet, 800.0, 600.0);
            assert_eq!(snap.nodes.len(), 4); // 1 hub + 3 workers
            assert_eq!(snap.edges.len(), 3);
        }
    }

    #[test]
    fn sdlc_mission_decomposes_dag_runs_gate_and_integrates_into_fleet() {
        let mut fleet = FleetState::new("Nakroth", "master");
        let mut mission = sdlc::SdlcMission::decompose(
            "m-1",
            "JWT Auth + Login UI",
            "Add JWT auth, DB migration, and GPUI login",
            "master",
            vec![
                ("Database Schema & Migration", vec![]),
                ("Backend JWT Auth Service", vec![0]),
                ("GPUI Login UI View", vec![0]),
            ],
            std::path::Path::new(r"D:\Nakroth\wt"),
        );
        assert_eq!(mission.lanes[0].branch_name, "sdlc/database-schema-migration");
        assert_eq!(mission.runnable_lane_ids(), vec!["lane-1"]);

        assert!(mission.pass_verification_gate("lane-1", vec!["migrations/01.sql".into()], "Schema ready"));
        assert!(mission.integrate_lane("lane-1", &mut fleet));
        assert_eq!(fleet.integrated_today, 1);

        // Now lane-2 and lane-3 are both runnable in parallel!
        let next = mission.runnable_lane_ids();
        assert_eq!(next, vec!["lane-2", "lane-3"]);
    }

    #[test]
    fn parses_captain_proposal_json_and_orders_attention_queue_and_pins_up_to_3_stage_cards() {
        let raw = r#"
Here is the parallel plan:
<fleet_proposal>
{
  "goal": "Implement Auth + UI",
  "tasks": [
    {"title": "Auth Backend", "agent": "claude", "prompt": "Implement JWT middleware"},
    {"title": "Login Screen", "agent": "agy", "prompt": "Build login view"},
    {"title": "CON", "agent": "codex", "prompt": "Write integration tests"}
  ]
}
</fleet_proposal>
"#;
        let prop = parse_captain_proposals_from_text(raw).expect("proposal should parse");
        assert_eq!(prop.goal, "Implement Auth + UI");
        assert_eq!(prop.rows.len(), 3);
        assert_eq!(prop.rows[0].agent_key, "claude");
        assert_eq!(prop.rows[1].agent_key, "agy");
        // Windows reserved device name guard
        assert_eq!(prop.rows[2].branch_slug, "con-task");

        // Attention Queue priority: Blocked (0) < Failed (1) < ReviewReady (2) < Unread (3)
        let mut fleet = FleetState::new("Nakroth", "main");
        let t1 = fleet.spawn_task("Review Item", "task/review", PathBuf::from("wt1"), AgentProviderKind::ClaudeCodeCli, None);
        let t2 = fleet.spawn_task("Failed Item", "task/failed", PathBuf::from("wt2"), AgentProviderKind::CodexCli, None);
        let t3 = fleet.spawn_task("Blocked Item", "task/blocked", PathBuf::from("wt3"), AgentProviderKind::AntigravityCli, None);
        let t4 = fleet.spawn_task("Fourth Card", "task/fourth", PathBuf::from("wt4"), AgentProviderKind::GeminiCli, None);

        fleet.set_task_phase(&t1, TaskPhase::ReviewReady);
        fleet.set_task_phase(&t2, TaskPhase::Failed);
        fleet.set_task_phase(&t3, TaskPhase::Blocked);

        let queue = fleet.attention_queue();
        assert_eq!(queue.len(), 3);
        assert_eq!(queue[0].task_id, t3); // Blocked first
        assert_eq!(queue[1].task_id, t2); // Failed second
        assert_eq!(queue[2].task_id, t1); // ReviewReady third

        // Stage pinning caps cleanly at 3 cards
        fleet.pinned_task_ids.clear();
        assert!(fleet.toggle_pin_task(&t1));
        assert!(fleet.toggle_pin_task(&t2));
        assert!(fleet.toggle_pin_task(&t3));
        assert!(fleet.toggle_pin_task(&t4));
        assert_eq!(fleet.pinned_task_ids.len(), 3);
        assert_eq!(fleet.pinned_task_ids, vec![t2, t3, t4]);
    }

    #[test]
    fn creates_isolated_git_worktree_checks_clean_and_conflicting_radar_and_safely_integrates() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let repo = std::env::temp_dir().join(format!("nakroth-fleet-git-{nanos}"));
        std::fs::create_dir_all(&repo).unwrap();

        let run_git = |dir: &std::path::Path, args: &[&str]| {
            let mut cmd = std::process::Command::new("git");
            cmd.current_dir(dir).args(args);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let out = cmd.output().expect("git must be installed");
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        };

        run_git(&repo, &["init", "-b", "main"]);
        run_git(&repo, &["config", "user.email", "fleet@nakroth.local"]);
        run_git(&repo, &["config", "user.name", "Nakroth Fleet Test"]);
        std::fs::write(repo.join("shared.txt"), "line1\nline2\n").unwrap();
        run_git(&repo, &["add", "."]);
        run_git(&repo, &["commit", "-m", "initial"]);

        // 1. Create 2 isolated worktrees
        let wt1 = git_ops::create_task_worktree(&repo, "main", "Feature Alpha", None)
            .expect("wt1 create should succeed");
        let wt2 = git_ops::create_task_worktree(&repo, "main", "Conflict Beta", None)
            .expect("wt2 create should succeed");
        assert_eq!(wt1.branch_name, "task/feature-alpha");
        assert!(wt1.worktree_path.is_dir());
        assert!(wt2.worktree_path.is_dir());

        // 2. Edit in wt1 (clean file) -> verify real diff stats & Clean Conflict Radar
        std::fs::write(wt1.worktree_path.join("feature_a.txt"), "hello\nworld\n").unwrap();
        let diff = git_ops::worktree_diff_summary(&wt1.worktree_path, "main");
        assert_eq!(diff.lines_added, 2);
        let dirty_integration = git_ops::safe_integrate_task(&repo, "main", &wt1.branch_name, "Feature Alpha", Some(&wt1.worktree_path));
        assert!(dirty_integration.unwrap_err().contains("uncommitted"));
        assert!(wt1.worktree_path.join("feature_a.txt").is_file());
        assert_eq!(git_ops::worktree_diff_summary(&wt1.worktree_path, "main").lines_added, 2);
        assert!(git_ops::commit_worktree_changes_if_dirty(&wt1.worktree_path, "add feature_a").unwrap());
        assert_eq!(
            git_ops::check_conflict_radar(&repo, "main", &wt1.branch_name),
            git_ops::RadarResult::Clean
        );

        // 3. Verify main protection gate blocks overlapping dirty file on main
        std::fs::write(repo.join("feature_a.txt"), "dirty local edit\n").unwrap();
        let blocked = git_ops::safe_integrate_task(&repo, "main", &wt1.branch_name, "Feature Alpha", Some(&wt1.worktree_path));
        assert!(blocked.is_err(), "overlapping dirty file on main must block integrate");
        std::fs::remove_file(repo.join("feature_a.txt")).unwrap();

        // 4. Clean Safe Integrate into main
        let ok = git_ops::safe_integrate_task(&repo, "main", &wt1.branch_name, "Feature Alpha", Some(&wt1.worktree_path))
            .expect("clean integrate should succeed");
        assert!(!ok.merged_commit.is_empty());
        assert!(repo.join("feature_a.txt").is_file());

        // 5. Real Conflict Radar detection on shared.txt modified on BOTH main and wt2
        std::fs::write(repo.join("shared.txt"), "main-change\nline2\n").unwrap();
        run_git(&repo, &["add", "shared.txt"]);
        run_git(&repo, &["commit", "-m", "main edits shared"]);

        std::fs::write(wt2.worktree_path.join("shared.txt"), "wt2-conflicting-change\nline2\n").unwrap();
        assert!(git_ops::commit_worktree_changes_if_dirty(&wt2.worktree_path, "wt2 edits shared").unwrap());

        match git_ops::check_conflict_radar(&repo, "main", &wt2.branch_name) {
            git_ops::RadarResult::Conflicts(files) => {
                assert!(
                    files.iter().any(|f| f.contains("shared.txt")),
                    "expected shared.txt conflict, got {files:?}"
                );
            }
            other => panic!("expected Conflict Radar Conflicts, got {other:?}"),
        }

        // Verify Safe Integrate refuses conflicting branch without dirtying main
        assert!(
            git_ops::safe_integrate_task(&repo, "main", &wt2.branch_name, "Conflict Beta", Some(&wt2.worktree_path))
                .is_err()
        );
        assert_eq!(std::fs::read_to_string(repo.join("shared.txt")).unwrap(), "main-change\nline2\n");

        // 6. Clean up worktrees & temp repo
        git_ops::remove_task_worktree(&repo, &wt1.worktree_path, Some(&wt1.branch_name)).unwrap();
        git_ops::remove_task_worktree(&repo, &wt2.worktree_path, Some(&wt2.branch_name)).unwrap();
        assert!(!wt1.worktree_path.exists());
        assert!(!wt2.worktree_path.exists());
        let _ = std::fs::remove_dir_all(&repo);
    }
}
