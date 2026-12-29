use super::*;
use anyhow::{anyhow, ensure, Result};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use vsix_ext::launch::BeforeLaunch;
use vsix_ext::node_host::QuickPickItemData;

pub(super) enum ExtensionTask {
    Prompt { id: String, prompt: String, root: PathBuf, command: TaskCommand },
    Approved { id: String, root: PathBuf, command: TaskCommand, at: Instant },
    Running { id: String, cancel: Arc<AtomicBool>, custom: bool },
}

pub(super) enum TaskCommand {
    Process(BeforeLaunch),
    Custom { label: String, owner: String },
}

fn prepare(task: &Value, root: &Path, file: Option<&Path>) -> Result<TaskCommand> {
    let label = task["name"].as_str().unwrap_or("Extension task").chars().filter(|c| !c.is_control()).take(120).collect();
    let mut execution = task["execution"].clone();
    if let Some(marker) = execution.get("customExecution") {
        ensure!(marker == "customExecution" && execution.as_object().is_some_and(|obj| obj.len() == 1), "Invalid custom task execution");
        let owner = task["source"]["extensionId"].as_str().ok_or_else(|| anyhow!("Missing task owner"))?;
        return Ok(TaskCommand::Custom { label, owner:owner.to_owned() });
    }
    vsix_ext::launch::resolve_variables(&mut execution, root, file)?;
    let shell = execution["process"].is_null();
    let name = if !shell { &execution["process"] }
        else if execution["commandLine"].is_string() { &execution["commandLine"] }
        else { &execution["command"] };
    let command = name.as_str().filter(|s| !s.trim().is_empty() && !s.contains('\0'))
        .ok_or_else(|| anyhow!("A shell or process command is required"))?.to_owned();
    let args: Vec<String> = if execution["args"].is_null() { vec![] }
        else { serde_json::from_value(execution["args"].take())? };
    let options = &execution["options"];
    ensure!(options["executable"].is_null() && options["shell"].is_null() && options["shellArgs"].is_null(),
        "Custom task shells are not supported");
    let cwd = match &options["cwd"] {
        Value::Null => root.to_owned(),
        Value::String(folder) => root.join(folder),
        _ => anyhow::bail!("Expected a task working directory"),
    };
    ensure!(cwd.is_dir() && cwd.canonicalize()?.starts_with(root.canonicalize()?), "Task directory is outside the workspace");
    let env = if options["env"].is_null() { Default::default() }
        else { serde_json::from_value(options["env"].clone())? };
    Ok(TaskCommand::Process(BeforeLaunch { label, command, args, shell, cwd, env }))
}

impl Workspace {
    pub(crate) fn has_extension_task(&self) -> bool { self.extension_ui.task.is_some() }

    pub(crate) fn extension_task_cancel(&self) -> Option<Arc<AtomicBool>> {
        match &self.extension_ui.task {
            Some(ExtensionTask::Running { cancel, .. }) => Some(Arc::clone(cancel)),
            _ => None,
        }
    }

    fn reject_task(&self, id: &str, error: &str) {
        if let Some(host) = &self.node_ext_host { host.task_status(id, "rejected", None, None, Some(error)); }
    }

    pub(crate) fn prompt_extension_task(&mut self, id: String, root: PathBuf, task: &Value) {
        if self.has_extension_task() || self.terminal_cmd_running || self.pending_debug.is_some()
            || self.active_lsp_command.is_some() || self.ext_quick_pick.is_some() || self.ext_input_box.is_some() {
            return self.reject_task(&id, "The terminal or another prompt is busy");
        }
        if root != Path::new(&self.project_path) || !root.is_absolute() {
            return self.reject_task(&id, "The workspace has changed");
        }
        let command = match prepare(task, &root, self.active_open_path().map(PathBuf::as_path)) {
            Ok(command) => command,
            Err(error) => return self.reject_task(&id, &error.to_string()),
        };
        let Ok(root) = root.canonicalize() else { return self.reject_task(&id, "Unavailable workspace") };
        let prompt = format!("task-{}", uuid::Uuid::new_v4());
        let (label, kind, detail) = match &command {
            TaskCommand::Process(cmd) => (&cmd.label, if cmd.shell { "Shell" } else { "Process" },
                format!("{}\n{:?} {:?}\n{} environment overrides", cmd.cwd.display(), cmd.command, cmd.args, cmd.env.len())),
            TaskCommand::Custom { label, owner } => (label, "Custom execution", format!("{owner} controls this terminal and can run commands in this workspace.")),
        };
        self.ext_quick_pick = Some(crate::ExtQuickPickModal {
            request_id: prompt.clone(), title:format!("Run extension task {label}?"),
            placeholder:root.display().to_string(), filter:String::new(), selected_visible_idx:0,
            items:vec![
                QuickPickItemData { index:0, label:"Cancel".into(), description:String::new(), detail:String::new() },
                QuickPickItemData { index:1, label:"Run once".into(), description:kind.into(), detail },
            ],
        });
        self.extension_ui.task = Some(ExtensionTask::Prompt { id, prompt, root, command });
        self.input_target = InputTarget::ExtQuickPickSearch;
    }

