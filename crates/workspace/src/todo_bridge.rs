use super::{InputTarget, NakrothRootWindow, WorkspaceMode};
use agent_skills::{todos, TodoBoardItem, TodoStatus};
use std::path::{Path, PathBuf};

fn status_after_agent_snapshot(refreshed: TodoStatus, incoming: &str) -> TodoStatus {
    // A stale agent snapshot cannot reopen completion already recorded on disk.
    if refreshed == TodoStatus::Completed { return TodoStatus::Completed; }
    match incoming {
        "completed" | "done" => TodoStatus::Completed,
        "in_progress" | "running" | "active" => TodoStatus::InProgress,
        "blocked" => TodoStatus::Blocked,
        _ => TodoStatus::Pending,
    }
}

pub(super) fn write_native_todos(root: &Path, items: &[(String, String)]) -> anyhow::Result<()> {
    todos::sync_agent_statuses_scoped(root, "agent", items)
}

impl NakrothRootWindow {
    pub fn refresh_shared_todos(&mut self, force: bool) -> bool {
        if !force && self.todo_project == self.project_path
            && self.todo_poll_at.elapsed() < std::time::Duration::from_secs(1) {
            return false;
        }
        self.todo_poll_at = std::time::Instant::now();
        let switched = self.todo_project != self.project_path;
        self.todo_project = self.project_path.clone();
        match todos::read_todos(Path::new(&self.project_path)) {
            Ok(rows) => {
                let mut items = Vec::with_capacity(rows.len());
                for row in rows {
                    let previous = if switched { None } else {
                        self.todo_board.items.iter().find(|item| item.title == row.text && item.description == row.section)
                    };
                    let status = row.status;
                    items.push(TodoBoardItem {
                        id: format!("line:{}", row.line), title: row.text,
                        description: row.section, status,
                        assigned_thread_id: previous.and_then(|item| item.assigned_thread_id.clone()),
                        linked_files: vec![todos::todos_path(Path::new(&self.project_path))],
                        updated_at: 0,
                    });
                }
                let changed = switched || !self.todo_error.is_empty()
                    || serde_json::to_string(&items).ok() != serde_json::to_string(&self.todo_board.items).ok();
                self.todo_board.items = items;
                if force || switched { self.todo_error.clear(); }
                changed
            }
            Err(error) => {
                if switched { self.todo_board.items.clear(); }
                let message = format!("Todos: {error:#}");
                let changed = self.todo_error != message || switched;
                self.todo_error = message;
                changed
            }
        }
    }

    pub fn add_shared_todo(&mut self, title: impl Into<String>, _linked_file: Option<PathBuf>) -> String {
        let title = title.into();
        match todos::add_todo(Path::new(&self.project_path), &title) {
            Ok(()) => {
                self.refresh_shared_todos(true);
                self.todo_board.items.iter().rev().find(|item| item.title == title.trim())
                    .map(|item| item.id.clone()).unwrap_or_default()
            }
            Err(error) => { self.todo_error = format!("Todos: {error:#}"); String::new() }
        }
    }

    pub fn toggle_shared_todo(&mut self, id: &str) {
        let Some(item) = self.todo_board.items.iter().find(|item| item.id == id).cloned() else { return; };
        let Some(line) = id.strip_prefix("line:").and_then(|n| n.parse().ok()) else { return; };
        match todos::toggle_todo(Path::new(&self.project_path), line, &item.title) {
            Ok(_) => { self.todo_board.set_status(id, TodoStatus::Pending); self.refresh_shared_todos(true); }
            Err(error) => { self.todo_error = format!("Todos: {error:#}"); }
        }
    }

    pub fn clear_completed_todos(&mut self) {
        match todos::clear_completed(Path::new(&self.project_path)) {
            Ok(()) => { self.refresh_shared_todos(true); }
            Err(error) => { self.todo_error = format!("Todos: {error:#}"); }
        }
    }

