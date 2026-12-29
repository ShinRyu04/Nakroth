use super::*;
use crate::node_host::QuickPickItemData;

#[derive(Default)]
pub(super) struct Workbench {
    pub(super) defaults: Value,
    pub(super) file_settings: Value,
    pub(super) syntax_colors: Value,
    workspace_settings: Value,
    excludes: Option<globset::GlobSet>,
    watches: HashMap<String, PathBuf>,
    saves: HashMap<u32, Option<Value>>,
    dialogs: HashMap<String, (u32, bool)>,
    closing_tabs: HashMap<String, u32>,
    trees: HashMap<u32, (String, Option<String>)>,
    drags: HashMap<u32, TreeDrop>,
    pub(super) resolve_support: HashMap<u32, String>,
    resolutions: HashMap<u32, (String, String)>,
    file_providers: std::collections::HashSet<u64>,
    file_requests: HashMap<u32, (u64, u64)>,
    activating: HashMap<u32, String>,
    providers: HashMap<String, String>,
    grants: HashMap<AuthKey, AuthGrant>,
    cancelled_auth: std::collections::HashSet<u32>,
    auth: HashMap<u32, AuthRequest>,
    account_choices: HashMap<u32, (AuthRequest, Vec<Value>)>,
    pending: HashMap<u32, (u32, AuthRequest)>,
    provider_activation: HashMap<u32, u32>,
    progress: HashMap<u64, (String, f64, bool)>,
}

struct TreeDrop {
    source: String,
    view: String,
    target: Option<String>,
    handles: Vec<String>,
    operation: String,
    files: HashMap<String, Value>,
    dropping: bool,
}

#[derive(Hash, PartialEq, Eq)]
struct AuthKey {
    provider: String,
    caller: String,
    scopes: Vec<String>,
    server: String,
}

#[derive(Clone, PartialEq)]
struct AuthGrant {
    account: Value,
    session: String,
}

struct AuthRequest {
    key: AuthKey,
    grant: Option<AuthGrant>,
    revoked: std::collections::HashSet<String>,
    creating: bool,
    scopes: Value,
    options: Value,
    create: bool,
    accounts: bool,
}

impl Workbench {
    pub(super) fn cancel_request(&mut self, req: u32) {
        self.auth.remove(&req);
        self.account_choices.remove(&req);
        self.pending.retain(|seq, (id, _)| {
            if *id != req { return true; }
            self.cancelled_auth.insert(*seq);
            false
        });
        self.provider_activation.retain(|_, id| *id != req);
        self.saves.remove(&req);
        self.dialogs.retain(|_, (id, _)| *id != req);
        self.closing_tabs.retain(|_, id| *id != req);
    }

    pub(super) fn dropped_file(&self, view: &str, operation: &str, id: &str) -> Option<&Value> {
        self.drags.values().find(|drop| drop.view == view && drop.operation == operation && drop.dropping)?.files.get(id)
    }

    pub(super) fn invalidate_tree(&mut self, view: &str, parent: Option<&str>) {
        if parent.is_none() {
            self.activating.retain(|_, id| id.as_str() != view);
        }
        self.trees.retain(|_, (id, key)| id.as_str() != view || (parent.is_some() && key.as_deref() != parent));
    }

    pub(super) fn configure_watchers(&mut self, config: &Value) {
        self.workspace_settings = config["workspace"].clone();
        self.file_settings = json!({});
        let mut patterns = serde_json::Map::new();
        for source in ["defaults", "userLocal", "workspace"] {
            for key in ["encoding", "autoGuessEncoding", "candidateGuessEncodings"] {
                if let Some(value) = config[source]["contents"]["files"].get(key) {
                    self.file_settings[key] = value.clone();
                }
            }
            if let Some(values) = config[source]["contents"]["files"]["watcherExclude"].as_object()
            {
                patterns.extend(values.clone());
            }
        }
        let mut rules = globset::GlobSetBuilder::new();
        for (pattern, enabled) in patterns
            .into_iter()
            .filter(|(key, _)| !key.is_empty() && key.len() <= 512)
            .take(512)
        {
            if enabled != true {
                continue;
            }
            if let Ok(glob) = globset::GlobBuilder::new(&pattern)
                .literal_separator(true)
                .case_insensitive(cfg!(windows))
                .build()
            {
                rules.add(glob);
            }
        }
        self.excludes = rules.build().ok();
    }

    pub(super) fn notify_file(&self, root: &Path, path: &Path) -> bool {
        let Ok(relative) = path.strip_prefix(root) else {
            return false;
        };
        if relative
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return false;
        }
        if !self
            .excludes
            .as_ref()
            .is_some_and(|rules| rules.is_match(relative))
        {
            return true;
        }
        self.watches
            .values()
            .any(|base| path.parent() == Some(base.as_path()))
    }
}

