//! Shared Markdown task board used by the UI and agent instructions.
// Adapted from necoder crates/project/src/todos.rs (GNU AGPL-3.0).
// Parsing, checkbox toggling and section insertion retain the reference's
// line-oriented design; storage uses local std::fs instead of its Host API.
use anyhow::{Context, Result, ensure};
use crate::TodoStatus;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoItem {
    /// Zero-based physical Markdown line, including headings and blank lines.
    pub line: usize,
    pub text: String,
    pub done: bool,
    pub status: TodoStatus,
    pub section: Option<String>,
}

pub fn todos_path(root: &Path) -> PathBuf {
    root.join(".nakroth").join("todos.md")
}

pub fn parse_todos(text: &str) -> Vec<TodoItem> {
    let mut items = Vec::new();
    let mut section = None;
    let mut fence: Option<(char, usize)> = None;
    for (line, raw) in text.lines().enumerate() {
        let trimmed = raw.trim_start();
        if let Some((marker, count)) = fence {
            if trimmed.chars().take_while(|&c| c == marker).count() >= count
                && trimmed.trim_matches(marker).trim().is_empty()
            {
                fence = None;
            }
            continue;
        }
        if let Some(marker @ ('`' | '~')) = trimmed.chars().next() {
            let count = trimmed.chars().take_while(|&c| c == marker).count();
            if count >= 3 {
                fence = Some((marker, count));
                continue;
            }
        }
        if let Some(heading) = trimmed.strip_prefix('#') {
            section = Some(heading.trim_start_matches('#').trim().to_string());
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("- [") else {
            continue;
        };
        let Some((mark, body)) = rest.split_once(']') else {
            continue;
        };
        let done = match mark {
            " " | "" => false,
            "x" | "X" => true,
            _ => continue,
        };
        let body = body.trim();
        let (text, status) = if done {
            (body, TodoStatus::Completed)
        } else if let Some(text) = body.strip_suffix("<!-- nakroth:in_progress -->") {
            (text.trim_end(), TodoStatus::InProgress)
        } else if let Some(text) = body.strip_suffix("<!-- nakroth:blocked -->") {
            (text.trim_end(), TodoStatus::Blocked)
        } else {
            (body, TodoStatus::Pending)
        };
        items.push(TodoItem {
            line,
            text: text.to_string(),
            done,
            status,
            section: section.clone(),
        });
    }
    items
}

pub fn toggle_todo_line(text: &str, line: usize) -> Option<(String, bool)> {
    let item = parse_todos(text)
        .into_iter()
        .find(|item| item.line == line)?;
    let mut lines: Vec<&str> = text.split('\n').collect();
    let target = lines.get(line)?;
    let position = target.len() - target.trim_start().len() + 3;
    let end = position + target[position..].find(']')?;
    let new_line = format!(
        "{}{}{}",
        &target[..position],
        if item.done { " " } else { "x" },
        &target[end..]
    );
    let new_line = if !item.done {
        new_line.trim_end_matches(" <!-- nakroth:in_progress -->")
            .trim_end_matches(" <!-- nakroth:blocked -->").to_string()
    } else { new_line };
    lines[line] = &new_line;
    Some((lines.join("\n"), !item.done))
}

/// Insert tasks in the requested section, creating it at the beginning if absent.
/// Existing bytes and newline style are retained; no-op input leaves the file alone.
pub fn append_todos(current: &str, texts: &[String], today: &str) -> String {
    let newline = if current.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let entries: String = texts
        .iter()
        .map(|text| text.trim())
        .filter(|text| !text.is_empty() && !text.contains(['\r', '\n']))
        .map(|text| format!("- [ ] {text}{newline}"))
        .collect();
    if entries.is_empty() {
        return current.to_string();
    }
    let heading = format!("# {today}");
    let lines: Vec<&str> = current.split_inclusive('\n').collect();
    if let Some(index) = lines.iter().position(|line| line.trim() == heading) {
        let mut insert_at = lines
            .iter()
            .enumerate()
            .skip(index + 1)
            .find(|(_, line)| line.trim_start().starts_with('#'))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());
        while insert_at > index + 1 && lines[insert_at - 1].trim().is_empty() {
            insert_at -= 1;
        }
        let offset: usize = lines[..insert_at].iter().map(|line| line.len()).sum();
        let separator = if offset > 0 && !current[..offset].ends_with('\n') {
            newline
        } else {
            ""
        };
        format!(
            "{}{separator}{entries}{}",
            &current[..offset],
            &current[offset..]
        )
    } else {
        format!("{heading}{newline}{entries}{newline}{current}")
    }
}

