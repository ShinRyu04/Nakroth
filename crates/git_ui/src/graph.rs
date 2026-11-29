use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

/// 6 Non-Blue Swimlane colors for the Visual Git Graph (Zero-Blue Nakroth palette).
pub const GRAPH_LANE_HEX: [&str; 6] = [
    "#ff1f4b", // Lane 0: Abyssal Crimson
    "#f59e0b", // Lane 1: Hellfire Amber
    "#10b981", // Lane 2: Emerald Jade
    "#f97316", // Lane 3: Molten Copper
    "#c084fc", // Lane 4: Royal Amethyst
    "#84cc16", // Lane 5: Venom Lime
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitGraphNode {
    pub sha: String,
    pub short_sha: String,
    pub parents: Vec<String>,
    pub refs: Vec<String>,
    pub author: String,
    pub relative_time: String,
    pub subject: String,
    pub lane: usize,
    pub color_hex: String,
    pub is_merge: bool,
}

/// Computes deterministic swimlane column indices and Non-Blue colors for a commit DAG.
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
            "--format=%H%x1f%h%x1f%P%x1f%D%x1f%an%x1f%ar%x1f%s",
        ])
        .output()?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut nodes = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\x1f').collect();
        if parts.len() < 7 {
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
            subject: parts[6].to_string(),
            lane: 0,
            color_hex: GRAPH_LANE_HEX[0].to_string(),
            is_merge: false,
        });
    }
    Ok(assign_swimlanes(nodes))
}
