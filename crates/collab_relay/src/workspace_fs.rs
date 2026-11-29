use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub git_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileContentResponse {
    pub path: String,
    pub name: String,
    pub lang: String,
    pub lines: Vec<String>,
    pub total_lines: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLine {
    pub old_ln: Option<u32>,
    pub new_ln: Option<u32>,
    pub kind: String, // "ctx" | "add" | "del" | "hunk"
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffFileItem {
    pub id: String,
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
    pub summary: String,
    pub staged: bool,
    pub lines: Vec<DiffLine>,
}

/// Resolves a workspace-relative path safely (blocks `..` escape and absolute paths).
pub fn resolve_safe_path(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let trimmed = rel.trim().trim_start_matches(['/', '\\']);
    if trimmed.is_empty() {
        return Ok(root.to_path_buf());
    }
    let rel_path = Path::new(trimmed);
    for comp in rel_path.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("Path traversal blocked".into());
            }
            _ => {}
        }
    }
    let full = root.join(rel_path);
    let canon_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if full.exists() {
        let canon = fs::canonicalize(&full).map_err(|e| e.to_string())?;
        if !canon.starts_with(&canon_root) {
            return Err("Path outside workspace".into());
        }
        Ok(canon)
    } else {
        Ok(full)
    }
}

pub fn git_branch(root: &Path) -> String {
    run_git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "main".to_string())
}

pub fn git_status_map(root: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(out) = run_git(root, &["status", "--porcelain"]) {
        for line in out.lines() {
            if line.len() < 4 {
                continue;
            }
            let code = line[..2].trim().to_string();
            let raw_path = line[3..].trim().trim_matches('"').replace('\\', "/");
            let path = raw_path
                .split(" -> ")
                .last()
                .unwrap_or(&raw_path)
                .to_string();
            map.insert(path, if code.is_empty() { "M".into() } else { code });
        }
    }
    map
}

/// Lists directory contents inside the workspace (ignoring noisy build/git dirs).
pub fn list_files(root: &Path, sub: &str, filter: &str) -> Result<Vec<FileEntry>, String> {
    let status = git_status_map(root);
    let target = resolve_safe_path(root, sub)?;
    let filter_lc = filter.trim().to_lowercase();

    // If user typed a search filter, perform a quick bounded recursive search (max 60 hits)
    if !filter_lc.is_empty() {
        let mut results = Vec::new();
        walk_search(root, &target, &filter_lc, &status, &mut results, 0);
        results.sort_by(|a, b| a.path.cmp(&b.path));
        return Ok(results);
    }

    let entries = fs::read_dir(&target).map_err(|e| format!("Cannot read dir: {e}"))?;
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if should_ignore(&name) {
            continue;
        }
        let path = entry.path();
        let meta = entry.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let git_status = status.get(&rel).cloned();
        items.push(FileEntry {
            path: rel,
            name,
            is_dir,
            size,
            git_status,
        });
    }
    items.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(items)
}

fn walk_search(
    root: &Path,
    dir: &Path,
    needle: &str,
    status: &HashMap<String, String>,
    out: &mut Vec<FileEntry>,
    depth: usize,
) {
    if depth > 5 || out.len() >= 60 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if out.len() >= 60 {
            break;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if should_ignore(&name) {
            continue;
        }
        let path = entry.path();
        let is_dir = path.is_dir();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if !is_dir && rel.to_lowercase().contains(needle) {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(FileEntry {
                git_status: status.get(&rel).cloned(),
                path: rel,
                name,
                is_dir: false,
                size,
            });
        } else if is_dir {
            walk_search(root, &path, needle, status, out, depth + 1);
        }
    }
}

fn should_ignore(name: &str) -> bool {
    matches!(
        name,
        ".git" | "target" | "node_modules" | "dist" | ".next" | ".turbo" | "__pycache__" | ".venv"
    )
}

pub fn read_file_preview(root: &Path, rel: &str) -> Result<FileContentResponse, String> {
    let full = resolve_safe_path(root, rel)?;
    if !full.is_file() {
        return Err("Not a readable file".into());
    }
    let raw = fs::read(&full).map_err(|e| format!("Read error: {e}"))?;
    // Guard against binary files
    if raw.iter().take(512).any(|&b| b == 0) {
        return Err("Binary file preview is not supported".into());
    }
    let text = String::from_utf8_lossy(&raw);
    let all_lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let total_lines = all_lines.len();
    let max_lines = 260;
    let truncated = total_lines > max_lines;
    let lines = all_lines.into_iter().take(max_lines).collect();
    let name = full
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| rel.to_string());
    let lang = detect_lang(&name);
    Ok(FileContentResponse {
        path: rel.replace('\\', "/"),
        name,
        lang,
        lines,
        total_lines,
        truncated,
    })
}