fn read_text(root: &Path) -> Result<String> {
    match fs::read_to_string(todos_path(root)) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error).context("Could not read shared task board"),
    }
}

pub fn read_todos(root: &Path) -> Result<Vec<TodoItem>> {
    Ok(parse_todos(&read_text(root)?))
}

fn write_text(root: &Path, text: &str) -> Result<()> {
    use std::io::Write;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .context("System clock predates Unix epoch")?
        .as_nanos();
    let temporary = root.join(".nakroth").join(format!(
        ".todos-{}-{timestamp}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .context("Could not create temporary task board")?;
    let result = (|| -> Result<()> {
        file.write_all(text.as_bytes())
            .context("Could not write task board")?;
        file.sync_all().context("Could not flush task board")?;
        drop(file);
        fs::rename(&temporary, todos_path(root)).context("Could not replace shared task board")?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub fn add_todo(root: &Path, text: &str) -> Result<()> {
    let text = text.trim();
    ensure!(
        !text.is_empty() && !text.contains(['\r', '\n']),
        "A task must be one nonempty line"
    );
    let current = read_text(root)?;
    let updated = append_todos(
        &current,
        &[text.to_string()],
        &chrono::Local::now().format("%Y-%m-%d").to_string(),
    );
    fs::create_dir_all(root.join(".nakroth")).context("Could not create task board directory")?;
    write_text(root, &updated)
}

fn expected_item(text: &str, line: usize, expected_text: &str) -> Result<TodoItem> {
    let item = parse_todos(text)
        .into_iter()
        .find(|item| item.line == line)
        .context("Task moved or was removed; refresh the board")?;
    ensure!(
        item.text == expected_text,
        "Task changed; refresh the board before updating it"
    );
    Ok(item)
}

pub fn toggle_todo(root: &Path, line: usize, expected_text: &str) -> Result<bool> {
    let text = read_text(root)?;
    expected_item(&text, line, expected_text)?;
    let (updated, done) = toggle_todo_line(&text, line).context("Task is not a checkbox")?;
    write_text(root, &updated)?;
    Ok(done)
}

pub fn set_todo_status(
    root: &Path,
    line: usize,
    expected_text: &str,
    completed: bool,
) -> Result<()> {
    let text = read_text(root)?;
    if expected_item(&text, line, expected_text)?.done != completed {
        let (updated, _) = toggle_todo_line(&text, line).context("Task is not a checkbox")?;
        write_text(root, &updated)?;
    }
    Ok(())
}

pub fn clear_completed(root: &Path) -> Result<()> {
    let text = read_text(root)?;
    let completed: std::collections::HashSet<usize> = parse_todos(&text)
        .into_iter()
        .filter(|item| item.done)
        .map(|item| item.line)
        .collect();
    if completed.is_empty() {
        return Ok(());
    }
    let updated: String = text
        .split_inclusive('\n')
        .enumerate()
        .filter(|(line, _)| !completed.contains(line))
        .map(|(_, text)| text)
        .collect();
    write_text(root, &updated)
}

/// Merge an agent snapshot by exact title; unrelated/manual rows are never removed.
/// Like direct Markdown writers, callers must serialize concurrent modifications.
pub fn sync_agent_items(root: &Path, items: &[(String, bool)]) -> Result<()> {
    for (title, completed) in items {
        if let Some(item) = read_todos(root)?
            .into_iter()
            .find(|item| item.text == title.trim())
        {
            set_todo_status(root, item.line, &item.text, *completed)?;
        } else {
            add_todo(root, title)?;
            if *completed {
                let item = read_todos(root)?
                    .into_iter()
                    .find(|item| item.text == title.trim())
                    .context("New task moved before its completion update")?;
                set_todo_status(root, item.line, &item.text, true)?;
            }
        }
    }
    Ok(())
}

/// Merge one agent's rows without claiming identically named manual/other-agent tasks.
/// Completion is monotonic for snapshots: explicit UI actions may reopen tasks.
/// Replacement is atomic, but callers must serialize read-modify-write operations.
pub fn sync_agent_items_scoped(root: &Path, source: &str, items: &[(String, bool)]) -> Result<()> {
    let source = source.replace(['\r', '\n'], " ");
    let source = source.trim();
    ensure!(!source.is_empty(), "Agent task source must not be empty");
    for (title, _) in items {
        ensure!(
            !title.trim().is_empty() && !title.contains(['\r', '\n']),
            "A task must be one nonempty line"
        );
    }
    if items.is_empty() {
        return Ok(());
    }
    let section = format!("Agent: {source}");
    let original = read_text(root)?;
    let mut updated = original.clone();
    for (title, completed) in items {
        let title = title.trim();
        let existing = parse_todos(&updated)
            .into_iter()
            .find(|item| item.text == title && item.section.as_deref() == Some(section.as_str()));
        if let Some(item) = existing {
            if *completed && !item.done {
                updated = toggle_todo_line(&updated, item.line)
                    .context("Task is not a checkbox")?
                    .0;
            }
        } else {
            updated = append_todos(&updated, &[title.to_string()], &section);
            if *completed {
                let item = parse_todos(&updated)
                    .into_iter()
                    .find(|item| {
                        item.text == title && item.section.as_deref() == Some(section.as_str())
                    })
                    .context("New agent task could not be located")?;
                updated = toggle_todo_line(&updated, item.line)
                    .context("Task is not a checkbox")?
                    .0;
            }
        }
    }
    if updated != original {
        fs::create_dir_all(root.join(".nakroth"))
            .context("Could not create task board directory")?;
        write_text(root, &updated)?;
    }
    Ok(())
}

pub fn sync_agent_statuses_scoped(root: &Path, source: &str, items: &[(String, String)]) -> Result<()> {
    let pairs: Vec<_> = items.iter().map(|(title, status)| {
        (title.clone(), matches!(status.as_str(), "completed" | "done" | "complete"))
    }).collect();
    for (_, status) in items {
        ensure!(matches!(status.as_str(), "pending" | "in_progress" | "running" | "active" | "blocked" | "completed" | "done" | "complete"), "Unknown task status: {status}");
    }
    sync_agent_items_scoped(root, source, &pairs)?;
    let section = format!("Agent: {}", source.replace(['\r', '\n'], " ").trim());
    let original = read_text(root)?;
    let mut lines: Vec<String> = original.lines().map(|line| line.trim_end_matches('\r').to_string()).collect();
    for (title, status) in items {
        let Some(row) = parse_todos(&lines.join("\n")).into_iter().find(|row| {
            row.text == title.trim() && row.section.as_deref() == Some(section.as_str())
        }) else { continue };
        if row.done { continue; }
        let marker = match status.as_str() {
            "in_progress" | "running" | "active" => " <!-- nakroth:in_progress -->",
            "blocked" => " <!-- nakroth:blocked -->",
            _ => "",
        };
        let line = &mut lines[row.line];
        for suffix in [" <!-- nakroth:in_progress -->", " <!-- nakroth:blocked -->"] {
            if let Some(text) = line.strip_suffix(suffix) { *line = text.to_string(); break; }
        }
        line.push_str(marker);
    }
    let newline = if original.contains("\r\n") { "\r\n" } else { "\n" };
    let mut updated = lines.join(newline);
    if original.ends_with('\n') { updated.push_str(newline); }
    if updated != original { write_text(root, &updated)?; }
    Ok(())
}

pub fn instructions(root: &Path) -> String {
    format!(
        "Shared task board: {}\nUse the todo_write tool with the full checklist to add or update tasks; it writes this board for you and works in read-only chat mode. Do not read or edit .nakroth/todos.md directly. Use status pending, in_progress, or completed. Preserve unrelated tasks, headings and prose; only mark items completed when the work is done.\n",
        todos_path(root).display()
    )
}

pub fn instructions_for_cli(root: &Path) -> String {
    format!(
        "Shared task board: {}\nUpdate this Markdown board directly with your file tools. Use `- [ ] task` for pending, `- [ ] task <!-- nakroth:in_progress -->` for in_progress, `- [ ] task <!-- nakroth:blocked -->` for blocked, and `- [x] task` for completed. Preserve unrelated tasks, headings and prose; only mark items completed when the work is done.\n",
        todos_path(root).display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections_and_ignores_fenced_examples() {
        let items =
            parse_todos("# Today\r\n  - [X] done\r\n```md\n- [ ] example\n```\n- [] pending");
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0],
            TodoItem {
                line: 1,
                text: "done".into(),
                done: true,
                status: crate::TodoStatus::Completed,
                section: Some("Today".into())
            }
        );
        assert_eq!(items[1].line, 5);
        assert!(!items[1].done);
    }

    #[test]
    fn toggles_only_checkbox_and_preserves_bytes() {
        assert_eq!(
            toggle_todo_line("# Notes\r\n  - [X] café  \r\nprose", 1),
            Some(("# Notes\r\n  - [ ] café  \r\nprose".into(), false))
        );
        assert!(toggle_todo_line("prose - [ ] example", 0).is_none());
        assert_eq!(
            toggle_todo_line("- [] compact", 0),
            Some(("- [x] compact".into(), true))
        );
    }

    #[test]
    fn append_preserves_existing_sections_and_crlf() {
        let source = "# Today\r\n- [ ] old\r\n\r\n# Later\r\nprose";
        assert_eq!(
            append_todos(source, &["new".into()], "Today"),
            "# Today\r\n- [ ] old\r\n- [ ] new\r\n\r\n# Later\r\nprose"
        );
        assert_eq!(append_todos(source, &[], "Today"), source);
        assert_eq!(
            append_todos("prose", &["new".into()], "Today"),
            "# Today\n- [ ] new\n\nprose"
        );
    }

    struct TestRoot(std::path::PathBuf);
    impl TestRoot {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            Self(std::env::temp_dir().join(format!(
                "nakroth-todos-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            )))
        }
    }
    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn file_operations_reject_stale_tasks_and_preserve_prose() {
        let root = TestRoot::new();
        assert!(read_todos(&root.0).unwrap().is_empty());
        assert!(!root.0.exists());
        add_todo(&root.0, "first").unwrap();
        let item = read_todos(&root.0).unwrap().remove(0);
        assert!(toggle_todo(&root.0, item.line, "stale").is_err());
        assert!(toggle_todo(&root.0, item.line, "first").unwrap());
        set_todo_status(&root.0, item.line, "first", true).unwrap();
        assert!(read_todos(&root.0).unwrap()[0].done);
        std::fs::write(
            todos_path(&root.0),
            "# Notes\r\n- [X] done\r\nprose\r\n- [ ] pending",
        )
        .unwrap();
        clear_completed(&root.0).unwrap();
        assert_eq!(
            std::fs::read_to_string(todos_path(&root.0)).unwrap(),
            "# Notes\r\nprose\r\n- [ ] pending"
        );
        assert!(add_todo(&root.0, " ").is_err());
        assert!(add_todo(&root.0, "one\ntwo").is_err());
    }

    #[test]
    fn agent_snapshots_preserve_other_tasks_and_are_idempotent() {
        let root = TestRoot::new();
        std::fs::create_dir_all(root.0.join(".nakroth")).unwrap();
        let source = "# Manual\r\nKeep these notes.\r\n- [ ] manual task\r\n# Other agent\r\n- [x] other task\r\n# Current agent\r\n- [ ] existing task\r\n";
        std::fs::write(todos_path(&root.0), source).unwrap();
        let snapshot = vec![("existing task".into(), true), ("new task".into(), false)];
        sync_agent_items(&root.0, &snapshot).unwrap();
        let first = std::fs::read_to_string(todos_path(&root.0)).unwrap();
        assert!(first.contains("# Manual\r\nKeep these notes.\r\n- [ ] manual task\r\n# Other agent\r\n- [x] other task\r\n# Current agent\r\n- [x] existing task\r\n"));
        sync_agent_items(&root.0, &snapshot).unwrap();
        assert_eq!(std::fs::read_to_string(todos_path(&root.0)).unwrap(), first);
        let items = read_todos(&root.0).unwrap();
        assert_eq!(items.len(), 4);
        assert_eq!(
            items.iter().filter(|item| item.text == "new task").count(),
            1
        );
        sync_agent_items(&root.0, &[]).unwrap();
        assert_eq!(std::fs::read_to_string(todos_path(&root.0)).unwrap(), first);
    }

    #[test]
    fn scoped_snapshots_do_not_reopen_or_claim_other_tasks() {
        let root = TestRoot::new();
        std::fs::create_dir_all(root.0.join(".nakroth")).unwrap();
        let original = "# Manual\nNotes\n- [x] same\n# Agent: A\n- [x] same\n";
        std::fs::write(todos_path(&root.0), original).unwrap();
        sync_agent_items_scoped(&root.0, "B", &[("same".into(), false)]).unwrap();
        sync_agent_items_scoped(&root.0, "A", &[("same".into(), false)]).unwrap();
        let first = std::fs::read_to_string(todos_path(&root.0)).unwrap();
        assert!(first.ends_with(original));
        let tasks = read_todos(&root.0).unwrap();
        assert_eq!(tasks.len(), 3);
        assert!(
            !tasks
                .iter()
                .find(|task| task.section.as_deref() == Some("Agent: B"))
                .unwrap()
                .done
        );
        sync_agent_items_scoped(&root.0, "B", &[("same".into(), true)]).unwrap();
        assert!(read_todos(&root.0).unwrap().iter().all(|task| task.done));
        let finished = std::fs::read_to_string(todos_path(&root.0)).unwrap();
        sync_agent_items_scoped(&root.0, "B", &[]).unwrap();
        assert_eq!(
            std::fs::read_to_string(todos_path(&root.0)).unwrap(),
            finished
        );
        assert!(
            std::fs::read_dir(root.0.join(".nakroth"))
                .unwrap()
                .all(|entry| entry.unwrap().file_name() == "todos.md")
        );
    }

    #[test]
    fn agent_status_survives_read_and_pending_transition() {
        let root = TestRoot::new();
        sync_agent_statuses_scoped(&root.0, "right-agent", &[("build task".into(), "in_progress".into())]).unwrap();
        let running = read_todos(&root.0).unwrap();
        assert_eq!(running[0].text, "build task");
        assert_eq!(running[0].status, crate::TodoStatus::InProgress);
        sync_agent_statuses_scoped(&root.0, "right-agent", &[("build task".into(), "pending".into())]).unwrap();
        assert_eq!(read_todos(&root.0).unwrap()[0].status, crate::TodoStatus::Pending);
        sync_agent_statuses_scoped(&root.0, "right-agent", &[("build task".into(), "blocked".into())]).unwrap();
        assert_eq!(read_todos(&root.0).unwrap()[0].status, crate::TodoStatus::Blocked);
        sync_agent_statuses_scoped(&root.0, "right-agent", &[("build task".into(), "completed".into())]).unwrap();
        sync_agent_statuses_scoped(&root.0, "right-agent", &[("build task".into(), "pending".into())]).unwrap();
        assert_eq!(read_todos(&root.0).unwrap()[0].status, crate::TodoStatus::Completed);
    }

    #[test]
    fn scoped_snapshot_sanitizes_source_and_validates_before_writing() {
        let root = TestRoot::new();
        sync_agent_items_scoped(&root.0, "A\nB", &[("task".into(), false)]).unwrap();
        assert_eq!(
            read_todos(&root.0).unwrap()[0].section.as_deref(),
            Some("Agent: A B")
        );
        let original = std::fs::read(todos_path(&root.0)).unwrap();
        assert!(
            sync_agent_items_scoped(
                &root.0,
                "A",
                &[("valid".into(), false), ("bad\ntask".into(), false)]
            )
            .is_err()
        );
        assert_eq!(std::fs::read(todos_path(&root.0)).unwrap(), original);
    }

    #[test]
    fn instructions_require_one_shared_file_for_all_agents() {
        let root = TestRoot::new();
        let prompt = instructions(&root.0);
        assert!(prompt.contains(todos_path(&root.0).to_str().unwrap()));
        assert!(prompt.contains("Use the todo_write tool"));
        assert!(prompt.contains("Do not read or edit .nakroth/todos.md directly"));
        assert!(prompt.contains("status pending, in_progress, or completed"));
        assert!(prompt.contains("Preserve unrelated tasks, headings and prose"));
    }

    #[test]
    fn instructions_for_cli_use_file_tools() {
        let root = TestRoot::new();
        let prompt = instructions_for_cli(&root.0);
        assert!(prompt.contains(todos_path(&root.0).to_str().unwrap()));
        assert!(prompt.contains("Update this Markdown board directly with your file tools"));
        assert!(prompt.contains("<!-- nakroth:in_progress -->"));
        assert!(prompt.contains("<!-- nakroth:blocked -->"));
        assert!(!prompt.contains("todo_write"));
        assert!(prompt.contains("Preserve unrelated tasks, headings and prose"));
    }

    #[test]
    fn invalid_utf8_is_an_error_and_is_not_overwritten() {
        let root = TestRoot::new();
        std::fs::create_dir_all(root.0.join(".nakroth")).unwrap();
        let invalid = b"# Notes\n- [ ] task\n\xff";
        std::fs::write(todos_path(&root.0), invalid).unwrap();
        assert!(read_todos(&root.0).is_err());
        assert!(add_todo(&root.0, "new task").is_err());
        assert!(clear_completed(&root.0).is_err());
        assert_eq!(std::fs::read(todos_path(&root.0)).unwrap(), invalid);
    }

    #[test]
    fn io_errors_are_not_hidden() {
        let root = TestRoot::new();
        std::fs::create_dir_all(todos_path(&root.0)).unwrap();
        assert!(read_todos(&root.0).is_err());
        assert!(add_todo(&root.0, "task").is_err());
    }
}
