// Actor handlers for MainThread commands not tied to a single workbench view.
use super::*;

pub(super) fn dispatch(
    session: &mut Session,
    req: u32,
    proxy: &str,
    method: &str,
    args: &[Arg],
) -> Result<bool> {
    let get = |index: usize| match args.get(index) {
        Some(Arg::Json(value)) => value.clone(),
        Some(Arg::JsonWithBuffers { json, .. }) => json.clone(),
        _ => Value::Null,
    };
    let text = |i: usize| get(i).as_str().unwrap_or_default().to_owned();
    let reply = match (proxy, method) {
        ("MainThreadCommands", "$fireCommandActivationEvent") => Reply::Empty,
        ("MainThreadExtensionService", "$setPerformanceMarks" | "$acquireExtensionLock") => {
            Reply::Json(json!(true))
        }
        ("MainThreadExtensionService", "$onExtensionRuntimeError") => {
            session.emit(Event::Log {
                level: "error".into(),
                message: text(1),
            });
            Reply::Empty
        }
        (
            "MainThreadLanguages",
            "$setLanguageStatus" | "$removeLanguageStatus" | "$changeLanguage",
        ) => Reply::Empty,
        ("MainThreadLanguages", "$computeFullSyntaxHighlighting") => {
            let uri = get(0);
            let language = text(1);
            let file = editor::file_path(&uri).unwrap_or_default();
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let mut tokens = Vec::new();
            for (row, line) in text.lines().enumerate() {
                for (col, part) in line.char_indices() {
                    let kind = if part.is_ascii_digit() {
                        3
                    } else if part.is_alphabetic() {
                        6
                    } else {
                        0
                    };
                    if kind != 0 {
                        tokens.push(json!([col as u64 + 1, 1, kind, language]));
                    }
                }
                tokens.push(json!([
                    row as u64 + 1,
                    line.chars().count() as u64 + 1,
                    0,
                    language
                ]));
                tokens.push(json!([row as u64 + 2, 1, 0, language]));
            }
            Reply::Json(json!({ "tokens": tokens, "containsSemanticTokens": false }))
        }
        (
            "MainThreadWorkspace",
            "$requestWorkspaceTrust" | "$isResourceTrusted" | "$resolveDecoding",
        ) => Reply::Json(json!(true)),
        ("MainThreadWorkspace", "$updateWorkspaceFolders" | "$save" | "$saveAll") => {
            if matches!(method, "$save" | "$saveAll") {
                session.emit(Event::OpenFile {
                    path: String::new(),
                });
            }
            Reply::Json(json!(matches!(method, "$save" | "$saveAll")))
        }
        ("MainThreadWorkspace", "$getWorkspaceFolderLocations") => {
            let folder = workspace(&session.files.root());
            Reply::Json(json!([folder]))
        }
        ("MainThreadWindow", "$asExternalUri" | "$createAppUri") => Reply::Json(get(0)),
        ("MainThreadUrls", "$registerUriHandler" | "$unregisterUriHandler" | "$createAppUri") => {
            let uri = get(0);
            Reply::Json(if method == "$createAppUri" {
                uri
            } else {
                Value::Null
            })
        }
        ("MainThreadUriOpeners", "$registerUriOpener" | "$unregisterUriOpener") => Reply::Empty,
        ("MainThreadProgress", "$startProgress") => {
            Reply::Json(json!(get(1)["id"].as_u64().unwrap_or(0)))
        }
        ("MainThreadProgress", "$progressReport" | "$progressEnd") => Reply::Empty,
        ("MainThreadDialogs", "$showOpenDialog" | "$showSaveDialog") => {
            Reply::Empty
        }
        ("MainThreadConsole", "$logExtensionHostMessage") => {
            let msg = get(0);
            session.emit(Event::Log {
                level: msg["severity"].as_str().unwrap_or("info").into(),
                message: format_console(&msg),
            });
            Reply::Empty
        }
        ("MainThreadLogger", "$log") => {
            let resource = get(0);
            let path = resource["path"].as_str().unwrap_or_default();
            let name = session.registry.outputs.values().find(|(_, file)| file == path).map(|(name,_)| name.as_str());
            if let Some(entries) = get(1).as_array() {
                for entry in entries.iter().take(128) {
                    let level = entry[0].as_u64().unwrap_or_default();
                    if name.is_none() && level < 4 { continue; }
                    if let Some(message) = entry[1].as_str() {
                        session.emit(Event::ExtensionOutput { channel: name.unwrap_or("Extensions").chars().take(80).collect(),
                            line: message.chars().take(2048).collect(), reveal: false, clear: false });
                    }
                }
            }
            Reply::Empty
        }
        ("MainThreadLogger", "$registerLogger" | "$deregisterLogger" | "$setVisibility" | "$createLogger" | "$flush") => Reply::Empty,
        ("MainThreadOutputService", "$register") => {
            let id = format!("{}.{}", text(3), uuid::Uuid::new_v4());
            session.registry.outputs.insert(id.clone(), (text(0), get(1)["path"].as_str().unwrap_or_default().into()));
            Reply::Json(json!(id))
        }
        ("MainThreadOutputService", "$dispose") => {
            session.registry.outputs.remove(&text(0));
            Reply::Empty
        }
        ("MainThreadOutputService", "$update" | "$reveal" | "$close") => {
            let clear = method == "$update" && matches!(get(1).as_u64(), Some(2 | 3));
            if clear || method == "$reveal" {
                if let Some((channel,_)) = session.registry.outputs.get(&text(0)) {
                    session.emit(Event::ExtensionOutput { channel: channel.chars().take(80).collect(), line: String::new(),
                        reveal: method == "$reveal", clear });
                }
            }
            Reply::Empty
        }
        ("MainThreadDownloadService", "$download") => Reply::Json(json!(false)),
        ("MainThreadExtensionService", "$onWillActivateExtension") => Reply::Empty,
        _ => return Ok(false),
    };
    session.send(rpc::encode(&Message::ReplyOk { req, value: reply }))?;
    Ok(true)
}

fn format_console(msg: &Value) -> String {
    let parsed = msg["arguments"].as_str().and_then(|v| serde_json::from_str::<Value>(v).ok()).unwrap_or_default();
    let message = msg["message"]
        .as_str()
        .or_else(|| msg["args"][0].as_str())
        .or_else(|| parsed[0].as_str())
        .unwrap_or_default();
    let source = msg["source"]["name"].as_str().unwrap_or("extension");
    format!("[{source}] {message}")
}
