// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/workbench/webview_panels.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
use super::*;
use crate::node_host::QuickPickItemData;

#[derive(Default)]
pub(super) struct Views {
    titles: HashMap<String, String>,
    providers: HashMap<String, String>,
    instances: HashMap<String, String>,
    awaiting: HashMap<u32, (String, String)>,
    resolving: HashMap<u32, String>,
    picks: HashMap<u64, (u32, Value)>,
    prompts: HashMap<u32, bool>,
    participant_prompts: HashMap<u32, bool>,
}

/// Marks binary data in a panel message. The panel script in `webview_host` packs and unpacks the same shape.
const PANEL_BUFFER: &str = "$$nakroth_buffer$$";
const VSCODE_BUFFER: &str = "$$vscode_array_buffer_reference$$";

/// VS Code sends typed arrays as references into separate RPC buffers, see `serializeWebviewMessage`.
fn embed_buffers(value: &mut Value, buffers: &[&[u8]]) {
    use base64::Engine;
    if value[VSCODE_BUFFER] == true {
        let bytes = value["index"].as_u64().and_then(|i| buffers.get(i as usize)).copied().unwrap_or_default();
        let view = &value["view"];
        let start = view["byteOffset"].as_u64().unwrap_or_default() as usize;
        let length = view["byteLength"].as_u64().map_or(bytes.len(), |n| n as usize);
        let slice = bytes.get(start..start.saturating_add(length)).unwrap_or_default();
        let kind = view["type"].as_u64().unwrap_or_default();
        *value = json!({PANEL_BUFFER: base64::engine::general_purpose::STANDARD.encode(slice), "type": kind});
        return;
    }
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| embed_buffers(item, buffers)),
        Value::Object(map) => map.values_mut().for_each(|item| embed_buffers(item, buffers)),
        _ => {}
    }
}

/// The reverse of `embed_buffers`: returns the buffers as RPC values and leaves references in the message.
fn extract_buffers(value: &mut Value, buffers: &mut Vec<Value>) {
    if value[PANEL_BUFFER].is_string() {
        use base64::Engine;
        let encoded = value[PANEL_BUFFER].take();
        let length = encoded.as_str().and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok()).map_or(0, |b| b.len());
        let mut reference = json!({VSCODE_BUFFER: true, "index": buffers.len()});
        if let Some(kind) = value["type"].as_u64().filter(|&kind| kind != 0) {
            reference["view"] = json!({"type": kind, "byteLength": length, "byteOffset": 0});
        }
        *value = reference;
        buffers.push(json!({rpc::VSBUFFER_KEY: encoded}));
        return;
    }
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| extract_buffers(item, buffers)),
        Value::Object(map) => map.values_mut().for_each(|item| extract_buffers(item, buffers)),
        _ => {}
    }
}

fn string(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}
pub(super) fn rewrite_webview_resources(html: &str) -> String {
    use std::sync::LazyLock;
    static LOCAL: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(
        r#"(?i)https://file(?:%2b|\+)\.vscode-resource\.vscode-cdn\.net/([^\s"'<>\x60)\x5c?#]+)"#
    ).expect("static webview URI expression"));
    LOCAL.replace_all(html, |captures: &regex::Captures<'_>| {
        let path = crate::webview_host::percent_decode(&captures[1].replace('+', "%2B"));
        let mut path = path.trim_start_matches('/').to_owned();
        if path.as_bytes().get(1) == Some(&b':') && path.as_bytes()[0].is_ascii_alphabetic() {
            path[..1].make_ascii_uppercase();
        }
        let encoded = path.split('/').map(crate::webview_host::percent_encode_path).collect::<Vec<_>>().join("/");
        format!("./__nakroth_asset/{encoded}")
    }).into_owned()
}

fn rewrite_message_assets(value: &mut Value) {
    match value {
        Value::String(url) if url.starts_with("https://") && url.contains(".vscode-resource.vscode-cdn.net/") => {
            *url = rewrite_webview_resources(url);
        }
        Value::Array(items) => items.iter_mut().for_each(rewrite_message_assets),
        Value::Object(obj) => obj.values_mut().for_each(rewrite_message_assets),
        _ => {}
    }
}

