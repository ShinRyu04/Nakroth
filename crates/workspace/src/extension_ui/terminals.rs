use super::*;
use crate::{panels::BottomPanelTab, pty_terminal::InteractivePtySession as Pty, TerminalTabSlot};
use anyhow::{anyhow, ensure, Result};
use serde_json::json;
use std::{collections::VecDeque, path::Path};
use vsix_ext::node_host::{QuickPickItemData, TerminalAction as Action};

#[derive(Default)]
pub(super) struct Terminals {
    live: HashMap<u32, (u16, u16)>,
    active: Option<u32>,
    prompt: Option<Prompt>,
    queued: VecDeque<(u32, Action)>,
}

struct Prompt {
    request: String,
    id: u32,
    root: PathBuf,
    action: Run,
    at: Instant,
}

enum Run {
    Open { title: String, cwd: PathBuf, profile: String, args: Option<Vec<String>>, custom: bool },
    Send(String),
}

fn label(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_control()).take(80).collect()
}

fn input(text: &str, enter: bool) -> String {
    let mut text = text.replace("\r\n", "\r").replace('\n', "\r");
    if enter && !text.ends_with('\r') { text.push('\r'); }
    text
}

fn prepare(config: &Value, root: &Path, default: &str) -> Result<Run> {
    let title = label(config["name"].as_str().unwrap_or("Extension"));
    let custom = config["isExtensionCustomPtyTerminal"] == true;
    if custom {
        return Ok(Run::Open { title, cwd:root.to_owned(), profile:"Extension PTY".into(), args:None, custom });
    }
    ensure!(config["strictEnv"] != true && (config["env"].is_null() || config["env"].as_object().is_some_and(|env| env.is_empty())), "Custom terminal environments are unsupported");
    let cwd = match &config["cwd"] {
        Value::Null => root.to_owned(),
        Value::String(path) => root.join(path),
        uri if uri["scheme"] == "file" && uri["authority"].as_str().unwrap_or_default().is_empty() => {
            let path = uri["path"].as_str().ok_or_else(|| anyhow!("Invalid terminal URI"))?;
            let path = if cfg!(windows) && path.as_bytes().get(2) == Some(&b':') { path.trim_start_matches('/') } else { path };
            root.join(path)
        }
        _ => anyhow::bail!("Invalid terminal directory"),
    };
    let cwd = cwd.canonicalize()?;
    ensure!(cwd.is_dir() && cwd.starts_with(root), "Terminal directory is outside the workspace");
    let (profile, args) = if let Some(program) = config["shellPath"].as_str() {
        ensure!(!program.trim().is_empty() && !program.contains('\0'), "Invalid terminal executable");
        let args: Vec<String> = match &config["shellArgs"] {
            Value::Null => vec![],
            Value::String(s) => vec![s.clone()],
            args => serde_json::from_value(args.clone())?,
        };
        ensure!(args.iter().all(|arg| !arg.contains('\0')), "Invalid terminal arguments");
        (program.to_owned(), Some(args))
    } else {
        ensure!(config["shellPath"].is_null() && config["shellArgs"].is_null(), "Terminal arguments require an executable");
        (default.to_owned(), None)
    };
    Ok(Run::Open { title, cwd, profile, args, custom })
}

impl Workspace {
    fn terminal_status(&self, id: u32, stage: &str, data: Value) {
        if let Some(host) = &self.node_ext_host { host.terminal_status(id, stage, data); }
    }

    fn extension_terminal_index(&self, id: u32) -> Option<usize> {
        if self.interactive_pty.as_ref().is_some_and(|pty| pty.extension_id == Some(id)) {
            return Some(self.active_terminal_tab_idx);
        }
        self.terminal_tabs.iter().position(|tab| tab.pty.as_ref().is_some_and(|pty| pty.extension_id == Some(id)))
    }

    fn extension_terminal(&mut self, id: u32) -> Option<&mut Pty> {
        self.interactive_pty.iter_mut().chain(self.terminal_tabs.iter_mut().filter_map(|t| t.pty.as_mut()))
            .find(|pty| pty.extension_id == Some(id))
    }

    fn close_extension_terminal(&mut self, id: u32, code: Option<i32>, reason: u8) {
        let state = &mut self.extension_ui.terminals;
        state.live.remove(&id);
        state.queued.retain(|(target, _)| *target != id);
        if state.prompt.as_ref().is_some_and(|p| p.id == id) {
            state.prompt = None;
            self.ext_quick_pick = None;
            self.input_target = InputTarget::None;
        }
        if let Some(index) = self.extension_terminal_index(id) {
            if self.terminal_tabs.len() == 1 {
                self.interactive_pty = None;
                let tab = &mut self.terminal_tabs[0];
                tab.title = self.terminal_shell_profile.clone();
                tab.profile = self.terminal_shell_profile.clone();
                tab.id = "term-1".into();
            } else {
                self.close_terminal_tab(index);
            }
        }
        self.terminal_status(id, "closed", json!({"code":code,"reason":reason}));
    }

