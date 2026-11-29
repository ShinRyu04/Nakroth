use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceTask {
    pub label: String,
    pub command: String,
    pub args: Vec<String>,
    pub source: String, // cargo | npm | tasks.json
    pub problem_matcher: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchedProblem {
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
    pub severity: String,
    pub message: String,
}

pub fn auto_detect_workspace_tasks(workspace_root: &Path) -> Vec<WorkspaceTask> {
    let mut tasks = Vec::new();
    if workspace_root.join("Cargo.toml").is_file() {
        for (lbl, args) in [
            ("cargo check", vec!["check", "--workspace"]),
            ("cargo test", vec!["test", "--workspace"]),
            ("cargo clippy", vec!["clippy", "--workspace"]),
            ("cargo build --release", vec!["build", "--release", "--workspace"]),
        ] {
            tasks.push(WorkspaceTask {
                label: lbl.into(),
                command: "cargo".into(),
                args: args.into_iter().map(str::to_string).collect(),
                source: "cargo".into(),
                problem_matcher: Some("$rustc".into()),
            });
        }
    }
    tasks
}

/// Parses `$rustc` / `$tsc` compiler output lines into structured problems for the Problems Panel.
pub fn run_rustc_problem_matcher(output: &str) -> Vec<MatchedProblem> {
    let mut problems = Vec::new();
    let header_re = Regex::new(r"^(error(?:\[E\d+\])?|warning):\s+(.+)$").unwrap();
    let loc_re = Regex::new(r"^\s*-->\s+([^:]+):(\d+):(\d+)").unwrap();
    let mut pending: Option<(String, String)> = None;

    for line in output.lines() {
        if let Some(caps) = header_re.captures(line) {
            let sev = if caps.get(1).unwrap().as_str().starts_with("error") {
                "error"
            } else {
                "warning"
            };
            pending = Some((sev.to_string(), caps.get(2).unwrap().as_str().to_string()));
        } else if let Some(caps) = loc_re.captures(line) {
            if let Some((severity, message)) = pending.take() {
                let file = PathBuf::from(caps.get(1).unwrap().as_str().trim());
                let line_no = caps.get(2).unwrap().as_str().parse::<usize>().unwrap_or(1);
                let col_no = caps.get(3).unwrap().as_str().parse::<usize>().unwrap_or(1);
                problems.push(MatchedProblem {
                    file,
                    line: line_no,
                    column: col_no,
                    severity,
                    message,
                });
            }
        }
    }
    problems
}
