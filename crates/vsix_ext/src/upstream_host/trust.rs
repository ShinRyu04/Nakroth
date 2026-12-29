use super::*;
use crate::node_host::QuickPickItemData;

#[derive(Default)]
pub(super) struct WorkspaceTrust {
    granted: Option<PathBuf>,
    prompt: Option<(String, PathBuf, Vec<u32>)>,
}

impl WorkspaceTrust {
    pub(super) fn allows_tasks(&self, root: &Path) -> bool {
        self.granted.as_ref().is_some_and(|granted| root.canonicalize().is_ok_and(|current| current == *granted))
    }

    fn is_resource_trusted(&self, resource: &Value) -> bool {
        let Some(root) = &self.granted else { return false };
        editor::file_path(resource)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .and_then(|path| path.canonicalize().ok())
            .is_some_and(|path| path.starts_with(root))
    }

    pub(super) fn cancel(&mut self, req: u32) {
        if let Some((_, _, waiting)) = &mut self.prompt {
            waiting.retain(|&id| id != req);
            if waiting.is_empty() { self.prompt = None; }
        }
    }
}

impl Session {
    pub(super) fn trust_request(&mut self, req: u32, method: &str, args: &[Value]) -> Result<bool> {
        let trusted = match method {
            "$isResourceTrusted" => self.trust.is_resource_trusted(args.first().unwrap_or(&Value::Null)),
            "$requestResourceTrust" => {
                let resource = args.first().and_then(|value| value.get("uri")).unwrap_or(&Value::Null);
                self.trust.is_resource_trusted(resource)
            }
            "$requestWorkspaceTrust" => {
                self.prompt_for_trust(Some(req))?;
                return Ok(true);
            }
            _ => return Ok(false),
        };
        self.send(rpc::encode(&Message::ReplyOk { req, value: Reply::Json(json!(trusted)) }))?;
        Ok(true)
    }

    pub(super) fn prompt_for_trust(&mut self, req: Option<u32>) -> Result<()> {
        let root = self.files.root().canonicalize().ok();
        let granted = root.is_some() && root == self.trust.granted;
        if let Some(root) = root.filter(|_| !granted) {
            if let Some((_, pending, requests)) = self.trust.prompt.as_mut() {
                if pending.as_path() == root.as_path() && requests.len() < 64 {
                    requests.extend(req);
                    return Ok(());
                }
            } else {
                let request_id = format!("workspace-trust-{}", uuid::Uuid::new_v4());
                self.trust.prompt = Some((request_id.clone(), root, req.into_iter().collect()));
                self.emit(Event::QuickPickRequest {
                    request_id,
                    title: "Trust this workspace for this session?".into(),
                    placeholder: self.files.root().display().to_string(),
                    items: vec![
                        QuickPickItemData {
                            index: 0, label: "Keep restricted".into(),
                            description: String::new(), detail: String::new(),
                        },
                        QuickPickItemData {
                            index: 1, label: "Trust this folder".into(),
                            description: self.files.root().display().to_string(),
                            detail: "Extensions may run tools from this folder.".into(),
                        },
                    ],
                });
                return Ok(());
            }
        }
        if let Some(req) = req {
            self.send(rpc::encode(&Message::ReplyOk { req, value: Reply::Json(json!(granted)) }))?;
        } else if granted {
            self.emit(Event::Notification { level: "info".into(), message: "This workspace is trusted for this session.".into() });
        }
        Ok(())
    }

    pub(super) fn trust_response(&mut self, msg: &Value) -> Result<bool> {
        let Some(id) = msg["request_id"].as_str().filter(|id| id.starts_with("workspace-trust-")) else {
            return Ok(false);
        };
        if !self.trust.prompt.as_ref().is_some_and(|(pending, _, _)| pending == id) {
            return Ok(true);
        }
        let Some((_, root, requests)) = self.trust.prompt.take() else { return Ok(true) };
        let approved = msg["selected_index"].as_u64() == Some(1)
            && self.files.root().canonicalize().is_ok_and(|path| path == root);
        if approved {
            self.trust.granted = Some(root);
            self.request("ExtHostWorkspace", "$onDidGrantWorkspaceTrust", vec![])?;
            self.request("ExtHostWorkspace", "$onDidChangeWorkspaceTrustedFolders", vec![])?;
        }
        for req in requests {
            self.send(rpc::encode(&Message::ReplyOk { req, value: Reply::Json(json!(approved)) }))?;
        }
        Ok(true)
    }
}
