use super::*;
use std::collections::{BTreeMap, VecDeque};

const TASK_LIMIT: usize = 2048;

#[derive(Default)]
pub(super) struct Tasks {
    providers: BTreeMap<u64, String>,
    queries: HashMap<u32, Query>,
    pending: HashMap<u32, (u32, Step)>,
    known: VecDeque<(Option<u64>, Value)>,
    custom: VecDeque<(Value, String)>,
    execution: Option<Execution>,
}

struct Execution {
    id: String,
    request: Value,
    owner: Option<u64>,
    task: Value,
    waiting: Option<u32>,
    dispatched: bool,
    terminal: Option<u32>,
    start_reply: Option<u32>,
    opening: Option<u32>,
    pid: Option<u32>,
    finished: Option<Value>,
}

impl Execution {
    fn dto(&self) -> Value {
        json!({"id":self.id,"task":self.task})
    }
}

struct Query {
    filter: Option<String>,
    configured: Vec<Value>,
    results: Vec<(Option<u64>, Value)>,
    resolving: bool,
}

enum Step {
    Activate,
    List(u64),
    Resolve(u64, Value),
}

impl Tasks {
    fn assign_id(custom: &mut VecDeque<(Value, String)>, task: &mut Value) -> bool {
        if !task["execution"].is_object() { return false; }
        if let Some(marker) = task["execution"].get("customExecution") {
            if marker != "customExecution" { return false; }
            let Some(index) = custom.iter().position(|(dto, _)| dto == task) else { return false };
            let Some((_, id)) = custom.remove(index) else { return false };
            task["_id"] = json!(id);
        } else {
            task["_id"] = json!(uuid::Uuid::new_v4().to_string());
        }
        true
    }

    pub(super) fn cancel(&mut self, id: u32) {
        self.queries.remove(&id);
        self.pending.retain(|_, (query, _)| *query != id);
    }
}

fn matches_definition(task: &Value, definition: &Value) -> bool {
    definition.as_object().is_some_and(|keys| keys.iter().all(|(key, value)| task["definition"].get(key) == Some(value)))
}

fn configured_tasks(files: &workspace::Services, filter: Option<&str>) -> Vec<Value> {
    let root = files.root();
    let file = root.join(".vscode/tasks.json");
    let Ok(raw) = files.read_document(&uri(&file)) else { return Vec::new() };
    let Ok(config) = serde_json::from_str::<Value>(&theme_core::strip_jsonc(&raw)) else { return Vec::new() };
    config["tasks"].as_array().into_iter().flatten().take(512).filter_map(|raw| {
        let task = crate::launch::effective_config_for_platform(raw, crate::launch::current_platform_key());
        let kind = task["type"].as_str().unwrap_or("shell");
        if filter.is_some_and(|name| name != kind) { return None; }
        let label = task["label"].as_str().or_else(|| task["script"].as_str()).unwrap_or(kind);
        let mut definition = task.as_object()?.clone();
        for key in ["label", "detail", "windows", "linux", "osx", "options", "presentation", "runOptions", "problemMatcher", "isBackground", "group", "dependsOn", "dependsOrder", "hide"] {
            definition.remove(key);
        }
        definition.insert("type".into(), json!(kind));
        let mut result = json!({"definition":definition,"name":label,"source":{"label":"Workspace","scope":uri(root)},
            "isBackground":task["isBackground"] == true,"problemMatchers":[],"detail":task["detail"]});
        if matches!(kind, "process" | "shell") {
            let command = task["command"].as_str()?;
            let args = task["args"].as_array().cloned().unwrap_or_default();
            let key = if kind == "process" { "process" } else { "command" };
            result["execution"] = json!({(key):command,"args":args,"options":task["options"]});
        }
        Some(result)
    }).collect()
}

