pub mod mcp;
pub mod todos;

use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TodoStatus {
    Pending,
    InProgress,
    Completed,
    Blocked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoBoardItem {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub status: TodoStatus,
    pub assigned_thread_id: Option<String>,
    pub linked_files: Vec<PathBuf>,
    pub updated_at: i64,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct AutonomousTodoBoard {
    pub items: Vec<TodoBoardItem>,
}

impl AutonomousTodoBoard {
    pub fn add(&mut self, title: impl Into<String>, linked_file: Option<PathBuf>) -> String {
        let id = format!("todo-{}", self.items.len() + 1);
        self.items.push(TodoBoardItem {
            id: id.clone(),
            title: title.into(),
            description: None,
            status: TodoStatus::Pending,
            assigned_thread_id: None,
            linked_files: linked_file.into_iter().collect(),
            updated_at: Utc::now().timestamp(),
        });
        id
    }

    pub fn set_status(&mut self, id: &str, status: TodoStatus) -> bool {
        if let Some(it) = self.items.iter_mut().find(|i| i.id == id) {
            it.status = status;
            it.updated_at = Utc::now().timestamp();
            true
        } else {
            false
        }
    }

    pub fn delegate_to_agent(&mut self, id: &str, thread_id: &str) -> bool {
        if let Some(it) = self.items.iter_mut().find(|i| i.id == id) {
            it.status = TodoStatus::InProgress;
            it.assigned_thread_id = Some(thread_id.to_string());
            it.updated_at = Utc::now().timestamp();
            true
        } else {
            false
        }
    }

    pub fn progress_counts(&self) -> (usize, usize) {
        let done = self.items.iter().filter(|i| i.status == TodoStatus::Completed).count();
        (done, self.items.len())
    }

    pub fn has_remaining(&self) -> bool {
        self.items
            .iter()
            .any(|i| matches!(i.status, TodoStatus::Pending | TodoStatus::InProgress))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedSkill {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub body: String,
    pub enabled: bool,
}

/// Parses a `SKILL.md` file with YAML frontmatter (`---\nname: ...\ndescription: ...\n---`).
pub fn parse_skill_md(path: &Path, raw: &str) -> Option<LoadedSkill> {
    let trimmed = raw.trim_start();
    let (front, body) = if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end_idx) = rest.find("\n---") {
            (&rest[..end_idx], rest[end_idx + 4..].trim().to_string())
        } else {
            ("", trimmed.to_string())
        }
    } else {
        ("", trimmed.to_string())
    };
    let mut name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("unnamed-skill")
        .to_string();
    let mut description = String::new();

    if !front.trim().is_empty() {
        if let Ok(yaml) = serde_yaml::from_str::<serde_yaml::Value>(front) {
            if let Some(n) = yaml.get("name").and_then(|v| v.as_str()) {
                name = n.to_string();
            }
            if let Some(d) = yaml.get("description").and_then(|v| v.as_str()) {
                description = d.to_string();
            }
        }
    }

    Some(LoadedSkill {
        name,
        description,
        path: path.to_path_buf(),
        body,
        enabled: true,
    })
}

/// Discovers `SKILL.md` across a list of skill root directories (`.nakroth/skills`, `.claude/skills`, `.gemini/config/skills`, etc.).
pub fn discover_skills_in_dirs(roots: &[PathBuf]) -> Result<Vec<LoadedSkill>> {
    let mut found = Vec::new();
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        for entry in fs::read_dir(root)?.flatten() {
            let candidate = entry.path().join("SKILL.md");
            if candidate.is_file() {
                if let Ok(raw) = fs::read_to_string(&candidate) {
                    if let Some(skill) = parse_skill_md(&candidate, &raw) {
                        found.push(skill);
                    }
                }
            }
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptRecipe {
    pub id: String,
    pub slash_command: String,
    pub title: String,
    pub template: String,
}

pub fn builtin_recipes() -> Vec<PromptRecipe> {
    vec![
        PromptRecipe {
            id: "review-diff".into(),
            slash_command: "/review".into(),
            title: "Code Review Working Diff".into(),
            template: "Review the current git diff for bugs, regressions, and Zero-Blue compliance.".into(),
        },
        PromptRecipe {
            id: "fix-tests".into(),
            slash_command: "/fix-tests".into(),
            title: "Fix Failing Cargo Tests".into(),
            template: "Run cargo test --workspace, diagnose every failure, fix root causes, and re-verify.".into(),
        },
        PromptRecipe {
            id: "audit-security".into(),
            slash_command: "/security".into(),
            title: "Security & Sandbox Audit".into(),
            template: "Audit input boundaries, secret storage, and process spawning for vulnerabilities.".into(),
        },
        PromptRecipe {
            id: "goal-runner".into(),
            slash_command: "/goal".into(),
            title: "Autonomous Continuous Goal Loop".into(),
            template: "Execute all remaining Todo Board items autonomously until 100% completed and verified.".into(),
        },
    ]
}

#[derive(Debug, Clone)]
pub struct AutoPromptGoalLoop {
    pub enabled: bool,
    pub max_auto_turns: usize,
    pub turns_executed: usize,
}

impl Default for AutoPromptGoalLoop {
    fn default() -> Self {
        Self {
            enabled: false,
            max_auto_turns: 25,
            turns_executed: 0,
        }
    }
}

impl AutoPromptGoalLoop {
    pub fn should_continue(&self, board: &AutonomousTodoBoard, build_green: bool) -> bool {
        self.enabled
            && self.turns_executed < self.max_auto_turns
            && (board.has_remaining() || !build_green)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn todo_board_delegation_and_goal_loop_work() {
        let mut board = AutonomousTodoBoard::default();
        let t1 = board.add("Implement SKILL.md loader", None);
        let t2 = board.add("Wire recipes", None);
        assert_eq!(board.progress_counts(), (0, 2));
        board.delegate_to_agent(&t1, "thread-1");
        assert_eq!(board.items[0].status, TodoStatus::InProgress);
        board.set_status(&t1, TodoStatus::Completed);
        assert_eq!(board.progress_counts(), (1, 2));

        let goal = AutoPromptGoalLoop {
            enabled: true,
            max_auto_turns: 10,
            turns_executed: 1,
        };
        assert!(goal.should_continue(&board, true));
        board.set_status(&t2, TodoStatus::Completed);
        assert!(!goal.should_continue(&board, true));
    }

    #[test]
    fn discovers_and_parses_skill_md_frontmatter() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("nakroth-skills-{nanos}"));
        let sdir = root.join("nakroth-blade");
        fs::create_dir_all(&sdir).unwrap();
        fs::write(
            sdir.join("SKILL.md"),
            "---\nname: nakroth-blade\ndescription: Abyssal code slasher\n---\n# Body\nStrike cleanly.\n",
        )
        .unwrap();
        let found = discover_skills_in_dirs(&[root.clone()]).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "nakroth-blade");
        assert_eq!(found[0].description, "Abyssal code slasher");
        assert_eq!(builtin_recipes().len(), 4);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn mcp_stdio_broker_dispatches_initialize_tools_list_and_call() {
        let mut broker = mcp::McpClientBroker::default();
        broker.add_server(mcp::ExternalMcpServerConfig {
            name: "filesystem".into(),
            command: "npx".into(),
            args: vec!["-y".into(), "@modelcontextprotocol/server-filesystem".into()],
            enabled: true,
        });
        assert_eq!(broker.servers.len(), 1);

        let init = broker.dispatch_stdio_jsonrpc(&serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize"}));
        assert_eq!(init["result"]["serverInfo"]["name"], "nakroth-stdio-mcp");

        let list = broker.dispatch_stdio_jsonrpc(&serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
        assert!(list["result"]["tools"].as_array().unwrap().len() >= 17);

        let call = broker.dispatch_stdio_jsonrpc(&serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"editor_open"}}));
        assert!(call["result"]["content"][0]["text"].as_str().unwrap().contains("editor_open"));
    }
}
