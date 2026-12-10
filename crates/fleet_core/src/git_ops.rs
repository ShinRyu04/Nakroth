use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeCreated {
    pub branch_name: String,
    pub worktree_path: PathBuf,
    pub copied_includes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RadarResult {
    Clean,
    Conflicts(Vec<String>),
    Unavailable(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorktreeDiffSummary {
    pub lines_added: usize,
    pub lines_removed: usize,
    pub files: Vec<(String, usize, usize)>,
    pub unified_diff: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrateOutcome {
    pub merged_commit: String,
    pub summary: String,
}

fn hidden_git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Converts an arbitrary task title into a safe, lowercase ASCII branch/directory slug.
/// Guards against empty results, leading/trailing dots/dashes, and Windows reserved device names.
pub fn sanitize_branch_slug(title: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 36 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    let slug = if trimmed.is_empty() {
        "task".to_string()
    } else {
        trimmed
    };
    const WIN_RESERVED: &[&str] = &[
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    if WIN_RESERVED.contains(&slug.as_str()) {
        format!("{slug}-task")
    } else {
        slug
    }
}

/// Detects the current checked-out Git branch in `repo_root`.
pub fn current_branch(repo_root: &Path) -> Option<String> {
    let out = hidden_git(repo_root)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if name.is_empty() || name == "HEAD" {
        None
    } else {
        Some(name)
    }
}

/// Ensures `.nakroth-worktrees/` is ignored locally via `.git/info/exclude` so the
/// integration branch stays clean without mutating the repository's tracked `.gitignore`.
fn ensure_local_worktree_exclude(repo_root: &Path) {
    let Ok(out) = hidden_git(repo_root)
        .args(["rev-parse", "--git-common-dir"])
        .output()
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if raw.is_empty() {
        return;
    }
    let git_dir = if Path::new(&raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        repo_root.join(raw)
    };
    let exclude_path = git_dir.join("info").join("exclude");
    if let Some(parent) = exclude_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let existing = std::fs::read_to_string(&exclude_path).unwrap_or_default();
    if !existing
        .lines()
        .any(|l| l.trim() == ".nakroth-worktrees/" || l.trim() == ".nakroth-worktrees")
    {
        let mut updated = existing;
        if !updated.is_empty() && !updated.ends_with('\n') {
            updated.push('\n');
        }
        updated.push_str(".nakroth-worktrees/\n");
        let _ = std::fs::write(&exclude_path, updated);
    }
}

fn branch_exists(repo_root: &Path, branch: &str) -> bool {
    hidden_git(repo_root)
        .args(["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Creates a real linked Git worktree (`1 Task = 1 Branch = 1 Worktree`) under
/// `<repo_root>/.nakroth-worktrees/<slug>` on branch `task/<slug>`.
pub fn create_task_worktree(
    repo_root: &Path,
    base_ref: &str,
    raw_slug: &str,
    setup_script: Option<&str>,
) -> Result<WorktreeCreated, String> {
    let check_git = hidden_git(repo_root)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .map_err(|e| format!("git unavailable: {e}"))?;
    if !check_git.status.success() {
        return Err("Active workspace is not a Git repository".to_string());
    }

    ensure_local_worktree_exclude(repo_root);

    let base_slug = sanitize_branch_slug(raw_slug);
    let wt_parent = repo_root.join(".nakroth-worktrees");
    std::fs::create_dir_all(&wt_parent)
        .map_err(|e| format!("failed to create .nakroth-worktrees directory: {e}"))?;

    let mut suffix = 1usize;
    let (branch_name, worktree_path) = loop {
        let candidate_slug = if suffix == 1 {
            base_slug.clone()
        } else {
            format!("{base_slug}-{suffix}")
        };
        let candidate_branch = format!("task/{candidate_slug}");
        let candidate_dir = wt_parent.join(&candidate_slug);
        if !candidate_dir.exists() && !branch_exists(repo_root, &candidate_branch) {
            break (candidate_branch, candidate_dir);
        }
        suffix += 1;
        if suffix > 999 {
            return Err("Could not allocate unique worktree slug".to_string());
        }
    };

    let start_point = base_ref.trim();
    let mut args: Vec<String> = vec![
        "worktree".into(),
        "add".into(),
        "-b".into(),
        branch_name.clone(),
        worktree_path.to_string_lossy().into_owned(),
    ];
    if !start_point.is_empty()
        && hidden_git(repo_root)
            .args(["rev-parse", "--verify", "--quiet", start_point])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    {
        args.push(start_point.to_string());
    }

    let out = hidden_git(repo_root)
        .args(&args)
        .output()
        .map_err(|e| format!("git worktree add failed: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("git worktree add failed: {stderr}"));
    }

    let copied_includes = crate::apply_worktree_include(repo_root, &worktree_path);

    // Run optional repo-level or explicit setup script inside the newly created worktree.
    let auto_script = if setup_script.map(|s| !s.trim().is_empty()).unwrap_or(false) {
        setup_script.map(|s| s.to_string())
    } else if cfg!(windows) && repo_root.join(".nakroth").join("worktree-setup.ps1").is_file() {
        Some(format!(
            "& '{}'",
            repo_root
                .join(".nakroth")
                .join("worktree-setup.ps1")
                .to_string_lossy()
        ))
    } else if !cfg!(windows) && repo_root.join(".nakroth").join("worktree-setup.sh").is_file() {
        Some(format!(
            "sh '{}'",
            repo_root
                .join(".nakroth")
                .join("worktree-setup.sh")
                .to_string_lossy()
        ))
    } else {
        None
    };

    if let Some(script) = auto_script {
        let mut sc = if cfg!(windows) {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoLogo", "-NoProfile", "-Command", &script]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-lc", &script]);
            c
        };
        sc.current_dir(&worktree_path);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            sc.creation_flags(0x0800_0000);
        }
        let _ = sc.spawn();
    }

    Ok(WorktreeCreated {
        branch_name,
        worktree_path,
        copied_includes,
    })
}

/// Removes a linked task worktree and optionally deletes its task branch.
pub fn remove_task_worktree(
    repo_root: &Path,
    worktree_path: &Path,
    branch_name: Option<&str>,
) -> Result<(), String> {
    crate::remove_git_worktree(repo_root, worktree_path, branch_name)
}

/// Commits any uncommitted edits inside an isolated task worktree so that
/// Conflict Radar and Safe Integrate operate on the worker's real changes.
pub fn commit_worktree_changes_if_dirty(
    worktree_path: &Path,
    commit_message: &str,
) -> Result<bool, String> {
    if !worktree_path.is_dir() {
        return Err(format!("Worktree path missing: {}", worktree_path.display()));
    }
    let st = hidden_git(worktree_path)
        .args(["status", "--porcelain"])
        .output()
        .map_err(|e| format!("git status failed: {e}"))?;
    if !st.status.success() {
        return Err(String::from_utf8_lossy(&st.stderr).trim().to_string());
    }
    if String::from_utf8_lossy(&st.stdout).trim().is_empty() {
        return Ok(false);
    }

    let add_out = hidden_git(worktree_path)
        .args(["add", "-A"])
        .output()
        .map_err(|e| format!("git add failed: {e}"))?;
    if !add_out.status.success() {
        return Err(String::from_utf8_lossy(&add_out.stderr).trim().to_string());
    }

    let commit_out = hidden_git(worktree_path)
        .args(["commit", "-m", commit_message])
        .output()
        .map_err(|e| format!("git commit failed: {e}"))?;
    if !commit_out.status.success() {
        let stderr = String::from_utf8_lossy(&commit_out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&commit_out.stdout).trim().to_string();
        let msg = if stderr.is_empty() { stdout } else { stderr };
        return Err(format!("worktree commit failed: {msg}"));
    }
    Ok(true)
}

/// Read-only Conflict Radar using `git merge-tree --write-tree <integration> <task_branch>`.
/// Never touches the working tree or index of the integration branch.
pub fn check_conflict_radar(
    repo_root: &Path,
    integration_branch: &str,
    task_branch: &str,
) -> RadarResult {
    if integration_branch.trim().is_empty() || task_branch.trim().is_empty() {
        return RadarResult::Unavailable("Missing branch reference".to_string());
    }
    if integration_branch == task_branch {
        return RadarResult::Clean;
    }

    // Verify both branches exist before invoking merge-tree.
    for br in [integration_branch, task_branch] {
        let ok = hidden_git(repo_root)
            .args(["rev-parse", "--verify", "--quiet", br])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !ok {
            return RadarResult::Unavailable(format!("Branch `{br}` not found in repository"));
        }
    }

    let out = match hidden_git(repo_root)
        .args(["merge-tree", "--write-tree", integration_branch, task_branch])
        .output()
    {
        Ok(o) => o,
        Err(e) => return RadarResult::Unavailable(format!("git merge-tree failed: {e}")),
    };

    if out.status.success() {
        return RadarResult::Clean;
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    // Fallback for older Git (< 2.38) that doesn't recognize --write-tree
    if stderr.contains("unknown option") || stderr.contains("usage: git merge-tree") {
        return check_conflict_radar_legacy(repo_root, integration_branch, task_branch);
    }

    let mut conflicts = Vec::new();
    let mut seen = HashSet::new();
    for line in stdout.lines().chain(stderr.lines()) {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("CONFLICT (") {
            if let Some((_, file_part)) = rest.split_once(" in ") {
                let path = file_part.trim().trim_matches('"').to_string();
                if !path.is_empty() && seen.insert(path.clone()) {
                    conflicts.push(path);
                }
            } else if let Some((_, file_part)) = rest.split_once("): ") {
                let path = file_part.trim().to_string();
                if !path.is_empty() && seen.insert(path.clone()) {
                    conflicts.push(path);
                }
            }
        }
    }

    if conflicts.is_empty() {
        // Parse stage-1/2/3 index entries printed by `git merge-tree --write-tree`
        for line in stdout.lines() {
            let trimmed = line.trim();
            if let Some((meta, path)) = trimmed.split_once('\t') {
                let parts: Vec<&str> = meta.split_whitespace().collect();
                if parts.len() == 3 && matches!(parts[2], "1" | "2" | "3") {
                    let p = path.trim().to_string();
                    if !p.is_empty() && seen.insert(p.clone()) {
                        conflicts.push(p);
                    }
                }
            }
        }
    }

    if conflicts.is_empty() {
        RadarResult::Conflicts(vec![format!("Merge conflict between {integration_branch} and {task_branch}")])
    } else {
        RadarResult::Conflicts(conflicts)
    }
}

fn check_conflict_radar_legacy(
    repo_root: &Path,
    integration_branch: &str,
    task_branch: &str,
) -> RadarResult {
    let mb = match hidden_git(repo_root)
        .args(["merge-base", integration_branch, task_branch])
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => return RadarResult::Unavailable("Could not compute merge-base".to_string()),
    };
    let out = match hidden_git(repo_root)
        .args(["merge-tree", &mb, integration_branch, task_branch])
        .output()
    {
        Ok(o) => o,
        Err(e) => return RadarResult::Unavailable(format!("git merge-tree failed: {e}")),
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut conflicts = Vec::new();
    let mut seen = HashSet::new();
    let mut in_conflict_block = false;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed == "changed in both" {
            in_conflict_block = true;
            continue;
        }
        if in_conflict_block && (trimmed.starts_with("base ") || trimmed.starts_with("our ") || trimmed.starts_with("their ")) {
            if let Some(file) = trimmed.split_whitespace().nth(3) {
                if seen.insert(file.to_string()) {
                    conflicts.push(file.to_string());
                }
            }
            in_conflict_block = false;
        }
    }
    if conflicts.is_empty() && !stdout.contains("<<<<<<<") {
        RadarResult::Clean
    } else if conflicts.is_empty() {
        RadarResult::Conflicts(vec![format!("Conflict detected with {integration_branch}")])
    } else {
        RadarResult::Conflicts(conflicts)
    }
}

/// Computes real line additions/removals, changed file list, and unified diff text
/// for a task worktree against `base_ref` (including both committed & uncommitted edits).
pub fn worktree_diff_summary(worktree_path: &Path, base_ref: &str) -> WorktreeDiffSummary {
    let mut summary = WorktreeDiffSummary::default();
    if !worktree_path.is_dir() {
        return summary;
    }

    let base_valid = !base_ref.trim().is_empty()
        && hidden_git(worktree_path)
            .args(["rev-parse", "--verify", "--quiet", base_ref])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

    let mut numstat_args = vec!["diff", "--numstat"];
    if base_valid {
        numstat_args.push(base_ref);
    }

    let mut file_map: std::collections::BTreeMap<String, (usize, usize)> =
        std::collections::BTreeMap::new();
    if let Ok(out) = hidden_git(worktree_path).args(&numstat_args).output() {
        if out.status.success() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() >= 3 {
                    let add = parts[0].trim().parse::<usize>().unwrap_or(0);
                    let del = parts[1].trim().parse::<usize>().unwrap_or(0);
                    let path = parts[2].trim().to_string();
                    let entry = file_map.entry(path).or_insert((0, 0));
                    entry.0 += add;
                    entry.1 += del;
                }
            }
        }
    }

    // Also include untracked files so newly created files appear in Changes +N!
    if let Ok(out) = hidden_git(worktree_path)
        .args(["ls-files", "--others", "--exclude-standard"])
        .output()
    {
        if out.status.success() {
            for rel in String::from_utf8_lossy(&out.stdout).lines() {
                let rel = rel.trim();
                if rel.is_empty() || file_map.contains_key(rel) {
                    continue;
                }
                let lines = std::fs::read_to_string(worktree_path.join(rel))
                    .map(|s| s.lines().count().max(1))
                    .unwrap_or(1);
                file_map.insert(rel.to_string(), (lines, 0));
            }
        }
    }

    for (path, (a, d)) in file_map {
        summary.lines_added += a;
        summary.lines_removed += d;
        summary.files.push((path, a, d));
    }

    let mut diff_args = vec!["diff", "--no-color"];
    if base_valid {
        diff_args.push(base_ref);
    }
    if let Ok(out) = hidden_git(worktree_path).args(&diff_args).output() {
        if out.status.success() {
            let raw = String::from_utf8_lossy(&out.stdout);
            const MAX_DIFF_CHARS: usize = 60_000;
            if raw.len() > MAX_DIFF_CHARS {
                let mut end = MAX_DIFF_CHARS;
                while end > 0 && !raw.is_char_boundary(end) {
                    end -= 1;
                }
                summary.unified_diff = format!(
                    "{}\n... [diff truncated at {} bytes] ...",
                    &raw[..end],
                    end
                );
            } else {
                summary.unified_diff = raw.into_owned();
            }
        }
    }

    summary
}

/// Lists tracked/untracked files in a task worktree with short git status badges (`M`, `A`, `?`, `""`).
pub fn list_worktree_files_detailed(worktree_path: &Path, limit: usize) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if !worktree_path.is_dir() {
        return out;
    }

    if let Ok(status) = hidden_git(worktree_path)
        .args(["status", "--porcelain"])
        .output()
    {
        if status.status.success() {
            for line in String::from_utf8_lossy(&status.stdout).lines() {
                if line.len() > 3 {
                    let badge = line[..2].trim().to_string();
                    let rel = line[3..].trim().to_string();
                    if !rel.is_empty() && seen.insert(rel.clone()) {
                        out.push((rel, if badge.is_empty() { "M".into() } else { badge }));
                        if out.len() >= limit {
                            return out;
                        }
                    }
                }
            }
        }
    }

    if let Ok(rd) = std::fs::read_dir(worktree_path) {
        let mut names: Vec<String> = rd
            .flatten()
            .map(|e| {
                let is_dir = e.path().is_dir();
                let name = e.file_name().to_string_lossy().into_owned();
                if is_dir {
                    format!("{name}/")
                } else {
                    name
                }
            })
            .filter(|n| {
                !matches!(
                    n.trim_end_matches('/'),
                    ".git" | ".nakroth-worktrees" | "target" | "node_modules"
                )
            })
            .collect();
        names.sort();
        for name in names {
            if seen.insert(name.clone()) {
                out.push((name, String::new()));
                if out.len() >= limit {
                    break;
                }
            }
        }
    }
    out
}

/// Human-only Safe Integrate into the protected integration branch (`git merge --no-ff`).
///
/// Guarantees:
/// 1. Refuses if `repo_root` is not currently on `integration_branch`.
/// 2. Refuses if `integration_branch` has staged changes in the index.
/// 3. Refuses if `integration_branch` has unstaged dirty files overlapping with `task_branch`.
/// 4. Rejects uncommitted task edits so the reviewed branch is exactly what gets merged.
/// 5. Auto-runs `git merge --abort` on any merge failure so `main` is never left half-merged.
pub fn task_worktree_has_uncommitted_changes(wt: &Path) -> Result<bool, String> {
    if !wt.is_dir() {
        return Err(format!("Task worktree is missing: {}", wt.display()));
    }
    let status = hidden_git(wt).args(["status", "--porcelain"]).output()
        .map_err(|e| format!("Could not inspect task worktree: {e}"))?;
    if !status.status.success() {
        return Err("Could not inspect task worktree status".to_string());
    }
    Ok(!status.stdout.is_empty())
}

pub fn safe_integrate_task(
    repo_root: &Path,
    integration_branch: &str,
    task_branch: &str,
    task_title: &str,
    task_worktree: Option<&Path>,
) -> Result<IntegrateOutcome, String> {
    if task_branch.trim().is_empty() || task_branch == integration_branch {
        return Err("Cannot integrate integration branch into itself".to_string());
    }

    // 1. Verify integration repo is checked out on integration_branch
    let active_branch = current_branch(repo_root)
        .ok_or_else(|| "Integration repository is in detached HEAD state".to_string())?;
    if active_branch != integration_branch {
        return Err(format!(
            "Integration repository is on `{active_branch}`, expected `{integration_branch}`"
        ));
    }

    // Review and merge the same committed branch; leave worktree edits untouched.
    if let Some(wt) = task_worktree {
        if task_worktree_has_uncommitted_changes(wt)? {
            return Err("Task worktree has uncommitted changes. Commit and review them before integrating.".to_string());
        }
    }

    // 3. Collect files touched by task_branch relative to integration_branch
    let touched_out = hidden_git(repo_root)
        .args([
            "diff",
            "--name-only",
            &format!("{integration_branch}...{task_branch}"),
        ])
        .output()
        .map_err(|e| format!("git diff --name-only failed: {e}"))?;
    let touched_files: HashSet<String> = if touched_out.status.success() {
        String::from_utf8_lossy(&touched_out.stdout)
            .lines()
            .map(|l| l.trim().replace('\\', "/"))
            .filter(|l| !l.is_empty())
            .collect()
    } else {
        HashSet::new()
    };

    // 4. Inspect main working tree & index safety gate
    let status_out = hidden_git(repo_root)
        .args(["status", "--porcelain"])
        .output()
        .map_err(|e| format!("git status on integration branch failed: {e}"))?;
    if !status_out.status.success() {
        return Err("Failed to inspect integration branch status".to_string());
    }

    let mut staged_files = Vec::new();
    let mut overlapping_dirty = Vec::new();
    for line in String::from_utf8_lossy(&status_out.stdout).lines() {
        if line.len() < 4 {
            continue;
        }
        let x = line.as_bytes()[0] as char;
        let y = line.as_bytes()[1] as char;
        let path = line[3..].trim().replace('\\', "/");
        if matches!(x, 'A' | 'M' | 'D' | 'R' | 'C') {
            staged_files.push(path.clone());
        }
        if (y != ' ' || x == '?') && touched_files.contains(&path) {
            overlapping_dirty.push(path);
        }
    }

    if !staged_files.is_empty() {
        return Err(format!(
            "Blocked: `{integration_branch}` has staged changes ({}). Commit or unstage before integrating.",
            staged_files.join(", ")
        ));
    }
    if !overlapping_dirty.is_empty() {
        return Err(format!(
            "Blocked: `{integration_branch}` has dirty files overlapping this task ({}).",
            overlapping_dirty.join(", ")
        ));
    }

    // 5. Run read-only Conflict Radar before touching integration branch
    match check_conflict_radar(repo_root, integration_branch, task_branch) {
        RadarResult::Clean => {}
        RadarResult::Conflicts(files) => return Err(format!(
            "Conflict Radar detected conflicts in: {}. Ask the task agent to rebase/resolve first.",
            files.join(", ")
        )),
        RadarResult::Unavailable(reason) => return Err(format!("Conflict Radar unavailable: {reason}")),
    }

    // 6. Execute `git merge --no-ff` with guaranteed `git merge --abort` on failure
    let merge_msg = format!("Integrate Fleet task: {task_title} ({task_branch})");
    let merge_out = hidden_git(repo_root)
        .args(["merge", "--no-ff", "--no-edit", "-m", &merge_msg, task_branch])
        .output()
        .map_err(|e| format!("git merge failed: {e}"))?;

    if !merge_out.status.success() {
        let _ = hidden_git(repo_root).args(["merge", "--abort"]).output();
        let stderr = String::from_utf8_lossy(&merge_out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&merge_out.stdout).trim().to_string();
        let detail = if stderr.is_empty() { stdout } else { stderr };
        return Err(format!(
            "Merge aborted safely (integration branch untouched): {detail}"
        ));
    }

    let head_sha = hidden_git(repo_root)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "HEAD".to_string());

    Ok(IntegrateOutcome {
        merged_commit: head_sha.clone(),
        summary: format!(
            "Integrated `{task_branch}` into `{integration_branch}` at {head_sha}"
        ),
    })
}