    pub(crate) fn approve_extension_task(&mut self, request: &str, choice: Option<usize>) -> bool {
        if !matches!(&self.extension_ui.task, Some(ExtensionTask::Prompt { prompt, .. }) if prompt == request) { return false; }
        let Some(ExtensionTask::Prompt { id, root, command, .. }) = self.extension_ui.task.take() else { return false };
        if choice == Some(1) && Path::new(&self.project_path).canonicalize().is_ok_and(|p| p == root) {
            if let Some(host) = &self.node_ext_host {
                host.task_status(&id, "approved", None, None, None);
                self.extension_ui.task = Some(ExtensionTask::Approved { id, root, command, at:Instant::now() });
            }
        } else { self.reject_task(&id, "Task cancelled"); }
        true
    }

    pub(crate) fn expire_extension_task(&mut self) {
        if let Some(ExtensionTask::Approved { id, at, .. }) = &self.extension_ui.task {
            if at.elapsed() > Duration::from_secs(30) {
                self.reject_task(id, "Task approval expired");
                self.extension_ui.task = None;
            }
        }
    }

    pub(crate) fn start_extension_task(&mut self, request: &str) {
        if !matches!(&self.extension_ui.task, Some(ExtensionTask::Approved { id, .. }) if id == request) { return; }
        let Some(ExtensionTask::Approved { id, root, command, at }) = self.extension_ui.task.take() else { return };
        if self.terminal_cmd_running || self.active_lsp_command.is_some() || self.pending_debug.is_some()
            || at.elapsed() > Duration::from_secs(30)
            || !Path::new(&self.project_path).canonicalize().is_ok_and(|p| p == root)
            || matches!(&command, TaskCommand::Process(cmd) if !cmd.cwd.canonicalize().is_ok_and(|p| p.starts_with(&root))) {
            return self.reject_task(&id, "Task approval expired or workspace changed");
        }
        let label = match &command {
            TaskCommand::Process(cmd) => &cmd.label,
            TaskCommand::Custom { label, .. } => label,
        };
        self.terminal_lines.push(format!("[Task] {label}"));
        self.terminal_scroll = 0;
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = crate::panels::BottomPanelTab::Terminal;
        let TaskCommand::Process(command) = command else {
            if let Some(host) = &self.node_ext_host {
                self.terminal_cmd_running = true;
                self.terminal_lines.push(String::new());
                host.task_status(&id, "started", None, None, None);
                self.extension_ui.task = Some(ExtensionTask::Running { id, cancel:Default::default(), custom:true });
            }
            return;
        };
        self.extension_ui.task = Some(ExtensionTask::Running { id, cancel:Default::default(), custom:false });
        let mut process = crate::ide_runtime::prepare_task_command(command);
        process.stdin(std::process::Stdio::null());
        self.stream_prepared_command(process);
    }

    pub(crate) fn extension_task_output(&mut self, request: &str, text: &str) {
        if !matches!(&self.extension_ui.task, Some(ExtensionTask::Running { id, custom:true, .. }) if id == request) { return; }
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 || self.terminal_lines.is_empty() { self.terminal_lines.push(String::new()); }
            if let Some(last) = self.terminal_lines.last_mut() {
                last.extend(line.chars().filter(|c| *c != '\r').take(65536usize.saturating_sub(last.len())));
            }
        }
        let excess = self.terminal_lines.len().saturating_sub(self.settings.terminal_scrollback.clamp(200, 1500));
        self.terminal_lines.drain(..excess);
    }

    pub(crate) fn complete_custom_task(&mut self, request: &str, code: Option<i32>) {
        if matches!(&self.extension_ui.task, Some(ExtensionTask::Running { id, custom:true, .. }) if id == request) {
            self.extension_ui.task = None;
            self.terminal_cmd_running = false;
            if let Some(code) = code { self.terminal_lines.push(format!("[exit {code}]")); }
        }
    }

    pub(crate) fn extension_task_started(&self, pid: u32) {
        if let (Some(host), Some(ExtensionTask::Running { id, .. })) = (&self.node_ext_host, &self.extension_ui.task) {
            host.task_status(id, "started", Some(pid), None, None);
        }
    }

    pub(crate) fn finish_extension_task(&mut self, code: Option<i32>) {
        if let Some(ExtensionTask::Running { id, cancel, .. }) = &self.extension_ui.task {
            if code.is_none() { cancel.store(true, Ordering::SeqCst); }
            if let Some(host) = &self.node_ext_host { host.task_status(id, "finished", None, code, None); }
            self.extension_ui.task = None;
        }
    }

    pub(crate) fn stop_extension_task(&mut self, request: &str) {
        match &self.extension_ui.task {
            Some(ExtensionTask::Running { id, .. }) if id == request => self.kill_running_terminal_process(),
            Some(ExtensionTask::Prompt { id, .. }) if id == request => self.respond_ext_quick_pick(None),
            Some(ExtensionTask::Approved { id, .. }) if id == request => {
                self.reject_task(id, "Task cancelled");
                self.extension_ui.task = None;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn custom_task_never_becomes_a_shell_command() {
        let mut task = json!({"source":{"extensionId":"fixture.tasks"}, "name":"demo",
            "execution":{"customExecution":"customExecution"}});
        let root = Path::new(".");
        assert!(matches!(prepare(&task, root, None), Ok(TaskCommand::Custom { owner, .. }) if owner == "fixture.tasks"));
        task["execution"]["commandLine"] = json!("invalid");
        assert!(prepare(&task, root, None).is_err());
        task["execution"]["customExecution"] = json!(true);
        assert!(prepare(&task, root, None).is_err());
    }
}
