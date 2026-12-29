use super::*;
use crate::debugger::{parse_dap_message, DapEvent};
use crate::node_host::QuickPickItemData;
use std::collections::{BTreeMap, HashSet, VecDeque};

#[cfg(test)]
mod tests;

const HOST: &str = "ExtHostDebugService";

#[derive(Default)]
pub(super) struct DebugService {
    providers: BTreeMap<u64, Provider>,
    factories: HashMap<u64, String>,
    types: HashSet<String>,
    next_handle: u64,
    run: Option<Run>,
}

struct Provider {
    kind: String,
    dynamic: bool,
    resolve: bool,
    substituted: bool,
}

enum Step {
    Provide(u64),
    Resolve(u64),
    Substitute,
    Resolved(u64),
    Start(Value),
}

struct Run {
    id: String,
    handle: u64,
    config: Value,
    waiting: Option<u32>,
    steps: VecDeque<Step>,
    pending: Option<(u32, Step)>,
    prompt: Option<String>,
    events: Option<mpsc::SyncSender<DapEvent>>,
    requests: HashMap<u64, String>,
    started: bool,
}

impl Run {
    fn dto(&self, root: &Path) -> Value {
        json!({"id":self.id,"type":self.config["type"],"name":self.config["name"],"configuration":self.config,"folderUri":uri(root)})
    }
}

impl DebugService {
    fn supports(&self, kind: &str) -> bool {
        self.types.contains(kind) || self.factories.values().any(|t| t == kind)
    }
}

impl Session {
    pub(super) fn debug_request(&mut self, req: u32, method: &str, args: &[Value]) -> Result<()> {
        let arg = |i: usize| args.get(i).unwrap_or(&Value::Null);
        let kind = || arg(0).as_str().filter(|k| !k.is_empty());
        match method {
            "$registerDebugTypes" => {
                self.debug.types = arg(0)
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
            }
            "$registerDebugAdapterDescriptorFactory" => {
                let (Some(kind), Some(handle)) = (kind(), arg(1).as_u64()) else {
                    return self.wb_error(req, "Invalid debug adapter registration");
                };
                self.debug.factories.insert(handle, kind.to_owned());
            }
            "$unregisterDebugAdapterDescriptorFactory" => {
                if let Some(handle) = arg(0).as_u64() {
                    self.debug.factories.remove(&handle);
                }
            }
            "$registerDebugConfigurationProvider" => {
                let (Some(kind), Some(handle)) = (kind(), arg(5).as_u64()) else {
                    return self.wb_error(req, "Invalid debug provider registration");
                };
                self.debug.providers.insert(
                    handle,
                    Provider {
                        kind: kind.to_owned(),
                        dynamic: arg(1) == 2 && arg(2) == true,
                        resolve: arg(3) == true,
                        substituted: arg(4) == true,
                    },
                );
            }
            "$unregisterDebugConfigurationProvider" => {
                if let Some(handle) = arg(0).as_u64() {
                    self.debug.providers.remove(&handle);
                    if matches!(self.debug.run.as_ref().and_then(|r|r.pending.as_ref()),Some((_,Step::Provide(id)|Step::Resolve(id)|Step::Resolved(id))) if *id==handle)
                    {
                        self.finish_debug(Some("Debug provider was removed"))?;
                    }
                }
            }
            "$startDebugging" => return self.begin_debug(req, arg(0), arg(1), arg(2)),
            "$stopDebugging" => {
                if self
                    .debug
                    .run
                    .as_ref()
                    .is_some_and(|run| arg(0).is_null() || arg(0) == run.id.as_str())
                {
                    self.finish_debug(None)?;
                }
            }
            "$acceptDAMessage" | "$acceptDAError" | "$acceptDAExit" => {
                if self
                    .debug
                    .run
                    .as_ref()
                    .is_some_and(|r| Some(r.handle) == arg(0).as_u64() && r.events.is_some())
                {
                    match method {
                        "$acceptDAMessage" => self.accept_debug_message(arg(1))?,
                        "$acceptDAError" => self.finish_debug(Some(
                            arg(2).as_str().unwrap_or("Debug adapter failed"),
                        ))?,
                        _ => self.finish_debug(None)?,
                    }
                }
            }
            "$sessionCached" => {}
            _ => return self.wb_error(req, "Unsupported debug operation"),
        }
        self.wb_answer(req, Reply::Empty)
    }