fn owner(v: &Value) -> String {
    v["id"]["value"]
        .as_str()
        .or_else(|| v["id"].as_str())
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn participant_edits_wait_for_an_explicit_choice() {
        let mut views = Views::default();
        let (tx, rx) = mpsc::sync_channel(1);
        for needs_preview in [false, true] {
            let req = 40 + u32::from(needs_preview);
            assert!(views.hold(req, "MainThreadFileSystemEventService", "$confirmParticipantEdits",
                &[json!(2), json!(["sample.refactor"]), json!(needs_preview)], &tx));
            let Event::QuickPickRequest { request_id, items, title, .. } = rx.try_recv().unwrap() else { panic!("missing consent prompt") };
            assert_eq!(request_id, req.to_string());
            assert!(title.contains("sample.refactor"));
            assert_eq!(items[0].label, "Skip Changes");
            assert_eq!(items.len(), if needs_preview { 2 } else { 3 });
            for choice in [None, Some(0), Some(3)] {
                assert_eq!(participant_answer(needs_preview, choice), Value::Null);
            }
            assert_eq!(participant_answer(needs_preview, Some(1)), true);
            assert_eq!(participant_answer(needs_preview, Some(2)), if needs_preview { Value::Null } else { json!(false) });
            assert!(views.cancel_prompt(req));
            assert!(!views.cancel_prompt(req));
        }
    }

    #[test]
    fn dynamic_assets_resolve_in_nested_messages() {
        let mut payload = json!({"message":{"response":{"icons":[{"dark":"https://file+.vscode-resource.vscode-cdn.net/c%3A/app/icons/a.svg"}]}},"text":"https://example.org"});
        rewrite_message_assets(&mut payload);
        assert_eq!(payload["message"]["response"]["icons"][0]["dark"],"./__nakroth_asset/C%3A/app/icons/a.svg");
        assert_eq!(payload["text"],"https://example.org");
    }
}

// RSCode main_thread_files.rs expects a show-preview flag. Only null skips the edit.
fn participant_answer(preview_required: bool, choice: Option<u64>) -> Value {
    match choice {
        Some(1) => Value::Bool(true),
        Some(2) if !preview_required => Value::Bool(false),
        _ => Value::Null,
    }
}

impl Views {
    pub(super) fn cancel_prompt(&mut self, req: u32) -> bool {
        self.picks.retain(|_, (pending, _)| *pending != req);
        self.prompts.remove(&req);
        self.participant_prompts.remove(&req).is_some()
    }