    pub(super) fn reset_extension_terminals(&mut self) {
        let ids: Vec<_> = self.extension_ui.terminals.live.keys().copied().collect();
        for id in ids { self.close_extension_terminal(id, None, 1); }
    }

    pub(crate) fn handle_extension_terminal(&mut self, root: PathBuf, id: u32, action: Action) {
        if root != Path::new(&self.project_path) || !root.is_absolute() || self.node_ext_host.is_none() {
            if matches!(action, Action::Create { .. }) { self.terminal_status(id, "closed", json!({"reason":0})); }
            return;
        }
        match action {
            Action::Dispose => self.close_extension_terminal(id, None, 4),
            Action::Exit { code } => self.close_extension_terminal(id, code, 2),
            Action::Data { text } => {
                if let Some(pty) = self.extension_terminal(id) { pty.extension_output(&text); }
            }
            Action::Title { title } => {
                if let Some(index) = self.extension_terminal_index(id) {
                    let title = label(&title);
                    self.terminal_tabs[index].title = title.clone();
                    self.terminal_status(id, "title", json!(title));
                }
            }
            action => {
                if self.extension_ui.terminals.queued.len() >= 64 {
                    self.close_extension_terminal(id, None, 0);
                    return;
                }
                self.extension_ui.terminals.queued.push_back((id, action));
            }
        }
        self.advance_terminal_queue();
    }

    fn advance_terminal_queue(&mut self) {
        while self.extension_ui.terminals.prompt.is_none() {
            let Some((id, action)) = self.extension_ui.terminals.queued.pop_front() else { break };
            let index = self.extension_terminal_index(id);
            let root = Path::new(&self.project_path);
            let run = match action {
                Action::Create { config } if index.is_none() => {
                    let prepared = root.canonicalize().map_err(anyhow::Error::from)
                        .and_then(|folder| prepare(&config, &folder, &self.terminal_shell_profile));
                    match prepared {
                        Ok(run) => run,
                        Err(err) => {
                            self.output_channels.push("Extensions", err.to_string());
                            self.close_extension_terminal(id, None, 0);
                            continue;
                        }
                    }
                }
                Action::Send { text, enter } if index.is_some() => Run::Send(input(&text, enter)),
                Action::Show { preserve } => {
                    if let Some(index) = index {
                        let previous = self.input_target;
                        self.docks.active_bottom_tab = BottomPanelTab::Terminal;
                        self.docks.bottom_visible = true;
                        self.switch_terminal_tab(index);
                        if preserve || self.ext_quick_pick.is_some() || self.ext_input_box.is_some() { self.input_target = previous; }
                    }
                    continue;
                }
                Action::Hide => {
                    if index == Some(self.active_terminal_tab_idx) && self.docks.active_bottom_tab == BottomPanelTab::Terminal {
                        self.docks.bottom_visible = false;
                        self.terminal_maximized = false;
                        if self.input_target == InputTarget::TerminalInput { self.input_target = InputTarget::None; }
                    }
                    continue;
                }
                _ => continue,
            };
            let (title, detail) = match &run {
                Run::Open { custom:true, .. } => ("Open an extension terminal?", "The extension receives all input typed in this tab.".to_owned()),
                Run::Open { profile, cwd, args, .. } => ("Start this extension shell?", format!("{profile:?} {:?}\n{cwd:?}", args.as_deref().unwrap_or_default())),
                Run::Send(text) => ("Send this input to the terminal?", format!("{text:?}\n\\r presses Enter and can run a command.")),
            };
            let folder = root.canonicalize().ok();
            if self.ext_quick_pick.is_some() || self.ext_input_box.is_some() || detail.len() > 1024 || folder.is_none() {
                if matches!(run, Run::Open { .. }) { self.close_extension_terminal(id, None, 0); }
                self.output_channels.push("Extensions", "Terminal approval unavailable or request too long");
                continue;
            }
            let request = format!("terminal-{}", uuid::Uuid::new_v4());
            self.ext_quick_pick = Some(crate::ExtQuickPickModal {
                request_id:request.clone(), title:title.into(), placeholder:root.display().to_string(),
                selected_visible_idx:0, filter:String::new(), items:vec![
                    QuickPickItemData { index:0, label:"Cancel".into(), description:String::new(), detail:String::new() },
                    QuickPickItemData { index:1, label:"Allow once".into(), description:format!("Extension terminal #{id}"), detail },
                ],
            });
            self.input_target = InputTarget::ExtQuickPickSearch;
            self.extension_ui.terminals.prompt = Some(Prompt { id, request, action:run, root:folder.unwrap_or_default(), at:Instant::now() });
        }
    }

