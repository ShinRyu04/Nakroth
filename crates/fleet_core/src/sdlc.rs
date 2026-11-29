use crate::FleetState;
use acp_client::AgentProviderKind;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaneState {
    Queued,
    Provisioning,
    Running,
    GateCheck,
    ReadyToIntegrate,
    Integrated,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissionStatus {
    Draft,
    Active,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrajectoryStep {
    pub step_index: usize,
    pub phase: String, // Prompt | Read | Edit | CargoCheck | Test | GatePassed
    pub detail: String,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaneHandoffSummary {
    pub lane_id: String,
    pub modified_files: Vec<String>,
    pub architecture_notes: String,
    pub gate_passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SdlcLane {
    pub id: String,
    pub title: String,
    pub branch_name: String,
    pub worktree_path: PathBuf,
    pub assigned_provider: AgentProviderKind,
    pub state: LaneState,
    pub trajectory: Vec<TrajectoryStep>,
    pub handoff: Option<LaneHandoffSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SdlcMission {
    pub id: String,
    pub title: String,
    pub goal_prompt: String,
    pub integration_branch: String,
    pub lanes: Vec<SdlcLane>,
    pub dependency_edges: Vec<(String, String)>, // (upstream_lane_id, downstream_lane_id)
    pub status: MissionStatus,
}

/// Sanitizes an arbitrary lane title into a valid Git branch name (`sdlc/<slug>`).
pub fn sanitize_branch_name(prefix: &str, title: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in title.to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    let final_slug = if trimmed.is_empty() { "task" } else { trimmed };
    format!("{prefix}/{}", &final_slug[..final_slug.len().min(48)])
}

impl SdlcMission {
    /// Decomposes a mission into parallel & dependent SDLC lanes with valid git branch names.
    pub fn decompose(
        id: &str,
        title: &str,
        goal_prompt: &str,
        integration_branch: &str,
        lane_specs: Vec<(&str, Vec<usize>)>,
        worktree_base: &std::path::Path,
    ) -> Self {
        let mut lanes = Vec::new();
        let mut edges = Vec::new();
        for (idx, (lane_title, deps)) in lane_specs.into_iter().enumerate() {
            let lane_id = format!("lane-{}", idx + 1);
            let branch_name = sanitize_branch_name("sdlc", lane_title);
            let wt = worktree_base.join(&lane_id);
            for dep_idx in deps {
                edges.push((format!("lane-{}", dep_idx + 1), lane_id.clone()));
            }
            lanes.push(SdlcLane {
                id: lane_id,
                title: lane_title.to_string(),
                branch_name,
                worktree_path: wt,
                assigned_provider: AgentProviderKind::ClaudeCodeCli,
                state: LaneState::Queued,
                trajectory: Vec::new(),
                handoff: None,
            });
        }
        Self {
            id: id.to_string(),
            title: title.to_string(),
            goal_prompt: goal_prompt.to_string(),
            integration_branch: integration_branch.to_string(),
            lanes,
            dependency_edges: edges,
            status: MissionStatus::Active,
        }
    }

    /// Returns lane IDs whose upstream dependencies are 100% `Integrated` and can run in parallel.
    pub fn runnable_lane_ids(&self) -> Vec<String> {
        let integrated: HashSet<&str> = self
            .lanes
            .iter()
            .filter(|l| l.state == LaneState::Integrated)
            .map(|l| l.id.as_str())
            .collect();
        self.lanes
            .iter()
            .filter(|l| l.state == LaneState::Queued)
            .filter(|l| {
                self.dependency_edges
                    .iter()
                    .filter(|(_, down)| down == &l.id)
                    .all(|(up, _)| integrated.contains(up.as_str()))
            })
            .map(|l| l.id.clone())
            .collect()
    }

    pub fn pass_verification_gate(
        &mut self,
        lane_id: &str,
        modified_files: Vec<String>,
        notes: &str,
    ) -> bool {
        if let Some(lane) = self.lanes.iter_mut().find(|l| l.id == lane_id) {
            lane.trajectory.push(TrajectoryStep {
                step_index: lane.trajectory.len() + 1,
                phase: "GatePassed".into(),
                detail: "cargo check & tests passed".into(),
                passed: true,
            });
            lane.handoff = Some(LaneHandoffSummary {
                lane_id: lane_id.to_string(),
                modified_files,
                architecture_notes: notes.to_string(),
                gate_passed: true,
            });
            lane.state = LaneState::ReadyToIntegrate;
            true
        } else {
            false
        }
    }

    pub fn integrate_lane(&mut self, lane_id: &str, fleet: &mut FleetState) -> bool {
        let Some(lane) = self.lanes.iter_mut().find(|l| l.id == lane_id) else {
            return false;
        };
        if lane.state != LaneState::ReadyToIntegrate {
            return false;
        }
        lane.state = LaneState::Integrated;
        fleet.integrated_today += 1;
        fleet.record_decision(
            "Captain",
            "lane_integrated",
            format!(
                "Integrated SDLC lane `{}` ({}) into `{}`",
                lane.title, lane.branch_name, self.integration_branch
            ),
            Some(lane.id.clone()),
        );
        if self.lanes.iter().all(|l| l.state == LaneState::Integrated) {
            self.status = MissionStatus::Completed;
        }
        true
    }
}