    pub fn import_agent_todos(&mut self, root: &str, source: &str, items: &[acp_client::AgentTodoItem]) {
        let updates: Vec<_> = items.iter().filter(|item| !item.content.trim().is_empty())
            .map(|item| (item.content.clone(), item.status.clone()))
            .collect();
        if let Err(error) = todos::sync_agent_statuses_scoped(Path::new(root), source, &updates) {
            self.todo_error = format!("Todos: {error:#}");
            return;
        }
        if root != self.project_path { return; }
        self.refresh_shared_todos(true);
        let normalized_source = source.replace(['\r', '\n'], " ");
        let section = format!("Agent: {}", normalized_source.trim());
        for source in items {
            if let Some(item) = self.todo_board.items.iter_mut().find(|item| item.title == source.content.trim() && item.description.as_deref() == Some(section.as_str())) {
                item.status = status_after_agent_snapshot(item.status, &source.status);
            }
        }
    }

    pub fn prepare_todo_prompt(&mut self, id: &str, terminal: bool, cx: &mut gpui::Context<Self>) {
        let Some(item) = self.todo_board.items.iter().find(|item| item.id == id).cloned() else { return; };
        let prompt = format!("{}\n\nWork on this task: {}\nMark its checkbox complete only after verifying the result.",
            todos::instructions(Path::new(&self.project_path)), item.title);
        if terminal {
            let fleet_target = if self.mode == WorkspaceMode::Fleet {
                self.fleet_active_terminal_task_id.clone()
            } else { None };
            let target = if let Some(tid) = fleet_target.as_ref() {
                self.fleet_task_ptys.get_mut(tid)
            } else if self.terminal_split_focused && self.split_interactive_pty.is_some() { self.split_interactive_pty.as_mut() }
                else { self.interactive_pty.as_mut() };
            if let Some(pty) = target {
                match pty.write_paste(&prompt.replace('\n', " ")) {
                    Ok(()) => { self.input_target = InputTarget::TerminalInput; }
                    Err(error) => { self.todo_error = format!("Todos: {error:#}"); }
                }
            } else {
                self.todo_error = i18n::tr("Open the agent terminal before inserting a task.").to_string();
            }
        } else {
            let draft = std::mem::replace(&mut self.current_thread_mut().draft_input, prompt);
            let attachments = std::mem::take(&mut self.current_thread_mut().attachments);
            self.send_ai_prompt(cx);
            self.current_thread_mut().draft_input = draft;
            self.current_thread_mut().attachments = attachments;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::status_after_agent_snapshot;
    use agent_skills::{todos, TodoStatus};

    #[test]
    fn native_todos_write_to_project_even_with_isolated_execution_dir() {
        let project = std::env::temp_dir().join(format!("nakroth-project-todos-{}", std::process::id()));
        let isolated = project.join("isolated-chat");
        std::fs::create_dir_all(&isolated).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
        let _cleanup = Cleanup(project.clone());
        super::write_native_todos(&project, &[("first task".into(), "in_progress".into())]).unwrap();
        assert_eq!(todos::read_todos(&project).unwrap()[0].status, TodoStatus::InProgress);
        assert!(!todos::todos_path(&isolated).exists());
    }

    #[test]
    fn stale_agent_snapshot_keeps_file_and_display_completed() {
        let root = std::env::temp_dir().join(format!("nakroth-todo-display-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
        }
        let _cleanup = Cleanup(root.clone());
        todos::sync_agent_items_scoped(&root, "test-agent", &[("verified task".into(), true)]).unwrap();
        for status in ["pending", "in_progress", "running", "active", "blocked", "unknown"] {
            todos::sync_agent_items_scoped(&root, "test-agent", &[("verified task".into(), false)]).unwrap();
            let row = todos::read_todos(&root).unwrap().remove(0);
            assert!(row.done);
            let refreshed = if row.done { TodoStatus::Completed } else { TodoStatus::Pending };
            assert_eq!(status_after_agent_snapshot(refreshed, status), TodoStatus::Completed);
        }
        assert_eq!(status_after_agent_snapshot(TodoStatus::Pending, "running"), TodoStatus::InProgress);
        assert_eq!(status_after_agent_snapshot(TodoStatus::Pending, "blocked"), TodoStatus::Blocked);
        assert_eq!(status_after_agent_snapshot(TodoStatus::InProgress, "pending"), TodoStatus::Pending);
    }
}