impl Session {
    pub(super) fn task_request(&mut self, req: u32, method: &str, args: &[Value]) -> Result<bool> {
        let first = args.first().unwrap_or(&Value::Null);
        let reply = match method {
            "$registerTaskProvider" => {
                if let (Some(handle), Some(kind)) = (first.as_u64(), args.get(1).and_then(Value::as_str)) {
                    self.tasks.providers.insert(handle, kind.into());
                }
                Reply::Empty
            }
            "$unregisterTaskProvider" => {
                if let Some(handle) = first.as_u64() {
                    self.tasks.providers.remove(&handle);
                    if let Some(run) = self.tasks.execution.as_ref().filter(|run| run.owner == Some(handle) && !run.dispatched) {
                        let id = run.id.clone();
                        self.emit(Event::TaskStop { id:id.clone() });
                        self.task_status(&json!({"stage":"rejected","id":id,"error":"Task provider disposed"}))?;
                    }
                    self.tasks.known.retain(|(owner, _)| *owner != Some(handle));
                    for query in self.tasks.queries.values_mut() {
                        query.results.retain(|(owner, _)| *owner != Some(handle));
                    }
                    let discarded: Vec<_> = self.tasks.pending.iter().filter_map(|(seq, (_, step))| {
                        matches!(step, Step::List(id) | Step::Resolve(id, _) if *id == handle).then_some(*seq)
                    }).collect();
                    for seq in discarded { self.task_reply(seq, &Value::Null)?; }
                }
                Reply::Empty
            }
            "$getTaskExecution" => {
                if first["id"].is_null() && first["execution"]["customExecution"] == "customExecution" {
                    if let Some(index) = self.tasks.custom.iter().rposition(|(dto, _)| dto == first) {
                        self.tasks.custom.remove(index);
                    }
                }
                if !self.trust.allows_tasks(self.files.root()) {
                    self.wb_error(req, "Trust this workspace before running a task")?;
                    return Ok(true);
                }
                if self.tasks.execution.is_some() {
                    self.wb_error(req, "A task is already pending or running")?;
                    return Ok(true);
                }
                let (owner, task) = if let Some(handle) = first["id"].as_str() {
                    self.tasks.known.iter().find(|(_, t)| t["_id"] == handle && t["definition"]["type"] == first["type"])
                        .cloned().unwrap_or_default()
                } else { (None, first.clone()) };
                if [&task["source"]["scope"], &first["workspaceFolder"]].into_iter().any(|scope| {
                    scope.is_object() && !editor::file_path(scope).map(PathBuf::from)
                        .is_some_and(|path| path.is_absolute() && self.trust.allows_tasks(&path))
                }) {
                    self.wb_error(req, "Task belongs to a different workspace")?;
                    return Ok(true);
                }
                if !task["execution"].is_object() || task["execution"].get("customExecution").is_some_and(|v| v != "customExecution") {
                    self.wb_error(req, "Unknown task or missing execution")?;
                    return Ok(true);
                }
                let id = uuid::Uuid::new_v4().to_string();
                self.emit(Event::TaskRun { id:id.clone(), root:self.files.root().into(), task:task.clone() });
                self.tasks.execution = Some(Execution {
                    id, request:first.clone(), owner, task, waiting:Some(req), dispatched:false,
                    terminal:None, start_reply:None, opening:None, pid:None, finished:None,
                });
                return Ok(true);
            }
            "$executeTask" => {
                let trusted = self.trust.allows_tasks(self.files.root());
                let Some(run) = self.tasks.execution.as_mut().filter(|e| e.request == *first && !e.dispatched && e.waiting.is_none()) else {
                    self.wb_error(req, "Task was not approved or has already started")?;
                    return Ok(true);
                };
                if !trusted {
                    let id = run.id.clone();
                    self.emit(Event::TaskStop { id });
                    self.wb_error(req, "Workspace trust changed")?;
                    return Ok(true);
                }
                run.dispatched = true;
                let id = run.id.clone();
                self.emit(Event::TaskStart { id });
                Reply::Empty
            }
            "$terminateTask" => {
                if let Some(run) = self.tasks.execution.as_ref().filter(|e| first == e.id.as_str()) {
                    self.emit(Event::TaskStop { id:run.id.clone() });
                }
                Reply::Empty
            }
            "$createTaskId" => {
                let id = uuid::Uuid::new_v4().to_string();
                if first["execution"]["customExecution"] == "customExecution" {
                    if self.tasks.custom.len() >= TASK_LIMIT { self.tasks.custom.pop_front(); }
                    self.tasks.custom.push_back((first.clone(), id.clone()));
                }
                Reply::Json(json!(id))
            }
            "$customExecutionComplete" => {
                if let Some(run) = self.tasks.execution.as_ref().filter(|run| run.terminal.is_some() && first == run.id.as_str()) {
                    self.task_terminal("$sendProcessExit", &json!(run.terminal), &args.get(1).cloned().unwrap_or_default())?;
                }
                Reply::Empty
            }
            "$fetchTasks" => {
                if self.tasks.queries.len() >= 32 { return self.send(rpc::encode(&Message::ReplyOk { req, value: Reply::Json(json!([])) })).map(|_| true); }
                let filter = first["type"].as_str().map(str::to_owned);
                let mut configured = configured_tasks(&self.files, filter.as_deref());
                let mut results = Vec::new();
                configured.retain(|task| {
                    if task["execution"].is_object() { results.push((None, task.clone())); false } else { true }
                });
                let mut kinds: std::collections::BTreeSet<_> = configured.iter().filter_map(|task| task["definition"]["type"].as_str().map(str::to_owned)).collect();
                kinds.extend(filter.iter().cloned());
                self.tasks.queries.insert(req, Query { filter, configured, results, resolving:false });
                for kind in kinds {
                    if self.tasks.providers.values().any(|p| *p == kind) { continue; }
                    let seq = self.request("ExtHostExtensionService", "$activateByEvent", vec![json!(format!("onTaskType:{kind}")), json!(0)])?;
                    self.tasks.pending.insert(seq, (req, Step::Activate));
                }
                self.advance_query(req, true)?;
                return Ok(true);
            }
            _ => return Ok(false),
        };
        self.send(rpc::encode(&Message::ReplyOk { req, value: reply }))?;
        Ok(true)
    }

