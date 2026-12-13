use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

/// Commit rail colors for the native graph and Source Control history.
pub const GRAPH_LANE_HEX: [&str; 6] = [
    "#ff1f4b", "#f59e0b", "#10b981", "#f97316", "#c084fc", "#84cc16",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitGraphNode {
    pub sha: String,
    pub short_sha: String,
    pub parents: Vec<String>,
    pub refs: Vec<String>,
    pub author: String,
    pub relative_time: String,
    pub date: String,
    pub unix_time: i64,
    pub subject: String,
    pub lane: usize,
    pub color_hex: String,
    pub is_merge: bool,
}

/// Computes deterministic swimlane indices and colors for a commit DAG.
pub fn assign_swimlanes(raw_commits: Vec<CommitGraphNode>) -> Vec<CommitGraphNode> {
    let mut active_lanes: Vec<Option<String>> = Vec::new();
    let mut out = Vec::with_capacity(raw_commits.len());

    for mut node in raw_commits {
        let lane = if let Some(idx) = active_lanes
            .iter()
            .position(|slot| slot.as_deref() == Some(node.sha.as_str()))
        {
            idx
        } else if let Some(empty) = active_lanes.iter().position(Option::is_none) {
            empty
        } else {
            active_lanes.push(None);
            active_lanes.len() - 1
        };

        node.lane = lane;
        node.color_hex = GRAPH_LANE_HEX[lane % GRAPH_LANE_HEX.len()].to_string();
        node.is_merge = node.parents.len() > 1;

        // First parent continues this lane; extra parents fork to free lanes
        active_lanes[lane] = node.parents.first().cloned();
        for extra_parent in node.parents.iter().skip(1) {
            if !active_lanes
                .iter()
                .any(|s| s.as_deref() == Some(extra_parent.as_str()))
            {
                if let Some(empty) = active_lanes.iter().position(Option::is_none) {
                    active_lanes[empty] = Some(extra_parent.clone());
                } else {
                    active_lanes.push(Some(extra_parent.clone()));
                }
            }
        }
        out.push(node);
    }
    out
}

pub fn load_commit_graph(repo_root: &Path, limit: usize) -> Result<Vec<CommitGraphNode>> {
    let mut cmd = Command::new("git");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .current_dir(repo_root)
        .args([
            "log",
            &format!("-n{limit}"),
            "--all",
            "--topo-order",
            "--date=format:%d %b %Y %H:%M",
            "--format=%H%x1f%h%x1f%P%x1f%D%x1f%an%x1f%ar%x1f%ad%x1f%at%x1f%s",
        ])
        .output()?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut nodes = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\x1f').collect();
        if parts.len() < 9 {
            continue;
        }
        let parents: Vec<String> = parts[2]
            .split_whitespace()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let refs: Vec<String> = parts[3]
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        nodes.push(CommitGraphNode {
            sha: parts[0].to_string(),
            short_sha: parts[1].to_string(),
            parents,
            refs,
            author: parts[4].to_string(),
            relative_time: parts[5].to_string(),
            date: parts[6].to_string(),
            unix_time: parts[7].parse().unwrap_or_default(),
            subject: parts[8].to_string(),
            lane: 0,
            color_hex: GRAPH_LANE_HEX[0].to_string(),
            is_merge: false,
        });
    }
    Ok(assign_swimlanes(nodes))
}

/// Rails occupy each row from a child to its parent; bridges join different lanes
/// on the parent's row. The same geometry serves the sidebar and full graph.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphRowConnections {
    pub rails: Vec<usize>,
    pub bridges: Vec<(usize, usize)>,
}

pub fn graph_row_connections(commits: &[CommitGraphNode]) -> Vec<GraphRowConnections> {
    let positions: std::collections::HashMap<&str, usize> = commits.iter().enumerate()
        .map(|(index, commit)| (commit.sha.as_str(), index)).collect();
    let mut rows = vec![GraphRowConnections::default(); commits.len()];
    for (index, commit) in commits.iter().enumerate() {
        for parent in &commit.parents {
            if let Some(&parent_index) = positions.get(parent.as_str()) {
                if parent_index <= index { continue; }
                for row in &mut rows[index..=parent_index] {
                    row.rails.push(commit.lane);
                }
                let parent_lane = commits[parent_index].lane;
                if commit.lane != parent_lane {
                    rows[parent_index].rails.push(parent_lane);
                    rows[parent_index].bridges.push((commit.lane, parent_lane));
                }
            }
        }
    }
    for row in &mut rows {
        row.rails.sort_unstable();
        row.rails.dedup();
        row.bridges.sort_unstable();
        row.bridges.dedup();
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(sha: &str, parents: &[&str], lane: usize) -> CommitGraphNode {
        CommitGraphNode {
            sha: sha.into(), short_sha: sha.into(),
            parents: parents.iter().map(|parent| (*parent).into()).collect(),
            refs: Vec::new(), author: String::new(), relative_time: String::new(),
            date: String::new(), unix_time: 0,
            subject: String::new(), lane, color_hex: String::new(), is_merge: parents.len() > 1,
        }
    }

    #[test]
    fn graph_tracks_parent_rails_and_merge_bridges() {
        let commits = [node("merge", &["main", "side"], 0), node("main", &["base"], 0),
            node("side", &["base"], 1), node("base", &[], 0)];
        let rows = graph_row_connections(&commits);
        assert_eq!(rows[0].rails, vec![0]);
        assert_eq!(rows[1].rails, vec![0]);
        assert_eq!(rows[2].rails, vec![0, 1]);
        assert_eq!(rows[2].bridges, vec![(0, 1)]);
        assert_eq!(rows[3].rails, vec![0, 1]);
        assert_eq!(rows[3].bridges, vec![(1, 0)]);
    }
}
