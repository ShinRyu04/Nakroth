use super::*;

#[derive(Default)]
pub(super) struct VirtualDocuments {
    providers: HashMap<String, u64>,
    pending: HashMap<u32, (u32, u64, Value)>,
    open: HashMap<String, VirtualFile>,
}

struct VirtualFile {
    handle: u64,
    resource: Value,
    text: String,
}

impl VirtualDocuments {
    pub(super) fn resource(&self, path: &str) -> Option<&Value> {
        self.open.get(path).map(|doc| &doc.resource)
    }

    pub(super) fn close(&mut self, path: &str) { self.open.remove(path); }

    pub(super) fn path(&self, resource: &Value) -> Option<String> {
        self.open.iter().find_map(|(path, doc)| {
            ["scheme", "authority", "path", "query", "fragment"].iter().all(|&key| {
                resource[key].as_str().unwrap_or_default() == doc.resource[key].as_str().unwrap_or_default()
            }).then(|| path.clone())
        })
    }
}

impl Session {
    fn virtual_error(&mut self, req: u32) -> Result<()> {
        self.send(rpc::encode(&Message::ReplyErr { req, error: Some(json!({"$isError":true,
            "name":"Error", "message":"Virtual document unavailable", "stack":""})) }))
    }

    pub(in crate::upstream_host) fn virtual_request(&mut self, req: u32, proxy: &str, method: &str, args: &[Value]) -> Result<bool> {
        let first = args.first().unwrap_or(&Value::Null);
        let scheme = first["scheme"].as_str().unwrap_or_default();
        let mut reply = Reply::Empty;
        match (proxy, method) {
            ("MainThreadDocumentContentProviders", "$registerTextContentProvider") => {
                if let (Some(handle), Some(scheme)) = (first.as_u64(), args.get(1).and_then(Value::as_str)) {
                    if !matches!(scheme, "" | "file" | "untitled" | "nakroth" | "https" | "http") {
                        self.editor.virtuals.providers.entry(scheme.to_owned()).or_insert(handle);
                    }
                }
            }
            ("MainThreadDocumentContentProviders", "$unregisterTextContentProvider") => {
                if let Some(handle) = first.as_u64() {
                    self.editor.virtuals.providers.retain(|_, id| *id != handle);
                    let requests: Vec<_> = self.editor.virtuals.pending.iter().filter_map(|(&seq, (_, id, _))| (*id == handle).then_some(seq)).collect();
                    for seq in requests { self.virtual_reply(seq, &Value::Null)?; }
                }
            }
            ("MainThreadDocuments", "$tryOpenDocument") if scheme != "file" => {
                if self.editor.virtuals.path(first).is_some() {
                    reply = Reply::Json(first.clone());
                } else if let Some(&handle) = self.editor.virtuals.providers.get(scheme) {
                    if self.editor.virtuals.pending.len() >= 64 || self.editor.virtuals.open.len() >= 256 {
                        self.virtual_error(req)?;
                    } else {
                        let seq = self.request("ExtHostDocumentContentProviders", "$provideTextDocumentContent", vec![json!(handle), first.clone()])?;
                        self.editor.virtuals.pending.insert(seq, (req, handle, first.clone()));
                    }
                    return Ok(true);
                } else { return Ok(false); }
            }
            ("MainThreadDocumentContentProviders", "$onVirtualDocumentChange") => {
                if let (Some(path), Some(text)) = (self.editor.virtuals.path(first), args.get(1).and_then(Value::as_str).filter(|text| text.len() <= 4 * 1024 * 1024)) {
                    let handle = self.editor.virtuals.providers.get(scheme).copied();
                    let text = text.replace("\r\n", "\n");
                    if let Some(file) = self.editor.virtuals.open.get_mut(&path).filter(|file| Some(file.handle) == handle && file.text != text) {
                        file.text.clone_from(&text);
                        self.editor_message(json!({"type":"change_document","path":path,"text":text,"virtual":true}))?;
                        if self.editor.docs.get(&path).is_some_and(|doc| doc.visible) { self.emit_virtual(&path, false); }
                    }
                }
            }
            ("MainThreadTextEditors", "$tryShowTextDocument") if scheme != "file" => {
                let Some(path) = self.editor.virtuals.path(first) else { return Ok(false) };
                self.show_editor(&path)?;
                self.emit_virtual(&path, true);
                if let Some(range) = args.get(1).and_then(|v| v.get("selection")).filter(|v| v.is_object()) {
                    self.emit(Event::FocusDocument { path: Some(PathBuf::from(&path)), selections: vec![[
                        position(&range["startLineNumber"]),position(&range["startColumn"]),
                        position(&range["endLineNumber"]),position(&range["endColumn"]),
                    ]] });
                }
                reply = Reply::Json(json!(self.editor.docs[&path].id));
            }
            _ => return Ok(false),
        }
        self.send(rpc::encode(&Message::ReplyOk { req, value: reply }))?;
        Ok(true)
    }

    fn emit_virtual(&self, path: &str, reveal: bool) {
        if let Some(file) = self.editor.virtuals.open.get(path) {
            self.emit(Event::VirtualDocument { path: path.into(), resource: file.resource.clone(), text:file.text.clone(), reveal });
        }
    }

    pub(in crate::upstream_host) fn virtual_reply(&mut self, seq: u32, value: &Value) -> Result<bool> {
        let Some((req, handle, resource)) = self.editor.virtuals.pending.remove(&seq) else { return Ok(false) };
        let Some(text) = value.as_str().filter(|s| s.len() <= 4 * 1024 * 1024) else {
            self.virtual_error(req)?;
            return Ok(true);
        };
        if self.editor.virtuals.path(&resource).is_none() {
            let path = format!("nakroth://virtual/{}", uuid::Uuid::new_v4());
            let text = text.replace("\r\n", "\n");
            let file = VirtualFile { handle, resource: resource.clone(), text: text.clone() };
            self.editor.virtuals.open.insert(path.clone(), file);
            self.editor_message(json!({"type":"open_document","path":path,"background":true,"virtual":true,"language_id":"plaintext","text":text}))?;
        }
        self.send(rpc::encode(&Message::ReplyOk { req, value: Reply::Json(resource) }))?;
        Ok(true)
    }
}