    fn advance_query(&mut self, req: u32, list: bool) -> Result<()> {
        if self.tasks.pending.values().any(|(owner, _)| *owner == req) { return Ok(()); }
        let Some(query) = self.tasks.queries.get(&req) else { return Ok(()) };
        if list {
            let providers: Vec<_> = self.tasks.providers.iter().filter(|(_, kind)| query.filter.as_ref().is_none_or(|f| f == *kind))
                .map(|(&handle, kind)| (handle, kind.clone())).collect();
            for (handle, kind) in providers {
                let seq = self.request("ExtHostTask", "$provideTasks", vec![json!(handle), json!({(kind):true})])?;
                self.tasks.pending.insert(seq, (req, Step::List(handle)));
            }
            if self.tasks.pending.values().any(|(owner, _)| *owner == req) { return Ok(()); }
        }
        let Some(mut query) = self.tasks.queries.remove(&req) else { return Ok(()) };
        if !query.resolving {
            query.resolving = true;
            for task in std::mem::take(&mut query.configured) {
                let definition = &task["definition"];
                if let Some((_, found)) = query.results.iter_mut().find(|(_, item)| matches_definition(item, definition)) {
                    found["name"] = task["name"].clone();
                    continue;
                }
                let Some((&handle,_)) = self.tasks.providers.iter().find(|(_, kind)| definition["type"].as_str() == Some(kind.as_str())) else { continue };
                let seq = self.request("ExtHostTask", "$resolveTask", vec![json!(handle), task.clone()])?;
                self.tasks.pending.insert(seq, (req, Step::Resolve(handle, task)));
            }
            if self.tasks.pending.values().any(|(owner, _)| *owner == req) {
                self.tasks.queries.insert(req, query);
                return Ok(());
            }
        }
        let results = query.results.into_iter().take(TASK_LIMIT).map(|(owner, mut task)| {
            if owner.is_none() { Tasks::assign_id(&mut self.tasks.custom, &mut task); }
            if self.tasks.known.len() >= TASK_LIMIT { self.tasks.known.pop_front(); }
            self.tasks.known.push_back((owner, task.clone()));
            task
        }).collect();
        self.send(rpc::encode(&Message::ReplyOk { req, value: Reply::Json(Value::Array(results)) }))
    }