    pub(super) fn hold(
        &mut self,
        req: u32,
        proxy: &str,
        method: &str,
        args: &[Value],
        out: &mpsc::SyncSender<Event>,
    ) -> bool {
        if proxy == "MainThreadFileSystemEventService" && method == "$confirmParticipantEdits" {
            let action = match args.first().and_then(Value::as_u64) {
                Some(0) => "creation", Some(1) => "deletion", Some(2) => "move", Some(3) => "copy",
                _ => return false,
            };
            let names = args.get(1).and_then(Value::as_array).into_iter().flatten()
                .filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
            let required = args.get(2).and_then(Value::as_bool).unwrap_or(true);
            let mut labels = vec!["Skip Changes", "Show Preview"];
            if !required { labels.push("Apply Changes"); }
            let items = labels.into_iter().enumerate().map(|(index, label)| QuickPickItemData {
                index, label: label.into(), description: String::new(), detail: String::new(),
            }).collect();
            let event = Event::QuickPickRequest {
                request_id: req.to_string(), title: format!("Additional edits for file {action} from {names}"),
                placeholder: "Choose an action or press Esc to skip changes".into(), items,
            };
            if out.send(event).is_err() { return false; }
            self.participant_prompts.insert(req, required);
            return true;
        }
        if proxy == "MainThreadMessageService" && method == "$showMessage" {
            let choices:Vec<_>=args.get(3).and_then(Value::as_array).into_iter().flatten().filter_map(|item| Some(QuickPickItemData {
                index:item["handle"].as_u64()? as usize, label:string(&item["title"]), description:String::new(),detail:String::new(),
            })).collect();
            if !choices.is_empty() {
                self.prompts.insert(req,false);
                let _=out.send(Event::QuickPickRequest {request_id:req.to_string(),title:args.get(1).map(string).unwrap_or_default(),
                    placeholder:"Choose an action or press Esc to cancel".into(),items:choices});
                return true;
            }
        }
        if proxy != "MainThreadQuickOpen" {
            return false;
        }
        let first = args.first().unwrap_or(&Value::Null);
        match method {
            "$show" => {
                let Some(instance) = first.as_u64() else {
                    return false;
                };
                let options = args.get(1).cloned().unwrap_or_default();
                self.picks.insert(instance, (req, options));
                true
            }
            "$setItems" => {
                let Some((pending, opts)) = first.as_u64().and_then(|id| self.picks.remove(&id))
                else {
                    return false;
                };
                let items = args
                    .get(1)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|item| {
                        Some(QuickPickItemData {
                            index: item["handle"].as_u64()? as usize,
                            label: string(&item["label"]),
                            description: string(&item["description"]),
                            detail: string(&item["detail"]),
                        })
                    })
                    .collect();
                self.prompts.insert(pending, opts["canPickMany"] == true);
                let _ = out.send(Event::QuickPickRequest {
                    request_id: pending.to_string(),
                    title: string(&opts["title"]),
                    placeholder: string(&opts["placeHolder"]),
                    items,
                });
                false
            }
            "$input" if first["password"] != true => {
                self.prompts.insert(req, false);
                let _ = out.send(Event::InputBoxRequest {
                    request_id: req.to_string(),
                    title: first["title"]
                        .as_str()
                        .or(first["prompt"].as_str())
                        .unwrap_or_default()
                        .to_owned(),
                    placeholder: string(&first["placeHolder"]),
                    value: string(&first["value"]),
                });
                true
            }
            _ => false,
        }
    }
}

impl Session {
    pub(super) fn post_panel_message(&mut self, panel_id: &str, message: &str, buffers: &[Arg]) -> bool {
        let Ok(mut payload) = serde_json::from_str(message) else { return false };
        if !self.views.titles.contains_key(panel_id) { return false; }
        rewrite_message_assets(&mut payload);
        if !buffers.is_empty() {
            let buffers: Vec<&[u8]> = buffers.iter().map(|arg| match arg {
                Arg::Buffer(bytes) => bytes.as_slice(),
                _ => &[],
            }).collect();
            embed_buffers(&mut payload, &buffers);
        }
        self.emit(Event::WebviewPostMessage { panel_id: panel_id.into(), payload });
        true
    }

