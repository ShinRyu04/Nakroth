pub mod formation;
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
}

impl FleetState {
    pub fn new(project_name: &str, integration_branch: &str) -> Self {
        Self {
            project_name: project_name.to_string(),
            integration_branch: integration_branch.to_string(),
            captain_appointed: None,
            active_tab: FleetTabKind::Formation,
            layout: FleetFormationLayout::Fan,
            split_columns: 3,
            tasks: Vec::new(),
            decision_log: Vec::new(),
            branched_today: 0,
            integrated_today: 0,
            lineage_collapsed: false,
            selected_task_idx: 0,
            expanded_task_idx: None,
            activity_feed: Vec::new(),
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
        });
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
            FleetPanelKind::AgentHere,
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
        let idx = self.tasks.len();
        let id = format!("task-{}", idx + 1);
        let accent = idx % 8;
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
        });
        self.selected_task_idx = idx;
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

    pub fn record_activity(&mut self, actor: &str, summary: String, accent_index: usize) {
        self.activity_feed.push(FleetActivityEntry {
            timestamp: Utc::now().format("%H:%M:%S").to_string(),
            actor: actor.to_string(),
            summary,
            accent_index,
        });
        if self.activity_feed.len() > 60 {
            let drain = self.activity_feed.len() - 60;
            self.activity_feed.drain(0..drain);
        }
    }

    pub fn remove_task(&mut self, idx: usize) -> Option<FleetTaskNode> {
        if idx >= self.tasks.len() {
            return None;
        }
        let removed = self.tasks.remove(idx);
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
            format!("Closed panel `{}`", removed.title),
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
        self.tasks
            .iter()
            .filter(|t| t.status == WorkerStatus::Waiting || t.activity == AgentActivityState::WaitingApproval)
            .count()
    }

    pub fn total_diff_counts(&self) -> (usize, usize) {
        let added = self.tasks.iter().map(|t| t.lines_added).sum();
        let removed = self.tasks.iter().map(|t| t.lines_removed).sum();
        (added, removed)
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
}
