use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TestRunState {
    NotRun,
    Running,
    Passed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredTest {
    pub id: String,
    pub name: String,
    pub file: PathBuf,
    pub line_1based: usize,
    pub runner: String, // cargo | pytest | vitest | go
    pub state: TestRunState,
    pub duration_ms: Option<u64>,
}

/// Discovers unit tests across Rust, Python, TypeScript/JS, and Go source files.
pub fn discover_tests_in_source(file: PathBuf, ext: &str, source: &str) -> Vec<DiscoveredTest> {
    let mut out = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    match ext.to_ascii_lowercase().as_str() {
        "rs" => {
            let fn_re = Regex::new(r"^\s*(?:pub\s+)?(?:async\s+)?fn\s+([A-Za-z0-9_]+)").unwrap();
            for i in 0..lines.len() {
                let t = lines[i].trim();
                if t == "#[test]" || t == "#[tokio::test]" || t == "#[gpui::test]" {
                    for j in (i + 1)..(i + 4).min(lines.len()) {
                        if let Some(caps) = fn_re.captures(lines[j]) {
                            let name = caps.get(1).unwrap().as_str().to_string();
                            out.push(DiscoveredTest {
                                id: format!("{}::{name}", file.display()),
                                name,
                                file: file.clone(),
                                line_1based: j + 1,
                                runner: "cargo".into(),
                                state: TestRunState::NotRun,
                                duration_ms: None,
                            });
                            break;
                        }
                    }
                }
            }
        }
        "py" => {
            let re = Regex::new(r"^\s*(?:async\s+)?def\s+(test_[A-Za-z0-9_]+)").unwrap();
            for (idx, line) in lines.iter().enumerate() {
                if let Some(caps) = re.captures(line) {
                    let name = caps.get(1).unwrap().as_str().to_string();
                    out.push(DiscoveredTest {
                        id: format!("{}::{name}", file.display()),
                        name,
                        file: file.clone(),
                        line_1based: idx + 1,
                        runner: "pytest".into(),
                        state: TestRunState::NotRun,
                        duration_ms: None,
                    });
                }
            }
        }
        "ts" | "tsx" | "js" | "jsx" => {
            let re = Regex::new(r#"^\s*(?:test|it)\s*\(\s*['"]([^'"]+)['"]"#).unwrap();
            for (idx, line) in lines.iter().enumerate() {
                if let Some(caps) = re.captures(line) {
                    let name = caps.get(1).unwrap().as_str().to_string();
                    out.push(DiscoveredTest {
                        id: format!("{}::{name}", file.display()),
                        name,
                        file: file.clone(),
                        line_1based: idx + 1,
                        runner: "vitest".into(),
                        state: TestRunState::NotRun,
                        duration_ms: None,
                    });
                }
            }
        }
        "go" => {
            let re = Regex::new(r"^\s*func\s+(Test[A-Za-z0-9_]+)\s*\(").unwrap();
            for (idx, line) in lines.iter().enumerate() {
                if let Some(caps) = re.captures(line) {
                    let name = caps.get(1).unwrap().as_str().to_string();
                    out.push(DiscoveredTest {
                        id: format!("{}::{name}", file.display()),
                        name,
                        file: file.clone(),
                        line_1based: idx + 1,
                        runner: "go".into(),
                        state: TestRunState::NotRun,
                        duration_ms: None,
                    });
                }
            }
        }
        _ => {}
    }
    out
}

pub fn exact_run_command(test: &DiscoveredTest, crate_name: Option<&str>) -> Vec<String> {
    match test.runner.as_str() {
        "cargo" => {
            let mut cmd = vec!["cargo".into(), "test".into()];
            if let Some(c) = crate_name {
                cmd.push("-p".into());
                cmd.push(c.into());
            }
            cmd.push(test.name.clone());
            cmd.push("--".into());
            cmd.push("--exact".into());
            cmd.push("--nocapture".into());
            cmd
        }
        "pytest" => vec!["pytest".into(), "-k".into(), test.name.clone()],
        "vitest" => vec!["npx".into(), "vitest".into(), "run".into(), "-t".into(), test.name.clone()],
        "go" => vec!["go".into(), "test".into(), "-run".into(), format!("^{}$", test.name)],
        _ => vec![],
    }
}