    pub(super) fn view_request(
        &mut self,
        proxy: &str,
        method: &str,
        args: &[Value],
    ) -> Option<Reply> {
        let arg = |i: usize| args.get(i).unwrap_or(&Value::Null);
        let text = |i| string(arg(i));
        match (proxy, method) {
            ("MainThreadWebviewPanels", "$createWebviewPanel") => {
                let title = string(&arg(3)["title"]);
                self.views.titles.insert(text(1), title.clone());
                self.emit(Event::WebviewOpen {
                    panel_id: text(1),
                    title,
                    view_type: text(2),
                    owner: owner(arg(0)),
                });
                self.emit(Event::WebviewMeta { panel_id: text(1), field: "options".into(), value: arg(3)["webviewOptions"].clone() });
            }
            ("MainThreadWebviewViews", "$registerWebviewViewProvider") => {
                self.views.providers.insert(text(1), owner(arg(0)));
                self.emit(Event::WebviewProviderRegistered { view_id: text(1) });
            }
            ("MainThreadWebviewPanels", "$reveal") | ("MainThreadWebviewViews", "$show") => {
                if self.views.titles.contains_key(&text(0)) {
                    self.emit(Event::WebviewReveal { panel_id: text(0) });
                }
            }
            ("MainThreadWebviewPanels", "$setTitle")
            | ("MainThreadWebviewViews", "$setWebviewViewTitle") => {
                if let Some(title) = self.views.titles.get_mut(&text(0)) {
                    *title = text(1);
                    self.emit(Event::WebviewMeta {panel_id:text(0),field:"title".into(),value:arg(1).clone()});
                }
            }
            ("MainThreadWebviewViews", "$setWebviewViewDescription" | "$setWebviewViewBadge") => {
                if self.views.titles.contains_key(&text(0)) {
                    let field=if method=="$setWebviewViewBadge" {"badge"} else {"description"};
                    self.emit(Event::WebviewMeta {panel_id:text(0),field:field.into(),value:arg(1).clone()});
                }
            }
            ("MainThreadWebviews", "$setOptions") => {
                if self.views.titles.contains_key(&text(0)) {
                    self.emit(Event::WebviewMeta { panel_id: text(0), field: "options".into(), value: arg(1).clone() });
                }
            }
            ("MainThreadWebviews", "$setHtml") => {
                let title = self.views.titles.get(&text(0))?.clone();
                let html = rewrite_webview_resources(&text(1));
                self.emit(Event::WebviewHtml {
                    panel_id: text(0),
                    title,
                    html,
                });
            }
            ("MainThreadStatusBar", "$setEntry") => self.emit(Event::StatusBar {
                id: text(0),
                text: text(4),
                tooltip: arg(5)
                    .as_str()
                    .or(arg(5)["value"].as_str())
                    .filter(|text| !text.is_empty())
                    .or_else(|| arg(12)["label"].as_str())
                    .unwrap_or_default()
                    .into(),
                command: string(&arg(7)["id"]),
                args: arg(7)["arguments"].as_array().cloned().unwrap_or_default(),
                owner: text(2),
                priority: arg(11).as_f64().unwrap_or_default() as i64,
                left: arg(10) == true,
                color: arg(8).as_str().or_else(|| arg(8)["id"].as_str()).unwrap_or_default().into(),
                background: string(&arg(9)["id"]),
            }),
            ("MainThreadStatusBar", "$disposeEntry") => self.emit(Event::StatusBar {
                id: text(0),
                text: String::new(),
                tooltip: String::new(),
                command: String::new(), args: Vec::new(), owner: String::new(), priority: 0,
                left: false, color: String::new(), background: String::new(),
            }),
            _ => return None,
        }
        Some(Reply::Empty)
    }

    fn dispose_view(&mut self, id: &str) -> Result<bool> {
        if self.views.titles.remove(id).is_none() { return Ok(false); }
        if let Some(req) = self.views.resolving.iter().find_map(|(req, panel)| (panel == id).then_some(*req)) {
            self.views.resolving.remove(&req);
            self.send(rpc::encode(&Message::Cancel { req }))?;
        }
        if self.views.instances.remove(id).is_some() {
            self.request("ExtHostWebviewViews", "$disposeWebviewView", vec![json!(id)])?;
        } else {
            self.request("ExtHostWebviewPanels", "$onDidDisposeWebviewPanel", vec![json!(id)])?;
        }
        Ok(true)
    }