impl Session {
    pub(super) fn refresh_configuration(&mut self, changed: Option<String>) -> Result<()> {
        let mut config = self.files.configuration(&Value::Null);
        config["defaults"] = self.workbench.defaults.clone();
        if changed.is_none() && self.workbench.workspace_settings == config["workspace"] {
            return Ok(());
        }
        let keys: Vec<Value> = if let Some(key) = changed {
            vec![Value::String(key)]
        } else {
            let mut keys = self.workbench.workspace_settings["keys"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            keys.extend(
                config["workspace"]["keys"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
            keys
        };
        self.workbench.configure_watchers(&config);
        self.request(
            "ExtHostConfiguration",
            "$acceptConfigurationChanged",
            vec![config, json!({"keys":keys,"overrides":[]})],
        )?;
        Ok(())
    }
    pub(super) fn wb_answer(&mut self, req: u32, value: Reply) -> Result<()> {
        self.send(rpc::encode(&Message::ReplyOk { req, value }))
    }

    pub(super) fn wb_error(&mut self, req: u32, message: &str) -> Result<()> {
        self.send(rpc::encode(&Message::ReplyErr {
            req,
            error: Some(json!({"$isError":true,"name":"Error","message":message,"stack":""})),
        }))
    }

    fn remove_provider(&mut self, provider: &str) -> Result<()> {
        self.workbench.providers.remove(provider);
        self.workbench.grants.retain(|key, _| key.provider != provider);
        let mut cancelled = Vec::new();
        self.workbench.auth.retain(|req, request| {
            if request.key.provider != provider { return true; }
            cancelled.push(*req);
            false
        });
        self.workbench.account_choices.retain(|req, (request, _)| {
            if request.key.provider != provider { return true; }
            cancelled.push(*req);
            false
        });
        self.workbench.pending.retain(|seq, (req, request)| {
            if request.key.provider != provider { return true; }
            self.workbench.cancelled_auth.insert(*seq);
            cancelled.push(*req);
            false
        });
        for req in cancelled {
            self.wb_error(req, "Authentication provider is no longer available")?;
        }
        Ok(())
    }

    fn prompt_auth(&mut self, req: u32, request: AuthRequest) -> Result<()> {
        let provider = &request.key.provider;
        let scopes = request.key.scopes.join(", ");
        let label = if request.create {
            "Allow account access and sign in if needed"
        } else {
            "Allow access to an existing session"
        };
        self.emit(Event::QuickPickRequest {
            request_id: format!("authentication-{req}"),
            title: format!("{} requests access to {provider}", request.key.caller),
            placeholder: format!("Requested permissions: {scopes}"),
            items: vec![
                QuickPickItemData {
                    index: 0, label: "Deny".into(), description: String::new(), detail: String::new(),
                },
                QuickPickItemData {
                    index: 1, label: label.into(), description: provider.clone(), detail: scopes,
                },
            ],
        });
        self.workbench.auth.insert(req, request);
        Ok(())
    }

    fn ask_provider(&mut self, req: u32, mut request: AuthRequest, create: bool) -> Result<()> {
        if !self.workbench.providers.contains_key(&request.key.provider) {
            return self.wb_error(req, "Authentication provider is no longer available");
        }
        request.creating = create;
        let mut options = request.options.clone();
        if let Some(grant) = &request.grant {
            options["account"] = grant.account.clone();
        }
        let next = self.request(
            "ExtHostAuthentication",
            if create {
                "$createSession"
            } else {
                "$getSessions"
            },
            vec![
                json!(request.key.provider),
                request.scopes.clone(),
                options,
            ],
        )?;
        self.workbench.pending.insert(next, (req, request));
        Ok(())
    }

    fn tree_children(&mut self, view: String, parent: Option<String>) -> Result<()> {
        self.workbench.invalidate_tree(&view, parent.as_deref());
        if !self.registry.trees.contains_key(&view) {
            self.emit(Event::Tree {
                view,
                parent,
                data: json!({"error":"No provider registered for this view"}),
            });
            return Ok(());
        }
        if parent.is_none() {
            self.cancel_tree_drags(&view)?;
            self.cancel_tree_resolutions(&view)?;
            self.request(
                "ExtHostTreeViews",
                "$setVisible",
                vec![json!(view), json!(true)],
            )?;
        }
        let child = parent
            .as_ref()
            .map_or(Value::Null, |handle| json!([handle]));
        let seq = self.request("ExtHostTreeViews", "$getChildren", vec![json!(view), child])?;
        self.workbench.trees.insert(seq, (view, parent));
        Ok(())
    }

    pub(super) fn cancel_tree_resolutions(&mut self, view: &str) -> Result<()> {
        let pending: Vec<_> = self.workbench.resolutions.iter()
            .filter_map(|(&seq, (id, _))| (id == view).then_some(seq)).collect();
        for req in pending {
            self.workbench.resolutions.remove(&req);
            self.send(rpc::encode(&Message::Cancel { req }))?;
        }
        Ok(())
    }

    pub(super) fn cancel_tree_drags(&mut self, view: &str) -> Result<()> {
        let ids: Vec<_> = self.workbench.drags.iter().filter_map(|(&seq, drop)|
            (drop.source == view || drop.view == view).then_some(seq)).collect();
        for req in ids {
            if let Some(drop) = self.workbench.drags.remove(&req) {
                self.send(rpc::encode(&Message::Cancel { req }))?;
                self.request("ExtHostTreeViews", "$releaseDragOperation", vec![json!(drop.operation)])?;
            }
        }
        Ok(())
    }

    fn finish_tree_drag(&mut self, mut drop: TreeDrop, data: &Value) -> Result<()> {
        let Some(destination) = self.registry.trees.get(&drop.view) else {
            self.request("ExtHostTreeViews", "$releaseDragOperation", vec![json!(drop.operation)])?;
            return Ok(());
        };
        let accepts = |mime: &str| destination["options"]["dropMimeTypes"].as_array().into_iter().flatten()
            .filter_map(Value::as_str).any(|entry| entry == "*/*" || entry.eq_ignore_ascii_case(mime)
                || entry.strip_suffix("/*").is_some_and(|prefix| mime.split_once('/').is_some_and(|(kind, _)| kind.eq_ignore_ascii_case(prefix))));
        let mut items: Vec<_> = data["items"].as_array().into_iter().flatten().filter(|item|
            item[0].as_str().is_some_and(&accepts) && item[1]["fileData"].is_null()
            && item[1]["asString"].as_str().is_some_and(|s| s.len() <= 1024*1024)).take(64).cloned().collect();
        let mime = format!("application/vnd.code.tree.{}", drop.source.to_lowercase());
        if drop.source.is_empty() {
            let mut resources = Vec::new();
            for file in data["files"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                let path = Path::new(file);
                let Some(name) = path.file_name() else { continue };
                let resource = uri(path);
                if accepts("files") {
                    let id = uuid::Uuid::new_v4().to_string();
                    items.push(json!(["files",{"id":id,"asString":"","fileData":{"id":id,"name":name.to_string_lossy(),"uri":resource}}]));
                    drop.files.insert(id, resource.clone());
                }
                resources.push(resource);
            }
            if !resources.is_empty() && accepts("text/uri-list") {
                items.push(json!(["text/uri-list",{"id":drop.operation,"uriListData":resources}]));
            }
        } else if accepts(&mime) && !items.iter().any(|item| item[0] == mime) {
            let value = json!({"id":drop.source,"itemHandles":drop.handles}).to_string();
            items.push(json!([mime,{"id":drop.operation,"asString":value}]));
        }
        if !items.is_empty() {
            let seq = self.request("ExtHostTreeViews", "$handleDrop", vec![json!(drop.view),json!(drop.operation),
                json!({"items":items,"operationUuid":drop.operation}),json!(drop.target)])?;
            drop.dropping = true;
            self.workbench.drags.insert(seq, drop);
        } else if !drop.source.is_empty() {
            self.request("ExtHostTreeViews", "$releaseDragOperation", vec![json!(drop.operation)])?;
        }
        Ok(())
    }

    fn cancel_file_request(&mut self, handle: u64) -> Result<()> {
        let pending = self.workbench.file_requests.iter().find_map(|(req, (provider, _))| (*provider == handle).then_some(*req));
        if let Some(req) = pending {
            self.workbench.file_requests.remove(&req);
            self.send(rpc::encode(&Message::Cancel { req }))?;
        }
        Ok(())
    }

    pub(super) fn file_provider_event(&mut self, handle: u64, method: &str, value: &Value) -> Result<()> {
        self.cancel_file_request(handle)?;
        let action = match method {
            "$registerDecorationProvider" if self.workbench.file_providers.len() < 128 => {
                self.workbench.file_providers.insert(handle);
                "register"
            }
            "$unregisterDecorationProvider" => { self.workbench.file_providers.remove(&handle); "remove" }
            "$onDidChange" if self.workbench.file_providers.contains(&handle) => "invalidate",
            _ => return Ok(()),
        };
        let paths = value.as_array().filter(|a| a.len() <= 2048)
            .map(|a| a.iter().filter_map(editor::file_path).collect::<Vec<_>>());
        self.emit(Event::FileDecoration { handle, action: action.into(), sequence: 0, data: json!(paths) });
        Ok(())
    }

    pub(super) fn workbench_input(&mut self, msg: &Value) -> Result<bool> {
        match msg["type"].as_str() {
            Some("theme") => {
                if msg["syntax"].is_array() && self.workbench.syntax_colors != msg["syntax"] {
                    self.workbench.syntax_colors = msg["syntax"].clone();
                    self.request("ExtHostLanguages", "$acceptSyntaxHighlightingThemeChanged", vec![])?;
                }
                self.request(
                    "ExtHostTheming",
                    "$onColorThemeChange",
                    vec![json!(if msg["light"] == true {
                        "light"
                    } else {
                        "dark"
                    })],
                )?;
            }
            Some("file_decorations") => {
                let Some(handle) = msg["handle"].as_u64() else { return Ok(true) };
                if !self.workbench.file_providers.contains(&handle) { return Ok(true); }
                self.cancel_file_request(handle)?;
                let requests: Vec<_> = msg["paths"].as_array().into_iter().flatten().take(128).enumerate()
                    .filter_map(|(id, p)| Some(json!({"id":id, "uri":uri(Path::new(p.as_str()?))}))).collect();
                let req = self.request("ExtHostDecorations", "$provideDecorations", vec![json!(handle), Value::Array(requests)])?;
                self.workbench.file_requests.insert(req, (handle, msg["sequence"].as_u64().unwrap_or_default()));
            }
            Some("tree") => {
                let view = msg["view"].as_str().unwrap_or_default().to_owned();
                let handle = msg["handle"].as_str().map(str::to_owned);
                match msg["action"].as_str().unwrap_or("") {
                    "open" if !self.registry.trees.contains_key(&view) => {
                        self.workbench.invalidate_tree(&view, None);
                        let seq = self.request(
                            "ExtHostExtensionService",
                            "$activateByEvent",
                            vec![json!(format!("onView:{view}")), json!(0)],
                        )?;
                        self.workbench.activating.insert(seq, view);
                    }
                    "open" => self.tree_children(view, None)?,
                    "hide" => {
                        self.cancel_tree_resolutions(&view)?;
                        self.cancel_tree_drags(&view)?;
                        self.workbench.invalidate_tree(&view, None);
                        if !self.registry.trees.contains_key(&view) { return Ok(true); }
                        self.request(
                            "ExtHostTreeViews",
                            "$setVisible",
                            vec![json!(view), json!(false)],
                        )?;
                    }
                    "cancelResolve" => {
                        let Some(handle) = handle else { return Ok(true) };
                        let request = self.workbench.resolutions.iter().find_map(|(&seq, (id, key))|
                            (id == &view && key == &handle).then_some(seq));
                        if let Some(req) = request {
                            self.workbench.resolutions.remove(&req);
                            self.send(rpc::encode(&Message::Cancel { req }))?;
                        }
                    }
                    "resolve" => {
                        let Some(handle) = handle else { return Ok(true) };
                        if !self.registry.trees.contains_key(&view) { return Ok(true); }
                        if self.workbench.resolutions.len() >= 64 {
                            self.emit(Event::Tree { view, parent:Some(handle), data:json!({"event":"$resolveFailed"}) });
                        } else {
                            let seq = self.request("ExtHostTreeViews", "$resolve", vec![json!(view),json!(handle)])?;
                            self.workbench.resolutions.insert(seq, (view,handle));
                        }
                    }
                    "expand" | "collapse" => {
                        let expand = msg["action"] == "expand";
                        self.request(
                            "ExtHostTreeViews",
                            "$setExpanded",
                            vec![json!(view), json!(handle), json!(expand)],
                        )?;
                        if expand {
                            self.tree_children(view, handle)?;
                        } else {
                            self.workbench.invalidate_tree(&view, handle.as_deref());
                        }
                    }
                    "drop" => {
                        let source = msg["source"].as_str().unwrap_or_default().to_owned();
                        let files = msg["files"].is_array();
                        if self.workbench.drags.len() >= 8 || (!files && !self.registry.trees.contains_key(&source))
                            || !self.registry.trees.get(&view).is_some_and(|v| v["options"]["hasHandleDrop"] == true) { return Ok(true); }
                        let handles: Vec<_> = msg["handles"].as_array().into_iter().flatten().filter_map(Value::as_str)
                            .map(str::to_owned).collect();
                        let operation = uuid::Uuid::new_v4().to_string();
                        let drop = TreeDrop { source, view, target:handle, handles, operation, files:HashMap::new(), dropping:false };
                        if files {
                            self.finish_tree_drag(drop, msg)?;
                        } else if !drop.handles.is_empty() {
                            let seq = self.request("ExtHostTreeViews", "$handleDrag", vec![json!(drop.source),json!(drop.handles),json!(drop.operation)])?;
                            self.workbench.drags.insert(seq, drop);
                        }
                    }
                    "check" | "uncheck" if handle.is_some() => {
                        self.request("ExtHostTreeViews", "$changeCheckboxState", vec![json!(view),
                            json!([{"treeItemHandle":handle,"newState":msg["action"] == "check"}])])?;
                    }
                    "select" => {
                        let Some(tree) = self.registry.trees.get(&view) else { return Ok(true) };
                        let many = tree["options"]["canSelectMany"] == true;
                        let selected = match msg["handles"].as_array() {
                            Some(handles) => handles.iter().filter_map(Value::as_str).take(if many { usize::MAX } else { 1 }).collect::<Vec<_>>(),
                            None => handle.as_deref().into_iter().collect(),
                        };
                        self.request("ExtHostTreeViews", "$setSelectionAndFocus", vec![json!(view),json!(selected),json!(handle)])?;
                    }
                    _ => {}
                }
            }
            Some("task_status") => self.task_status(msg)?,
            Some("request_workspace_trust") => { self.prompt_for_trust(None)?; }
            Some("quick_pick_response") => {
                if self.trust_response(msg)? { return Ok(true); }
                if let Some(req) = msg["request_id"].as_str()
                    .and_then(|id| id.strip_prefix("account-"))
                    .and_then(|id| id.parse::<u32>().ok())
                {
                    if let Some((mut request, choices)) = self.workbench.account_choices.remove(&req) {
                        let selected = msg["selected_index"].as_u64()
                            .and_then(|i| usize::try_from(i).ok())
                            .and_then(|i| i.checked_sub(1))
                            .and_then(|i| choices.get(i));
                        if let Some(account) = selected {
                            request.options["account"] = account.clone();
                            request.create = false;
                            self.ask_provider(req, request, false)?;
                        } else {
                            self.wb_answer(req, Reply::Empty)?;
                        }
                    }
                    return Ok(true);
                }
                let Some(req) = msg["request_id"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("authentication-"))
                    .and_then(|s| s.parse::<u32>().ok())
                else {
                    return Ok(false);
                };
                if let Some(request) = self.workbench.auth.remove(&req) {
                    if msg["selected_index"].as_u64() == Some(1) {
                        let force = interactive(&request.options["forceNewSession"]);
                        self.ask_provider(req, request, force)?;
                    } else {
                        self.wb_answer(req, Reply::Empty)?;
                    }
                }
            }
            Some("tab_operations") => {
                if let Some(groups) = msg.get("groups").filter(|value| value.is_array()) {
                    self.request("ExtHostEditorTabs", "$acceptEditorTabModel", vec![groups.clone()])?;
                }
                for operation in msg["operations"].as_array().into_iter().flatten() {
                    self.request("ExtHostEditorTabs", "$acceptTabOperation", vec![operation.clone()])?;
                }
            }
            Some("tab_close_response") => {
                if let Some(req) = self.workbench.closing_tabs.remove(msg["request_id"].as_str().unwrap_or_default()) {
                    self.wb_answer(req, Reply::Json(json!(msg["ok"] == true)))?;
                }
            }
            Some("dialog_response") => {
                let id = msg["request_id"].as_str().unwrap_or_default();
                if let Some((req, save)) = self.workbench.dialogs.remove(id) {
                    let mut selected = msg["paths"].as_array().into_iter().flatten().filter_map(Value::as_str)
                        .map(Path::new).filter(|p| p.is_absolute()).map(uri);
                    let reply = match selected.next() {
                        None => Reply::Empty,
                        Some(path) if save => Reply::Json(path),
                        Some(path) => Reply::Json(Value::Array(std::iter::once(path).chain(selected).collect())),
                    };
                    self.wb_answer(req, reply)?;
                }
            }
            Some("save_result") => {
                let Some(req) = msg["request_id"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                else {
                    return Ok(true);
                };
                if let Some(resource) = self.workbench.saves.remove(&req) {
                    let ok = msg["ok"] == true;
                    let reply = match resource {
                        Some(uri) if ok => Reply::Json(uri),
                        Some(_) => Reply::Empty,
                        None => Reply::Json(json!(ok)),
                    };
                    self.wb_answer(req, reply)?;
                }
            }
            Some("cancel_progress") => {
                let Some(handle)=msg["handle"].as_u64() else {return Ok(true)};
                if let Some((title,_,cancel))=self.workbench.progress.get_mut(&handle) {
                    if !*cancel {return Ok(true);}
                    *cancel=false;
                    let text=format!("Cancelling {title}…");
                    self.request("ExtHostProgress","$acceptProgressCanceled",vec![json!(handle)])?;
                    self.emit(Event::Progress{handle,text,cancellable:false});
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn workbench_reply(&mut self, seq: u32, data: &Value, failed: bool) -> Result<bool> {
        if let Some(view) = self.workbench.resolve_support.remove(&seq) {
            if !failed && data == true && self.registry.trees.contains_key(&view) {
                self.emit(Event::Tree { view, parent:None, data:json!({"event":"$canResolve"}) });
            }
        } else if let Some((view, handle)) = self.workbench.resolutions.remove(&seq) {
            let result = if !failed && data["handle"] == handle {
                json!({"event":"$resolved","payload":data})
            } else { json!({"event":"$resolveFailed"}) };
            self.emit(Event::Tree { view, parent:Some(handle), data:result });
        } else if let Some(drop) = self.workbench.drags.remove(&seq) {
            if !failed && !drop.dropping { self.finish_tree_drag(drop, data)?; }
            else if !drop.source.is_empty() { self.request("ExtHostTreeViews", "$releaseDragOperation", vec![json!(drop.operation)])?; }
        } else if let Some((handle, sequence)) = self.workbench.file_requests.remove(&seq) {
            self.emit(Event::FileDecoration { handle, action: "result".into(), sequence, data: data.clone() });
        } else if let Some(view) = self.workbench.activating.remove(&seq) {
            self.tree_children(view, None)?;
        } else if let Some((view, parent)) = self.workbench.trees.remove(&seq) {
            let group = &data[0];
            let data = if failed || group.get("message").is_some() {
                json!({"error":"Could not load items from extension"})
            } else {
                Value::Array(
                    group
                        .as_array()
                        .into_iter()
                        .flatten()
                        .skip(1)
                        .cloned()
                        .collect(),
                )
            };
            self.emit(Event::Tree { view, parent, data });
        } else if let Some(req) = self.workbench.provider_activation.remove(&seq) {
            self.wb_answer(req, Reply::Empty)?;
        } else if self.workbench.cancelled_auth.remove(&seq) {
            return Ok(true);
        } else if let Some((req, mut request)) = self.workbench.pending.remove(&seq) {
            if failed || !self.workbench.providers.contains_key(&request.key.provider)
                || (request.creating && !data.is_object()) || (!request.creating && !data.is_array())
            {
                self.wb_error(
                    req,
                    "Authentication provider could not complete this request",
                )?;
            } else if request.accounts {
                let mut ids = std::collections::HashSet::new();
                let accounts = data
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| {
                        let a = s.get("account")?;
                        (valid_account(a) && ids.insert(a["id"].as_str()?))
                            .then(|| json!({"id":a["id"],"label":a["label"]}))
                    })
                    .collect();
                self.wb_answer(req, Reply::Json(Value::Array(accounts)))?;
            } else if let Some(grant) = request.grant.take() {
                if self.workbench.grants.get(&request.key) != Some(&grant) {
                    self.wb_answer(req, Reply::Empty)?;
                } else if let Some(session) = data.as_array().into_iter().flatten().find(|session| {
                    session["id"] == grant.session && session["account"]["id"] == grant.account["id"]
                        && session_matches(session, &request)
                }) {
                    self.wb_answer(req, Reply::Json(session.clone()))?;
                } else {
                    self.workbench.grants.remove(&request.key);
                    if request.options["silent"] == true {
                        self.wb_answer(req, Reply::Empty)?;
                    } else {
                        self.prompt_auth(req, request)?;
                    }
                }
            } else {
                let mut ids = std::collections::HashSet::new();
                let matches: Vec<_> = data.as_array().into_iter().flatten()
                    .chain(data.as_object().map(|_| data))
                    .filter(|session| session_matches(session, &request))
                    .filter(|session| ids.insert(session["account"]["id"].as_str().unwrap_or_default().to_owned()))
                    .collect();
                if matches.len() > 1 {
                    let mut items = vec![QuickPickItemData {
                        index: 0, label: "Cancel".into(), description: String::new(), detail: String::new(),
                    }];
                    let mut choices = Vec::new();
                    for session in matches {
                        let account = &session["account"];
                        let id = account["id"].as_str().unwrap_or_default();
                        let label = account["label"].as_str().unwrap_or(id);
                        items.push(QuickPickItemData {
                            index: items.len(), label: label.into(), description: id.into(), detail: String::new(),
                        });
                        choices.push(json!({"id":id,"label":label}));
                    }
                    let title = format!("Choose a {} account", request.key.provider);
                    self.workbench.account_choices.insert(req, (request, choices));
                    self.emit(Event::QuickPickRequest {
                        request_id: format!("account-{req}"), title,
                        placeholder: "Select the account to share with the extension".into(), items,
                    });
                } else if let Some(session) = matches.into_iter().next() {
                    let account = &session["account"];
                    self.workbench.grants.insert(request.key, AuthGrant {
                        account: json!({"id":account["id"],"label":account["label"]}),
                        session: session["id"].as_str().unwrap_or_default().to_owned(),
                    });
                    self.wb_answer(req, Reply::Json(session.clone()))?;
                } else if request.create && request.revoked.is_empty() && data.is_array() {
                    request.create = false;
                    self.ask_provider(req, request, true)?;
                } else {
                    self.wb_answer(req, Reply::Empty)?;
                }
            }
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    pub(super) fn workbench_request(
        &mut self,
        req: u32,
        proxy: &str,
        method: &str,
        args: &[Value],
    ) -> Result<bool> {
        let arg = |i: usize| args.get(i).unwrap_or(&Value::Null);
        let text = |i| arg(i).as_str().unwrap_or_default().to_owned();
        match (proxy, method) {
            ("MainThreadWorkspace", "$requestWorkspaceTrust" | "$isResourceTrusted" | "$requestResourceTrust") => {
                return self.trust_request(req, method, args);
            }
            ("MainThreadEditorTabs", "$closeTab" | "$closeGroup") => {
                let request = uuid::Uuid::new_v4().to_string();
                self.workbench.closing_tabs.insert(request.clone(), req);
                self.emit(Event::CloseTabs { request, group: method == "$closeGroup", ids: arg(0).clone() });
                return Ok(true);
            }
            ("MainThreadDialogs", "$showOpenDialog" | "$showSaveDialog") => {
                let save = method == "$showSaveDialog";
                let request = uuid::Uuid::new_v4().to_string();
                let mut options = if arg(0).is_object() { arg(0).clone() } else { json!({}) };
                options["defaultPath"] = json!(editor::file_path(&arg(0)["defaultUri"]));
                self.workbench.dialogs.insert(request.clone(), (req, save));
                self.emit(Event::FileDialog { request, save, options });
                return Ok(true);
            }
            ("MainThreadFileSystemEventService", "$watch") => {
                if let Some(base) = editor::file_path(arg(2)).map(PathBuf::from) {
                    if base.starts_with(self.files.root())
                        && arg(3)["recursive"] == false
                        && self.workbench.watches.len() < 4096
                    {
                        self.workbench.watches.insert(arg(1).to_string(), base);
                    }
                }
            }
            ("MainThreadFileSystemEventService", "$unwatch") => {
                self.workbench.watches.remove(&arg(0).to_string());
            }
            ("MainThreadDocuments", "$trySaveDocument")
            | ("MainThreadWorkspace", "$save" | "$saveAll") => {
                let all = method == "$saveAll";
                let path = if all { None } else { editor::file_path(arg(0)) };
                if (!all && path.is_none()) || arg(1)["saveAs"] == true {
                    self.wb_answer(
                        req,
                        if method == "$save" {
                            Reply::Empty
                        } else {
                            Reply::Json(json!(false))
                        },
                    )?;
                } else {
                    self.workbench
                        .saves
                        .insert(req, (method == "$save").then(|| arg(0).clone()));
                    self.emit(Event::SaveDocuments { req, path });
                }
                return Ok(true);
            }
            (
                "MainThreadConfiguration",
                "$updateConfigurationOption" | "$removeConfigurationOption",
            ) => {
                let set = method == "$updateConfigurationOption";
                let key = text(1);
                if arg(if set { 4 } else { 3 }) == true
                    || self
                        .files
                        .change_preference(arg(0), &key, set.then(|| arg(2)))
                        .is_err()
                {
                    self.wb_error(req, "Could not save the extension setting for this scope")?;
                    return Ok(true);
                }
                self.refresh_configuration(Some(key))?;
            }
            #[cfg(windows)]
            ("MainThreadSecretState", _) => {
                let id = text(0);
                let key = text(1);
                match self.files.secret(method, &id, &key, arg(2)) {
                    Ok(reply) => {
                        if matches!(method, "$setPassword" | "$deletePassword") {
                            self.request(
                                "ExtHostSecretState",
                                "$onDidChangePassword",
                                vec![json!({"extensionId":id,"key":key})],
                            )?;
                        }
                        self.wb_answer(req, reply)?;
                    }
                    Err(_) => self.wb_error(req, "Extension secret storage unavailable")?,
                }
                return Ok(true);
            }
            #[cfg(not(windows))]
            ("MainThreadSecretState", _) => {
                self.wb_error(
                    req,
                    "Secret storage requires the Windows credential provider",
                )?;
                return Ok(true);
            }
            ("MainThreadAuthentication", "$registerAuthenticationProvider") => {
                let id = arg(0)["id"].as_str().unwrap_or_default();
                if id.trim().is_empty() || self.workbench.providers.contains_key(id) {
                    self.wb_error(req, "Missing or duplicate authentication provider")?;
                    return Ok(true);
                }
                self.workbench
                    .providers
                    .insert(id.into(), arg(0)["label"].as_str().unwrap_or(id).into());
            }
            ("MainThreadAuthentication", "$unregisterAuthenticationProvider") => {
                self.remove_provider(&text(0))?;
            }
            ("MainThreadAuthentication", "$sendDidChangeSessions") => {
                let provider = text(0);
                if let Some(label) = self.workbench.providers.get(&provider).cloned() {
                    if let Some(removed) = arg(1)["removed"].as_array() {
                        let wb = &mut self.workbench;
                        let requests = wb.auth.values_mut()
                            .chain(wb.account_choices.values_mut().map(|(request, _)| request))
                            .chain(wb.pending.values_mut().map(|(_, request)| request));
                        for request in requests.filter(|request| request.key.provider == provider) {
                            request.revoked.extend(removed.iter().filter_map(|s| s["id"].as_str()).map(str::to_owned));
                        }
                        self.workbench.grants.retain(|key, grant| {
                            key.provider != provider || !removed.iter().any(|s| s["id"] == grant.session)
                        });
                    }
                    self.request(
                        "ExtHostAuthentication",
                        "$onDidChangeAuthenticationSessions",
                        vec![arg(0).clone(), json!(label), rpc::undefined()],
                    )?;
                }
            }
            ("MainThreadAuthentication", "$ensureProvider")
                if !self.workbench.providers.contains_key(&text(0)) =>
            {
                let seq = self.request(
                    "ExtHostExtensionService",
                    "$activateByEvent",
                    vec![
                        json!(format!("onAuthenticationRequest:{}", text(0))),
                        json!(0),
                    ],
                )?;
                self.workbench.provider_activation.insert(seq, req);
                return Ok(true);
            }
            ("MainThreadAuthentication", "$getSession" | "$getAccounts") => {
                let provider = text(0);
                let accounts = method == "$getAccounts";
                let options = if accounts || !arg(4).is_object() { json!({}) } else { arg(4).clone() };
                let force = interactive(&options["forceNewSession"]);
                let create = force || interactive(&options["createIfNone"]);
                if (force && interactive(&options["createIfNone"])) || (create && options["silent"] == true) {
                    self.wb_error(req, "Conflicting authentication options")?;
                    return Ok(true);
                }
                let scopes = auth_scopes(arg(1));
                if !self.workbench.providers.contains_key(&provider)
                    || (!accounts && (!auth_text(arg(2)) || scopes.is_none()
                        || (!options["account"].is_null() && !valid_account(&options["account"]))))
                {
                    if create {
                        self.wb_error(req, "No compatible authentication provider is available")?;
                    } else {
                        self.wb_answer(req, if accounts { Reply::Json(json!([])) } else { Reply::Empty })?;
                    }
                    return Ok(true);
                }
                let key = AuthKey {
                    provider, caller: text(2), scopes: scopes.unwrap_or_default(),
                    server: options["authorizationServer"].to_string(),
                };
                if options["clearSessionPreference"] == true {
                    self.workbench.grants.remove(&key);
                }
                let grant = self.workbench.grants.get(&key).filter(|grant| {
                    !force && (options["account"].is_null() || options["account"]["id"] == grant.account["id"])
                }).cloned();
                let request = AuthRequest {
                    key, grant, creating: false, revoked: Default::default(),
                    scopes: if accounts { rpc::undefined() } else { arg(1).clone() },
                    options, create, accounts,
                };
                if accounts || request.grant.is_some() {
                    self.ask_provider(req, request, false)?;
                } else if request.options["silent"] == true {
                    self.wb_answer(req, Reply::Empty)?;
                } else {
                    self.prompt_auth(req, request)?;
                }
                return Ok(true);
            }
            ("MainThreadProgress", "$startProgress" | "$progressReport" | "$progressEnd") => {
                let handle = arg(0).as_u64().unwrap_or_default();
                if method == "$startProgress" {
                    self.workbench.progress.insert(
                        handle,
                        (
                            arg(1)["title"].as_str().unwrap_or("Extension").to_string(),
                            0.,
                            arg(1)["cancellable"] == true,
                        ),
                    );
                }
                if method == "$progressEnd" {
                    self.workbench.progress.remove(&handle);
                }
                let (text, cancellable) = if let Some((title, n, cancel)) =
                    self.workbench.progress.get_mut(&handle)
                {
                    *n = (*n + arg(1)["increment"].as_f64().unwrap_or_default()).clamp(0., 100.);
                    let msg = arg(1)["message"].as_str().unwrap_or_default();
                    let progress = if *n > 0. {
                        format!(" {n:.0}%")
                    } else {
                        String::new()
                    };
                    (
                        format!("{title}{progress} {msg}").trim().to_owned(),
                        *cancel,
                    )
                } else {
                    (String::new(), false)
                };
                self.emit(Event::Progress {
                    handle,
                    text,
                    cancellable,
                });
            }
            _ => return Ok(false),
        }
        self.wb_answer(req, Reply::Empty)?;
        Ok(true)
    }
}

#[test]
fn watcher_filters_update_without_restarting_or_leaking_outside_the_project() {
    let mut host = Workbench::default();
    let root = Path::new("project");
    let file = root.join("logs/out.txt");
    let mut settings =
        json!({"workspace":{"contents":{"files":{"watcherExclude":{"logs/**":true}}}}});
    host.configure_watchers(&settings);
    assert!(!host.notify_file(root, &file));
    host.watches.insert("one".into(), root.join("logs"));
    assert!(host.notify_file(root, &file));
    host.watches.clear();
    settings["workspace"]["contents"]["files"]["watcherExclude"]["logs/**"] = json!(false);
    host.configure_watchers(&settings);
    assert!(host.notify_file(root, &file));
    assert!(!host.notify_file(root, &root.join("../outside")));
}

fn interactive(v: &Value) -> bool {
    v == true || v.is_object()
}

fn auth_text(v: &Value) -> bool {
    v.as_str().is_some_and(|s| !s.trim().is_empty())
}

fn auth_scopes(v: &Value) -> Option<Vec<String>> {
    let scopes = v.as_array()?;
    if !scopes.iter().all(auth_text) { return None; }
    let mut values: Vec<_> = scopes.iter().filter_map(Value::as_str).map(str::to_owned).collect();
    values.sort_unstable();
    values.dedup();
    Some(values)
}

fn valid_account(v: &Value) -> bool {
    auth_text(&v["id"]) && auth_text(&v["label"])
}

fn session_matches(session: &Value, request: &AuthRequest) -> bool {
    auth_text(&session["accessToken"]) && auth_text(&session["id"])
        && !request.revoked.contains(session["id"].as_str().unwrap_or_default())
        && valid_account(&session["account"])
        && request.options["account"]["id"].as_str().is_none_or(|id| session["account"]["id"] == id)
        && auth_scopes(&session["scopes"]).as_ref() == Some(&request.key.scopes)
}