fn detect_lang(name: &str) -> String {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "rs" => "Rust",
        "ts" | "tsx" => "TypeScript",
        "js" | "mjs" | "jsx" => "JavaScript",
        "toml" => "TOML",
        "json" => "JSON",
        "md" => "Markdown",
        "css" => "CSS",
        "html" => "HTML",
        "py" => "Python",
        "ps1" => "PowerShell",
        "sh" => "Shell",
        _ => "Text",
    }
    .to_string()
}

/// Parses real `git diff` hunks from the workspace into structured line-numbered diff items.
pub fn collect_git_diffs(root: &Path) -> Vec<DiffFileItem> {
    let raw = run_git(root, &["diff", "--no-color", "-U3"]).unwrap_or_default();
    let mut items = parse_unified_diff(&raw, false);
    if items.is_empty() {
        let staged = run_git(root, &["diff", "--cached", "--no-color", "-U3"]).unwrap_or_default();
        items = parse_unified_diff(&staged, true);
    }
    items
}

pub fn stage_file(root: &Path, rel: &str) -> Result<String, String> {
    let _ = resolve_safe_path(root, rel)?;
    run_git(root, &["add", "--", rel])
        .map(|_| format!("Staged {rel}"))
        .ok_or_else(|| format!("Failed to stage {rel}"))
}

pub fn discard_file(root: &Path, rel: &str) -> Result<String, String> {
    let _ = resolve_safe_path(root, rel)?;
    run_git(root, &["checkout", "--", rel])
        .map(|_| format!("Discarded working changes in {rel}"))
        .ok_or_else(|| format!("Failed to discard {rel}"))
}

fn parse_unified_diff(raw: &str, staged: bool) -> Vec<DiffFileItem> {
    let mut files = Vec::new();
    let mut current: Option<DiffFileItem> = None;
    let mut old_ln: u32 = 1;
    let mut new_ln: u32 = 1;

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(item) = current.take() {
                files.push(item);
            }
            let path = rest
                .split(" b/")
                .nth(1)
                .unwrap_or(rest)
                .trim()
                .to_string();
            current = Some(DiffFileItem {
                id: format!("git:{}", path),
                path: path.clone(),
                additions: 0,
                deletions: 0,
                summary: if staged {
                    "Staged git diff".into()
                } else {
                    "Working tree diff".into()
                },
                staged,
                lines: Vec::new(),
            });
            continue;
        }
        let Some(item) = current.as_mut() else { continue };
        if line.starts_with("--- ") || line.starts_with("+++ ") || line.starts_with("index ") {
            continue;
        }
        if line.starts_with("@@ ") {
            // Parse @@ -a,b +c,d @@
            if let Some((o, n)) = parse_hunk_header(line) {
                old_ln = o;
                new_ln = n;
            }
            item.lines.push(DiffLine {
                old_ln: None,
                new_ln: None,
                kind: "hunk".into(),
                text: line.to_string(),
            });
            continue;
        }
        if item.lines.len() >= 180 {
            continue;
        }
        if let Some(body) = line.strip_prefix('+') {
            item.additions += 1;
            item.lines.push(DiffLine {
                old_ln: None,
                new_ln: Some(new_ln),
                kind: "add".into(),
                text: body.to_string(),
            });
            new_ln += 1;
        } else if let Some(body) = line.strip_prefix('-') {
            item.deletions += 1;
            item.lines.push(DiffLine {
                old_ln: Some(old_ln),
                new_ln: None,
                kind: "del".into(),
                text: body.to_string(),
            });
            old_ln += 1;
        } else {
            let body = line.strip_prefix(' ').unwrap_or(line);
            item.lines.push(DiffLine {
                old_ln: Some(old_ln),
                new_ln: Some(new_ln),
                kind: "ctx".into(),
                text: body.to_string(),
            });
            old_ln += 1;
            new_ln += 1;
        }
    }
    if let Some(item) = current {
        files.push(item);
    }
    files
}

fn parse_hunk_header(line: &str) -> Option<(u32, u32)> {
    let mut old_start = 1u32;
    let mut new_start = 1u32;
    for tok in line.split_whitespace() {
        if let Some(rest) = tok.strip_prefix('-') {
            old_start = rest.split(',').next()?.parse().ok()?;
        } else if let Some(rest) = tok.strip_prefix('+') {
            new_start = rest.split(',').next()?.parse().ok()?;
        }
    }
    Some((old_start, new_start))
}

fn run_git(root: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        None
    }
}
