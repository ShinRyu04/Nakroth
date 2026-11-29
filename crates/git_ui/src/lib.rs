pub mod conflicts;
pub mod graph;
pub mod rebase;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GitFileStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Conflicted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitStatusEntry {
    pub path: String,
    pub staged: Option<GitFileStatus>,
    pub working: Option<GitFileStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffHunk {
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffLine {
    Context(String),
    Removed(String),
    Added(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlameLineInfo {
    pub commit_short: String,
    pub author: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeEntry {
    pub path: PathBuf,
    pub head_sha: String,
    pub branch: String,
    pub is_main: bool,
}

/// Computes line-level diff hunks between `old_text` (HEAD) and `new_text` (working buffer).
pub fn compute_diff_hunks(old_text: &str, new_text: &str) -> Vec<DiffHunk> {
    let old_lines: Vec<&str> = old_text.lines().collect();
    let new_lines: Vec<&str> = new_text.lines().collect();
    let mut hunks = Vec::new();
    let mut oi = 0usize;
    let mut ni = 0usize;

    while oi < old_lines.len() || ni < new_lines.len() {
        if oi < old_lines.len() && ni < new_lines.len() && old_lines[oi] == new_lines[ni] {
            oi += 1;
            ni += 1;
            continue;
        }
        let old_start = oi + 1;
        let new_start = ni + 1;
        let mut lines = Vec::new();
        let mut old_count = 0;
        let mut new_count = 0;

        // Collect contiguous changed block until next sync point
        while oi < old_lines.len() || ni < new_lines.len() {
            if oi < old_lines.len() && ni < new_lines.len() && old_lines[oi] == new_lines[ni] {
                break;
            }
            if oi < old_lines.len()
                && (ni >= new_lines.len()
                    || !new_lines[ni..].iter().take(6).any(|&l| l == old_lines[oi]))
            {
                lines.push(DiffLine::Removed(old_lines[oi].to_string()));
                oi += 1;
                old_count += 1;
            } else if ni < new_lines.len() {
                lines.push(DiffLine::Added(new_lines[ni].to_string()));
                ni += 1;
                new_count += 1;
            }
        }
        hunks.push(DiffHunk {
            old_start,
            old_count,
            new_start,
            new_count,
            lines,
        });
    }
    hunks
}

/// Formats a single `DiffHunk` into a valid unified patch for `git apply --cached`.
pub fn format_hunk_patch(rel_path: &str, hunk: &DiffHunk) -> String {
    let mut patch = format!(
        "--- a/{rel_path}\n+++ b/{rel_path}\n@@ -{},{} +{},{} @@\n",
        hunk.old_start, hunk.old_count, hunk.new_start, hunk.new_count
    );
    for l in &hunk.lines {
        match l {
            DiffLine::Context(s) => {
                patch.push(' ');
                patch.push_str(s);
                patch.push('\n');
            }
            DiffLine::Removed(s) => {
                patch.push('-');
                patch.push_str(s);
                patch.push('\n');
            }
            DiffLine::Added(s) => {
                patch.push('+');
                patch.push_str(s);
                patch.push('\n');
            }
        }
    }
    patch
}

fn hidden_git() -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new("git");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn git_status_porcelain(repo_root: &Path) -> Result<Vec<GitStatusEntry>> {
    let out = hidden_git()
        .current_dir(repo_root)
        .args(["status", "--porcelain=v1"])
        .output()?;
    if !out.status.success() {
        bail!("git status failed");
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut entries = Vec::new();
    for line in text.lines() {
        if line.len() < 4 {
            continue;
        }
        let bytes = line.as_bytes();
        let x = bytes[0] as char;
        let y = bytes[1] as char;
        let path = line[3..].trim().to_string();
        let map_char = |c: char| match c {
            'M' => Some(GitFileStatus::Modified),
            'A' => Some(GitFileStatus::Added),
            'D' => Some(GitFileStatus::Deleted),
            'R' => Some(GitFileStatus::Renamed),
            '?' => Some(GitFileStatus::Untracked),
            'U' => Some(GitFileStatus::Conflicted),
            _ => None,
        };
        entries.push(GitStatusEntry {
            path,
            staged: if x == '?' { None } else { map_char(x) },
            working: map_char(y),
        });
    }
    Ok(entries)
}

pub fn stage_hunk_patch(repo_root: &Path, patch: &str) -> Result<()> {
    let mut child = hidden_git()
        .current_dir(repo_root)
        .args(["apply", "--cached", "--unidiff-zero", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(patch.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        bail!(
            "git apply --cached failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}

pub fn git_blame_line(repo_root: &Path, rel_path: &str, line_1based: usize) -> Result<Option<BlameLineInfo>> {
    let range = format!("{line_1based},{line_1based}");
    let out = hidden_git()
        .current_dir(repo_root)
        .args(["blame", "-L", &range, "--porcelain", rel_path])
        .output()?;
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    let sha = first.split_whitespace().next().unwrap_or("").chars().take(7).collect::<String>();
    let mut author = String::new();
    let mut summary = String::new();
    for l in lines {
        if let Some(a) = l.strip_prefix("author ") {
            author = a.to_string();
        } else if let Some(s) = l.strip_prefix("summary ") {
            summary = s.to_string();
        }
    }
    if sha.is_empty() {
        Ok(None)
    } else {
        Ok(Some(BlameLineInfo {
            commit_short: sha,
            author,
            summary,
        }))
    }
}

pub fn list_git_worktrees(repo_root: &Path) -> Result<Vec<WorktreeEntry>> {
    let out = hidden_git()
        .current_dir(repo_root)
        .args(["worktree", "list", "--porcelain"])
        .output()?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut result = Vec::new();
    let mut cur_path: Option<PathBuf> = None;
    let mut cur_head = String::new();
    let mut cur_branch = String::from("(detached)");

    for line in text.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            if let Some(prev) = cur_path.take() {
                result.push(WorktreeEntry {
                    is_main: result.is_empty(),
                    path: prev,
                    head_sha: std::mem::take(&mut cur_head),
                    branch: std::mem::replace(&mut cur_branch, "(detached)".to_string()),
                });
            }
            cur_path = Some(PathBuf::from(p.trim()));
        } else if let Some(h) = line.strip_prefix("HEAD ") {
            cur_head = h.trim().chars().take(7).collect();
        } else if let Some(b) = line.strip_prefix("branch ") {
            cur_branch = b
                .trim()
                .strip_prefix("refs/heads/")
                .unwrap_or(b.trim())
                .to_string();
        }
    }
    if let Some(prev) = cur_path {
        result.push(WorktreeEntry {
            is_main: result.is_empty(),
            path: prev,
            head_sha: cur_head,
            branch: cur_branch,
        });
    }
    Ok(result)
}

/// Generates a conventional commit message summary from diff hunks.
pub fn suggest_commit_message(changed_files: &[GitStatusEntry]) -> String {
    if changed_files.is_empty() {
        return "chore: update workspace".to_string();
    }
    if changed_files.len() == 1 {
        format!("feat: update {}", changed_files[0].path)
    } else {
        format!("feat: update {} files across workspace", changed_files.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_two_separate_hunks_and_formats_unified_patch() {
        let old = "line1\nline2\nline3\nline4\nline5\n";
        let new = "line1_mod\nline2\nline3\nline4\nline5_mod\n";
        let hunks = compute_diff_hunks(old, new);
        assert_eq!(hunks.len(), 2);
        let patch = format_hunk_patch("src/main.rs", &hunks[0]);
        assert!(patch.contains("@@ -1,1 +1,1 @@"));
        assert!(patch.contains("-line1\n+line1_mod\n"));
    }

    #[test]
    fn lists_worktrees_on_current_nakroth_repo() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
        let wts = list_git_worktrees(root).unwrap();
        assert!(!wts.is_empty());
        assert!(wts[0].is_main);
    }

    #[test]
    fn visual_git_graph_interactive_rebase_and_conflict_resolver_work() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
        let commits = graph::load_commit_graph(root, 10).unwrap();
        assert!(!commits.is_empty());
        assert_eq!(commits[0].color_hex, "#ff1f4b");

        let mut plan = rebase::InteractiveRebasePlan {
            base_sha: "abc0000".into(),
            steps: vec![
                rebase::RebaseStep { sha: "111".into(), subject: "first".into(), action: rebase::RebaseAction::Pick, new_message: None },
                rebase::RebaseStep { sha: "222".into(), subject: "second".into(), action: rebase::RebaseAction::Pick, new_message: None },
            ],
        };
        plan.set_action(1, rebase::RebaseAction::Squash, Some("combined".into()));
        let script = plan.render_todo_script();
        assert!(script.contains("squash 222 combined"));

        let conflicted = "fn main() {\n<<<<<<< HEAD\n    let x = 1;\n=======\n    let x = 2;\n>>>>>>> feat\n}\n";
        let blocks = conflicts::parse_conflict_blocks(conflicted);
        assert_eq!(blocks.len(), 1);
        let resolved = conflicts::resolve_conflict(conflicted, &blocks[0], conflicts::ConflictResolution::AcceptIncoming);
        assert!(resolved.contains("let x = 2;") && !resolved.contains("<<<<<<<"));
    }
}