    pub(crate) fn approve_extension_terminal(&mut self, request: &str, choice: Option<usize>) -> bool {
        if !self.extension_ui.terminals.prompt.as_ref().is_some_and(|p| p.request == request) { return false; }
        let Some(prompt) = self.extension_ui.terminals.prompt.take() else { return false };
        self.input_target = InputTarget::None;
        let id = prompt.id;
        let opening = matches!(prompt.action, Run::Open { .. });
        if choice == Some(1) && self.node_ext_host.is_some() && prompt.at.elapsed() < Duration::from_secs(60)
            && Path::new(&self.project_path).canonicalize().is_ok_and(|root| root == prompt.root) {
            if let Err(err) = self.apply_terminal_action(id, prompt.action, &prompt.root) {
                self.output_channels.push("Extensions", err.to_string());
                if opening { self.close_extension_terminal(id, None, 0); }
            }
        } else if opening { self.close_extension_terminal(id, None, 0); }
        self.advance_terminal_queue();
        true
    }

    fn apply_terminal_action(&mut self, id: u32, action: Run, root: &Path) -> Result<()> {
        match action {
            Run::Send(text) => self.extension_terminal(id).filter(|pty| pty.is_running())
                .ok_or_else(|| anyhow!("Terminal closed"))?.write_input(&text),
            Run::Open { title, cwd, profile, args, custom } => {
                ensure!(self.extension_ui.terminals.live.len() < 32 && self.extension_terminal_index(id).is_none(), "Terminal unavailable");
                ensure!(cwd.starts_with(root) && cwd.is_dir() && cwd.canonicalize()? == cwd, "Terminal directory changed");
                let cwd = cwd.to_str().ok_or_else(|| anyhow!("Invalid terminal path"))?;
                let (columns, rows) = self.compute_terminal_grid_size();
                let scrollback = self.settings.terminal_scrollback;
                let mut pty = if custom { Pty::extension_pty(columns, rows, scrollback) }
                    else if let Some(args) = args { Pty::spawn_extension(&profile, &args, cwd, columns, rows, scrollback)? }
                    else { Pty::spawn_with_scrollback(&profile, cwd, columns, rows, None, scrollback)? };
                pty.extension_id = Some(id);
                let pid = pty.process_id();
                self.terminal_tabs.push(TerminalTabSlot { id:format!("ext-term-{id}"), title, profile, pty:Some(pty) });
                self.extension_ui.terminals.live.insert(id, (columns, rows));
                self.terminal_status(id, "started", json!({"pid":pid,"columns":columns,"rows":rows}));
                Ok(())
            }
        }
    }

    pub(crate) fn poll_extension_terminals(&mut self) -> bool {
        let mut changed = false;
        if self.extension_ui.terminals.prompt.as_ref().is_some_and(|p| p.at.elapsed() >= Duration::from_secs(60)) {
            self.respond_ext_quick_pick(None);
            changed = true;
        }
        let ids: Vec<_> = self.extension_ui.terminals.live.keys().copied().collect();
        for id in ids {
            let Some(pty) = self.extension_terminal(id) else {
                self.close_extension_terminal(id, None, 3);
                changed = true;
                continue;
            };
            if !pty.is_running() {
                let code = pty.exit_code();
                self.close_extension_terminal(id, code, 2);
                changed = true;
                continue;
            }
            let (columns, rows) = pty.size();
            if let Some(text) = pty.take_extension_input() { self.terminal_status(id, "input", json!(text)); }
            if self.extension_ui.terminals.live.insert(id, (columns, rows)) != Some((columns, rows)) {
                self.terminal_status(id, "resize", json!({"columns":columns,"rows":rows}));
            }
        }
        let active = self.interactive_pty.as_ref().and_then(|pty| pty.extension_id);
        if active != self.extension_ui.terminals.active {
            self.extension_ui.terminals.active = active;
            self.terminal_status(active.unwrap_or_default(), "active", Value::Null);
        }
        self.advance_terminal_queue();
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_terminal_commands_preserve_arguments_and_enter() {
        assert_eq!(input("abc", false), "abc");
        assert_eq!(input("abc", true), "abc\r");
        assert_eq!(input("a\r\nb\n", true), "a\rb\r");
        let root = std::env::temp_dir().canonicalize().unwrap();
        let config = json!({"shellPath":"my shell","shellArgs":["--flag", "a b"]});
        let Run::Open { args, .. } = prepare(&config, &root, "").unwrap() else { panic!() };
        assert_eq!(args.unwrap(), ["--flag", "a b"]);
        assert!(prepare(&json!({"cwd":".."}), &root, "").is_err());
        assert!(prepare(&json!({"shellArgs":["--flag"]}), &root, "").is_err());
        assert!(prepare(&json!({"env":{"PATH":"."}}), &root, "").is_err());
    }
}