    pub(super) fn view_teardown(&mut self, proxy: &str, method: &str, args: &[Value]) -> Result<bool> {
        let key = args.first().and_then(Value::as_str).unwrap_or_default();
        match (proxy, method) {
            ("MainThreadWebviewViews", "$unregisterWebviewViewProvider") => {
                self.views.providers.remove(key);
                self.views.awaiting.retain(|_, (kind, _)| kind.as_str() != key);
                let ids: Vec<_> = self.views.instances.iter()
                    .filter_map(|(id, kind)| (kind == key).then(|| id.clone())).collect();
                for id in ids {
                    if self.dispose_view(&id)? {
                        self.emit(Event::WebviewDisposed { panel_id: id });
                    }
                }
                self.emit(Event::WebviewProviderRemoved { view_id: key.to_owned() });
            }
            ("MainThreadWebviewPanels", "$disposeWebview") => {
                if !self.views.instances.contains_key(key) && self.dispose_view(key)? {
                    self.emit(Event::WebviewDisposed { panel_id: key.to_owned() });
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn view_resolved(&mut self, req: u32, failed: bool) {
        if failed {
            if let Some((view_id,_))=self.views.awaiting.remove(&req) {
                self.emit(Event::WebviewFailed {view_id,panel_id:None,message:"Extension activation failed.".into()});
                return;
            }
        }
        let Some(id)=self.views.resolving.remove(&req) else {return};
        if failed {
            if let Some(view_id)=self.views.instances.get(&id).cloned() {
                self.emit(Event::WebviewFailed {view_id,panel_id:Some(id),message:"The extension could not initialize this view.".into()});
            }
        }
    }

    pub(super) fn view_activated(&mut self, req: u32) -> Result<()> {
        let Some((view_type, title)) = self.views.awaiting.remove(&req) else {
            return Ok(());
        };
        let Some(owner) = self.views.providers.get(&view_type).cloned() else {
            self.emit(Event::WebviewFailed {view_id:view_type,panel_id:None,message:"The extension did not register this view.".into()});
            return Ok(());
        };
        if let Some((id, _)) = self.views.instances.iter().find(|(_, v)| **v == view_type) {
            self.emit(Event::WebviewReveal {
                panel_id: id.clone(),
            });
            return Ok(());
        }
        let panel_id = uuid::Uuid::new_v4().to_string();
        self.views
            .instances
            .insert(panel_id.clone(), view_type.clone());
        self.views.titles.insert(panel_id.clone(), title.clone());
        self.emit(Event::WebviewOpen {
            panel_id: panel_id.clone(),
            title: title.clone(),
            view_type: view_type.clone(),
            owner,
        });
        let req = self.request(
            "ExtHostWebviewViews",
            "$resolveWebviewView",
            vec![json!(panel_id), json!(view_type), json!(title), Value::Null],
        )?;
        self.views.resolving.insert(req, panel_id);
        Ok(())
    }

    pub(super) fn view_message(&mut self, msg: Value) -> Result<()> {
        let id = string(&msg["panel_id"]);
        match msg["type"].as_str() {
            Some("open_webview_view") => {
                let view_type = string(&msg["view_id"]);
                let req = self.request(
                    "ExtHostExtensionService",
                    "$activateByEvent",
                    vec![json!(format!("onView:{view_type}")), json!(0)],
                )?;
                self.views
                    .awaiting
                    .insert(req, (view_type, string(&msg["title"])));
            }
            Some("webview_visibility") if self.views.titles.contains_key(&id) => {
                let visible = msg["visible"] == true;
                if self.views.instances.contains_key(&id) {
                    self.request("ExtHostWebviewViews", "$onDidChangeWebviewViewVisibility", vec![json!(id), json!(visible)])?;
                } else {
                    let states = json!({(id): {"visible":visible, "active":visible, "position":0}});
                    self.request("ExtHostWebviewPanels", "$onDidChangeWebviewPanelViewStates", vec![states])?;
                }
            }
            Some("close_webview") => { self.dispose_view(&id)?; }
            Some("webview_message") if self.views.titles.contains_key(&id) => {
                let mut payload = msg["payload"].clone();
                let mut buffers = Vec::new();
                extract_buffers(&mut payload, &mut buffers);
                self.request(
                    "ExtHostWebviews",
                    "$onMessage",
                    vec![json!(id), json!(payload.to_string()), json!({"$withBuffers": buffers})],
                )?;
            }
            Some("input_box_response" | "quick_pick_response") => {
                let Ok(req) = string(&msg["request_id"]).parse() else {
                    return Ok(());
                };
                if let Some(required) = self.views.participant_prompts.remove(&req) {
                    let choice = msg["selected_index"].as_u64();
                    let value = Reply::Json(participant_answer(required, choice));
                    return self.send(rpc::encode(&Message::ReplyOk { req, value }));
                }
                let Some(multi) = self.views.prompts.remove(&req) else {
                    return Ok(());
                };
                let answer = msg
                    .get("selected_index")
                    .or_else(|| msg.get("value"))
                    .cloned()
                    .unwrap_or_default();
                let value = if answer.is_null() {
                    Reply::Empty
                } else if multi {
                    Reply::Json(json!([answer]))
                } else {
                    Reply::Json(answer)
                };
                self.send(rpc::encode(&Message::ReplyOk { req, value }))?;
            }
            _ => {}
        }
        Ok(())
    }
}