    fn begin_debug(
        &mut self,
        req: u32,
        folder: &Value,
        requested: &Value,
        options: &Value,
    ) -> Result<()> {
        let root = self.files.root();
        if !self.trust.allows_tasks(root) {
            return self.wb_error(req, "Trust the workspace before debugging");
        }
        if self.debug.run.is_some() {
            return self.wb_error(req, "Another debug session is pending or running");
        }
        if !folder.is_null()
            && editor::file_path(folder.get("uri").unwrap_or(folder))
                .and_then(|p| Path::new(&p).canonicalize().ok())
                != root.canonicalize().ok()
        {
            return self.wb_error(req, "Debug configuration belongs to a different workspace");
        }
        let mut steps = VecDeque::new();
        let mut config = if let Some(name) = requested.as_str() {
            let file = uri(&root.join(".vscode/launch.json"));
            let launches = self
                .files
                .read_document(&file)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&theme_core::strip_jsonc(&s)).ok())
                .unwrap_or_default();
            if let Some(config) = launches["configurations"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["name"] == name)
            {
                config.clone()
            } else {
                steps.extend(
                    self.debug
                        .providers
                        .iter()
                        .filter(|(_, p)| p.dynamic)
                        .map(|(&id, _)| Step::Provide(id)),
                );
                if steps.is_empty() {
                    return self.wb_error(req, "Unknown debug configuration");
                }
                requested.clone()
            }
        } else if requested.is_object() {
            requested.clone()
        } else {
            return self.wb_error(req, "Expected a configuration or name");
        };
        if config.is_object() {
            config = crate::launch::effective_config_for_platform(
                &config,
                crate::launch::current_platform_key(),
            );
            if let Some(no_debug) = options["noDebug"].as_bool() {
                config["noDebug"] = json!(no_debug);
            }
        }
        self.debug.next_handle += 1;
        self.debug.run = Some(Run {
            id: uuid::Uuid::new_v4().to_string(),
            handle: self.debug.next_handle,
            config,
            waiting: Some(req),
            steps,
            pending: None,
            prompt: None,
            events: None,
            requests: HashMap::new(),
            started: false,
        });
        self.resolve_debug()
    }

    fn resolve_debug(&mut self) -> Result<()> {
        let Some(run) = self.debug.run.as_mut() else {
            return Ok(());
        };
        if let Some(kind) = run.config["type"].as_str() {
            let providers = self
                .debug
                .providers
                .iter()
                .filter(|(_, p)| p.kind == kind || p.kind == "*");
            run.steps.extend(
                providers
                    .clone()
                    .filter(|(_, p)| p.resolve)
                    .map(|(&id, _)| Step::Resolve(id)),
            );
            run.steps.push_back(Step::Substitute);
            run.steps.extend(
                providers
                    .filter(|(_, p)| p.substituted)
                    .map(|(&id, _)| Step::Resolved(id)),
            );
        } else if !run.config.is_string() {
            return self.finish_debug(Some("Missing debugger type"));
        }
        self.advance_debug()
    }

    fn advance_debug(&mut self) -> Result<()> {
        let root = self.files.root();
        let Some(run) = self.debug.run.as_mut() else {
            return Ok(());
        };
        while let Some(step) = run.steps.pop_front() {
            let (method, handle) = match step {
                Step::Provide(id) => ("$provideDebugConfigurations", id),
                Step::Resolve(id) => ("$resolveDebugConfiguration", id),
                Step::Resolved(id) => ("$resolveDebugConfigurationWithSubstitutedVariables", id),
                Step::Substitute => {
                    match crate::launch::resolve(&run.config, root, None) {
                        Ok(config) => run.config = config,
                        Err(error) => return self.finish_debug(Some(&error.to_string())),
                    }
                    continue;
                }
                Step::Start(_) => unreachable!(),
            };
            if !self.debug.providers.contains_key(&handle) {
                continue;
            }
            let mut args = vec![json!(handle), uri(root)];
            if !matches!(step, Step::Provide(_)) {
                args.push(run.config.clone());
            }
            let seq = self.request(HOST, method, args)?;
            if let Some(run) = self.debug.run.as_mut() {
                run.pending = Some((seq, step));
            }
            return Ok(());
        }
        let Some(kind) = run.config["type"].as_str() else {
            return self.finish_debug(Some("Unknown debug configuration"));
        };
        if !(self.debug.types.contains(kind) || self.debug.factories.values().any(|t| t == kind)) {
            return self.finish_debug(Some("No extension adapter registered for this debugger"));
        }
        if !matches!(run.config["request"].as_str(), Some("launch" | "attach"))
            || !run.config["preLaunchTask"].is_null()
            || !run.config["postDebugTask"].is_null()
            || run.config.to_string().contains("${")
        {
            return self.finish_debug(Some(
                "Unsupported debug request, task or unresolved variable",
            ));
        }
        let request_id = format!("debug-{}", run.id);
        run.prompt = Some(request_id.clone());
        let description = format!(
            "{} ({kind})",
            run.config["request"].as_str().unwrap_or_default()
        );
        let detail = format!(
            "The extension can run code in this workspace. Target: {}",
            run.config
                .get("program")
                .or_else(|| run.config.get("processId"))
                .unwrap_or(&run.config["name"])
        );
        self.emit(Event::QuickPickRequest {
            request_id,
            title: "Allow this extension to start debugging?".into(),
            placeholder: root.display().to_string(),
            items: vec![
                QuickPickItemData {
                    index: 0,
                    label: "Cancel".into(),
                    description: String::new(),
                    detail: String::new(),
                },
                QuickPickItemData {
                    index: 1,
                    label: "Allow once".into(),
                    description,
                    detail,
                },
            ],
        });
        Ok(())
    }

    pub(super) fn debug_input(&mut self, msg: &Value) -> Result<bool> {
        let Some(run) = self.debug.run.as_ref() else {
            return Ok(false);
        };
        match msg["type"].as_str() {
            Some("quick_pick_response")
                if run.prompt.is_some() && run.prompt.as_deref() == msg["request_id"].as_str() =>
            {
                if msg["selected_index"] != 1
                    || !self.trust.allows_tasks(self.files.root())
                    || !self
                        .debug
                        .supports(run.config["type"].as_str().unwrap_or_default())
                {
                    self.finish_debug(None)?;
                } else {
                    let (tx, rx) = mpsc::sync_channel(512);
                    let event = Event::DebugAdapter {
                        id: run.id.clone(),
                        root: self.files.root().into(),
                        config: run.config.clone(),
                        events: std::sync::Arc::new(std::sync::Mutex::new(Some(rx))),
                    };
                    if let Some(run) = self.debug.run.as_mut() {
                        run.prompt = None;
                        run.events = Some(tx);
                    }
                    self.emit(event);
                }
            }
            Some("debug_declined") if msg["id"] == run.id => {
                self.finish_debug(Some("Debugger is busy or workspace changed"))?
            }
            Some("debug_message") if msg["id"] == run.id && run.events.is_some() => {
                let message = &msg["message"];
                if message["command"] == "disconnect" {
                    if run.started {
                        self.request(
                            HOST,
                            "$sendDAMessage",
                            vec![json!(run.handle), message.clone()],
                        )?;
                    }
                    self.finish_debug(None)?;
                } else if !self.trust.allows_tasks(self.files.root()) {
                    self.finish_debug(Some("Workspace trust changed"))?;
                } else if !run.started
                    && run.pending.is_none()
                    && message["command"] == "initialize"
                {
                    let seq = self.request(
                        HOST,
                        "$startDASession",
                        vec![json!(run.handle), run.dto(self.files.root())],
                    )?;
                    if let Some(run) = self.debug.run.as_mut() {
                        run.pending = Some((seq, Step::Start(message.clone())));
                    }
                } else if run.started {
                    self.send_debug_message(message.clone())?;
                }
            }
            Some("workspace_changed") => {
                self.finish_debug(None)?;
                return Ok(false);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn debug_reply(&mut self, req: u32, value: &Value, failed: bool) -> Result<bool> {
        let Some(run) = self.debug.run.as_mut() else {
            return Ok(false);
        };
        if !run.pending.as_ref().is_some_and(|(seq, _)| *seq == req) {
            return Ok(false);
        }
        let Some((_, step)) = run.pending.take() else {
            return Ok(false);
        };
        if failed {
            self.finish_debug(Some("Debug provider or adapter startup failed"))?;
            return Ok(true);
        }
        match step {
            Step::Provide(_) => {
                if let Some(config) = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|c| c["name"] == run.config)
                {
                    run.config = crate::launch::effective_config_for_platform(
                        config,
                        crate::launch::current_platform_key(),
                    );
                    run.steps.clear();
                    self.resolve_debug()?;
                } else {
                    self.advance_debug()?;
                }
            }
            Step::Start(message) => {
                run.started = true;
                self.send_debug_message(message)?;
            }
            _ if value.is_object() => {
                run.config = value.clone();
                self.advance_debug()?;
            }
            _ => self.finish_debug(None)?,
        }
        Ok(true)
    }

    fn send_debug_message(&mut self, mut message: Value) -> Result<()> {
        let Some(run) = self.debug.run.as_mut() else {
            return Ok(());
        };
        let command = message["command"].as_str().unwrap_or_default();
        if command == "setBreakpoints" {
            if let Some(path) = message["arguments"]["source"]["path"].as_str() {
                let resource = uri(Path::new(path));
                message["arguments"]["source"]["path"] = resource;
            }
        }
        let handle = run.handle;
        run.requests.insert(
            message["seq"].as_u64().unwrap_or_default(),
            message["command"].as_str().unwrap_or_default().to_owned(),
        );
        self.request(HOST, "$sendDAMessage", vec![json!(handle), message])?;
        Ok(())
    }

    fn accept_debug_message(&mut self, message: &Value) -> Result<()> {
        let Some(run) = self.debug.run.as_mut().filter(|r| r.started) else {
            return Ok(());
        };
        if message["type"] == "request" {
            let handle = run.handle;
            self.request(HOST,"$sendDAMessage",vec![json!(handle),json!({"type":"response","seq":0,"request_seq":message["seq"],"command":message["command"],"success":false,"message":"Reverse debug requests are unsupported"})])?;
            return Ok(());
        }
        let Some(event) = parse_dap_message(message) else {
            return Ok(());
        };
        let mut finish = matches!(event, DapEvent::Exited { .. } | DapEvent::Terminated);
        let mut launched = None;
        if let DapEvent::Response {
            request_seq,
            command,
            success,
            ..
        } = &event
        {
            if run.requests.get(request_seq) != Some(command) {
                return Ok(());
            }
            run.requests.remove(request_seq);
            if matches!(command.as_str(), "launch" | "attach") && *success {
                launched = run
                    .waiting
                    .take()
                    .map(|req| (req, run.dto(self.files.root())));
            }
            finish = !*success
                && matches!(
                    command.as_str(),
                    "initialize" | "launch" | "attach" | "configurationDone"
                );
        }
        if !run
            .events
            .as_ref()
            .is_some_and(|tx| tx.try_send(event).is_ok())
        {
            if let Some((req, _)) = launched {
                run.waiting = Some(req);
            }
            return self.finish_debug(Some("Workspace debug transport unavailable"));
        }
        if let Some((req, dto)) = launched {
            self.request(HOST, "$acceptDebugSessionStarted", vec![dto.clone()])?;
            self.request(HOST, "$acceptDebugSessionActiveChanged", vec![dto])?;
            self.wb_answer(req, Reply::Json(json!(true)))?;
        }
        if finish {
            self.finish_debug(None)?;
        }
        Ok(())
    }

    pub(super) fn cancel_debug(&mut self, req: u32) -> Result<()> {
        if self
            .debug
            .run
            .as_ref()
            .is_some_and(|r| r.waiting == Some(req))
        {
            self.finish_debug(None)?;
        }
        Ok(())
    }

    fn finish_debug(&mut self, error: Option<&str>) -> Result<()> {
        let Some(run) = self.debug.run.take() else {
            return Ok(());
        };
        if run.started || matches!(run.pending, Some((_, Step::Start(_)))) {
            self.request(HOST, "$stopDASession", vec![json!(run.handle)])?;
        }
        if let Some(tx) = &run.events {
            if let Some(error) = error {
                let _ = tx.try_send(DapEvent::Output {
                    category: "stderr".into(),
                    output: error.into(),
                });
            }
        }
        if let Some(req) = run.waiting {
            if let Some(error) = error {
                self.wb_error(req, error)?;
            } else {
                self.wb_answer(req, Reply::Json(json!(false)))?;
            }
        } else {
            self.request(
                HOST,
                "$acceptDebugSessionTerminated",
                vec![run.dto(self.files.root())],
            )?;
            self.request(HOST, "$acceptDebugSessionActiveChanged", vec![Value::Null])?;
        }
        Ok(())
    }
}