    pub(super) fn cancel_task_request(&mut self, req: u32) {
        self.tasks.cancel(req);
        if self.tasks.execution.as_ref().is_some_and(|run| run.waiting == Some(req)) {
            if let Some(run) = self.tasks.execution.take() { self.emit(Event::TaskStop { id:run.id }); }
        }
    }

    pub(super) fn task_status(&mut self, msg: &Value) -> Result<()> {
        let Some(run) = self.tasks.execution.as_mut().filter(|run| msg["id"] == run.id) else { return Ok(()) };
        let dto = run.dto();
        let id = run.id.clone();
        match msg["stage"].as_str() {
            Some("approved") => {
                if let Some(req) = run.waiting.take() { self.wb_answer(req, Reply::Json(dto))?; }
            }
            Some("started") if run.dispatched && run.pid.is_none() && run.terminal.is_none() => {
                let custom = run.task["execution"]["customExecution"] == "customExecution";
                if !custom {
                    run.pid = msg["pid"].as_u64().and_then(|pid| u32::try_from(pid).ok()).filter(|pid| *pid != 0);
                    if run.pid.is_none() { return Ok(()); }
                }
                let definition = run.task["definition"].clone();
                let name = run.task["name"].clone();
                let seq = self.request("ExtHostTask", "$onWillStartTask", vec![json!(id)])?;
                let terminal = custom.then_some(seq | (1 << 31));
                if let Some(number) = terminal {
                    self.request("ExtHostTerminalService", "$acceptTerminalOpened", vec![json!(number), Value::Null, name.clone(), json!({"name":name})])?;
                }
                let reply = self.request("ExtHostTask", "$onDidStartTask", vec![dto, json!(terminal), definition])?;
                if let Some(run) = &mut self.tasks.execution {
                    run.terminal = terminal;
                    run.start_reply = Some(reply);
                }
            }
            Some("rejected" | "finished" | "closed") => {
                // A short-lived process can exit before the host finishes publishing its start.
                if run.pid.is_some() && run.start_reply.is_some() {
                    run.finished = Some(msg.clone());
                    return Ok(());
                }
                let Some(run) = self.tasks.execution.take() else { return Ok(()) };
                if let Some(req) = run.waiting {
                    self.wb_error(req, msg["error"].as_str().unwrap_or("Task cancelled"))?;
                    return Ok(());
                }
                if let Some(terminal) = run.terminal {
                    if msg["stage"] != "closed" {
                        self.request("ExtHostTerminalService", "$acceptProcessShutdown", vec![json!(terminal), json!(true)])?;
                    }
                    self.request("ExtHostTerminalService", "$acceptTerminalClosed", vec![json!(terminal), msg["code"].clone(), json!(2)])?;
                } else if run.pid.is_some() {
                    let mut end = json!({"id":id});
                    if msg["code"].is_number() { end["exitCode"] = msg["code"].clone(); }
                    self.request("ExtHostTask", "$onDidEndTaskProcess", vec![end])?;
                }
                self.request("ExtHostTask", "$OnDidEndTask", vec![dto])?;
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn task_terminal(&mut self, method: &str, terminal: &Value, value: &Value) -> Result<bool> {
        let Some(run) = self.tasks.execution.as_ref().filter(|run| run.terminal.is_some_and(|n| terminal == n)) else { return Ok(false) };
        let id = run.id.clone();
        match method {
            "$sendProcessData" => {
                if let Some(text) = value.as_str() { self.emit(Event::TaskOutput { id, text:text.into() }); }
            }
            "$dispose" => self.emit(Event::TaskStop { id }),
            "$sendProcessExit" => {
                let code = value.as_i64().and_then(|v| i32::try_from(v).ok());
                self.emit(Event::TaskComplete { id:id.clone(), code });
                self.task_status(&json!({"stage":"closed","id":id,"code":code}))?;
            }
            _ => {}
        }
        Ok(true)
    }

    pub(super) fn task_start_reply(&mut self, seq: u32, failed: bool) -> Result<bool> {
        let Some(run) = self.tasks.execution.as_mut() else { return Ok(false) };
        if run.opening == Some(seq) {
            run.opening = None;
            if !failed { return Ok(true); }
        } else if run.start_reply != Some(seq) { return Ok(false); }
        run.start_reply = None;
        let id = run.id.clone();
        if failed {
            run.pid = None;
            self.emit(Event::TaskStop { id:id.clone() });
            self.task_status(&json!({"stage":"rejected","id":id}))?;
        } else if let Some(terminal) = run.terminal {
            let opening = self.request("ExtHostTerminalService", "$startExtensionTerminal", vec![json!(terminal), Value::Null])?;
            if let Some(run) = &mut self.tasks.execution { run.opening = Some(opening); }
        } else if let Some(pid) = run.pid {
            let finished = run.finished.take();
            self.request("ExtHostTask", "$onDidStartTaskProcess", vec![json!({"id":id,"processId":pid})])?;
            if let Some(msg) = finished { self.task_status(&msg)?; }
        }
        Ok(true)
    }

    pub(super) fn task_reply(&mut self, seq: u32, data: &Value) -> Result<bool> {
        let Some((req, step)) = self.tasks.pending.remove(&seq) else { return Ok(false) };
        let Some(query) = self.tasks.queries.get_mut(&req) else { return Ok(true) };
        let list = matches!(&step, Step::Activate);
        match step {
            Step::Activate => {}
            Step::List(handle) => {
                if let Some(kind) = self.tasks.providers.get(&handle) {
                    let remaining = TASK_LIMIT.saturating_sub(query.results.len());
                    query.results.extend(data["tasks"].as_array().into_iter().flatten()
                        .filter(|task| task["definition"]["type"].as_str() == Some(kind.as_str()))
                        .take(remaining).cloned().filter_map(|mut task| {
                            Tasks::assign_id(&mut self.tasks.custom, &mut task).then_some((Some(handle), task))
                        }));
                }
            }
            Step::Resolve(handle, task) => {
                if self.tasks.providers.contains_key(&handle) && matches_definition(data, &task["definition"]) {
                    let mut resolved = data.clone();
                    if Tasks::assign_id(&mut self.tasks.custom, &mut resolved) {
                        resolved["name"] = task["name"].clone();
                        query.results.push((Some(handle), resolved));
                    }
                }
            }
        }
        self.advance_query(req, list)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_task_provider_preserves_custom_execution() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let ext = root.join("fixture");
        std::fs::create_dir(&ext).unwrap();
        let main = ext.join("extension.js");
        std::fs::write(ext.join("package.json"), r#"{"name":"tasks","publisher":"fixture","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.90.0"},"activationEvents":["*"]}"#).unwrap();
        std::fs::write(&main, r#"const v = require('vscode');
exports.activate = async () => {
  const events = [];
  v.tasks.onDidStartTask(({execution}) => events.push(`start:${execution.task.name}`));
  v.tasks.onDidStartTaskProcess(({processId}) => events.push(`pid:${processId}`));
  v.tasks.onDidEndTaskProcess(({exitCode}) => events.push(`exit:${exitCode}`));
  const done = () => new Promise(resolve => {
    const listener = v.tasks.onDidEndTask(({execution}) => {
      listener.dispose();
      events.push(`end:${execution.task.name}:${v.tasks.taskExecutions.length}`);
      resolve();
    });
  });
  const custom = new v.CustomExecution(async definition => {
    const write = new v.EventEmitter(), close = new v.EventEmitter();
    return {onDidWrite:write.event, onDidClose:close.event,
      open() { write.fire(definition.type); close.fire(7); }, close() { close.fire(); }};
  });
  const task = new v.Task({type:'fixture'}, v.TaskScope.Workspace, 'demo', 'fixture', custom);
  const provider = v.tasks.registerTaskProvider('fixture', {provideTasks: () => [task]});
  const [fetched] = await v.tasks.fetchTasks({type:'fixture'});
  if (fetched?.execution !== custom) return v.window.showInformationMessage('missing callback');
  try { await v.tasks.executeTask(fetched); }
  catch (e) {
    if (e.message !== 'Trust this workspace before running a task') return v.window.showInformationMessage(e.message);
  }
  v.workspace.onDidGrantWorkspaceTrust(async () => {
    try {
      let ended = done();
      const previous = await v.tasks.executeTask(fetched);
      await ended;
      provider.dispose();
      try { await v.tasks.executeTask(fetched); }
      catch (e) { events.push(e.message); }
      const process = new v.Task({type:'fixture'}, v.TaskScope.Workspace, 'version', 'fixture', new v.ProcessExecution('node', ['--version']));
      ended = done();
      await v.tasks.executeTask(process);
      previous.terminate();
      await ended;
      v.window.showInformationMessage(events.join(','));
    } catch (e) { v.window.showInformationMessage(e.message); }
  });
  v.window.showInformationMessage('restricted');
};"#).unwrap();
        let (input, rx) = mpsc::sync_channel(16);
        let (events, out) = mpsc::sync_channel(128);
        let mut child = spawn(&root.join("cache"), root, &[("fixture.tasks".into(), ext, main)], rx, events).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let mut terminal = String::new();
        let mut active = None;
        let mut output = String::new();
        let mut pid = 0;
        let mut restricted = false;
        let result = loop {
            match out.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
                Ok(Event::Notification { message, .. }) if message == "restricted" => {
                    restricted = true;
                    input.send(json!({"type":"request_workspace_trust"})).unwrap();
                }
                Ok(Event::QuickPickRequest { request_id, .. }) if restricted && request_id.starts_with("workspace-trust-") => {
                    input.send(json!({"type":"quick_pick_response","request_id":request_id,"selected_index":1})).unwrap();
                }
                Ok(Event::TaskRun { id, root:folder, task }) if restricted && folder == root && active.is_none() => {
                    if task["name"] == "demo" && task["execution"]["customExecution"] == "customExecution" && terminal.is_empty() {
                        terminal = id.clone();
                    } else if task["name"] != "version" || task["execution"]["process"] != "node" || task["execution"]["args"] != json!(["--version"]) {
                        break "unexpected task request".into();
                    }
                    input.send(json!({"type":"task_status","stage":"approved","id":id})).unwrap();
                    active = Some(id);
                }
                Ok(Event::TaskStart { id }) if active.as_ref() == Some(&id) => {
                    if id == terminal {
                        input.send(json!({"type":"task_status","stage":"started","id":id})).unwrap();
                    } else {
                        let mut process = Command::new("node").arg("--version").current_dir(root).stdout(Stdio::null()).spawn().unwrap();
                        pid = process.id();
                        let code = process.wait().unwrap().code();
                        input.send(json!({"type":"task_status","stage":"started","id":id,"pid":pid})).unwrap();
                        input.send(json!({"type":"task_status","stage":"finished","id":id,"code":code})).unwrap();
                        active = None;
                    }
                }
                Ok(Event::TaskOutput { id, text }) if id == terminal => output.push_str(&text),
                Ok(Event::TaskComplete { id, code:Some(7) }) if id == terminal => active = None,
                Ok(Event::Notification { message, .. }) => break message,
                Ok(Event::TaskRun { .. } | Event::TaskStop { .. } | Event::TaskStart { .. } | Event::TaskComplete { .. }) => break "unexpected task event".into(),
                Ok(_) => continue,
                Err(error) => break error.to_string(),
            }
        };
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(result, format!("start:demo,end:demo:0,Unknown task or missing execution,start:version,pid:{pid},exit:0,end:version:0"));
        assert_eq!(output, "fixture");
        assert_ne!(pid, 0);
    }
}
