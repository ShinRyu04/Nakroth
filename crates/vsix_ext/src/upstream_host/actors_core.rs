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
        ("MainThreadCommands", "$executeCommand") if text(0).starts_with("_zed.") => {
            let root = session.files.root();
            let result = session.zed_extensions.request(&text(0), &get(1)[0],
                session.trust.allows_tasks(root), root, || session.files.configuration(&Value::Null));
            match result {
                Ok(value) => Reply::Json(value),
                Err(err) => {
                    session.send(rpc::encode(&Message::ReplyErr { req, error: Some(json!({
                        "$isError":true, "name":"Error", "message":err.to_string(), "stack":""
                    })) }))?;
                    return Ok(true);
                }
            }
        }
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
        ("MainThreadLanguages", "$setLanguageStatus" | "$removeLanguageStatus") => {
            if let Some(handle) = get(0).as_u64() {
                let value = if method == "$setLanguageStatus" { get(1) } else { Value::Null };
                session.emit(Event::LanguageStatus { handle, value });
            }
            Reply::Empty
        }
        ("MainThreadWorkspace", "$resolveDecoding" | "$resolveEncoding" | "$validateDetectedEncoding") => {
            let options = get(if method == "$validateDetectedEncoding" { 2 } else { 1 });
            let explicit = options["encoding"].as_str().filter(|s| !s.is_empty());
            let files = &session.workbench.file_settings;
            let detected = get(1);
            let name = explicit.or_else(|| detected.as_str())
                .or_else(|| files["encoding"].as_str()).unwrap_or("utf8");
            let normalized = name.to_ascii_lowercase();
            let encoding = match normalized.as_str() {
                "utf-8" | "utf8bom" => "utf8",
                "utf-16le" | "utf16" => "utf16le",
                "utf-16be" => "utf16be",
                other => other,
            };
            Reply::Json(match method {
                "$resolveEncoding" => json!({"encoding":encoding, "addBOM":normalized == "utf8bom" || matches!(encoding,"utf16le" | "utf16be")}),
                "$resolveDecoding" => json!({"preferredEncoding":encoding,
                    "guessEncoding":explicit.is_none() && files["autoGuessEncoding"] == true,
                    "candidateGuessEncodings":files["candidateGuessEncodings"].as_array().cloned().unwrap_or_default()}),
                _ => json!(encoding),
            })
        }
        ("MainThreadWorkspace", "$updateWorkspaceFolders") => Reply::Json(json!(false)),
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
                        // Mirror extension logs to disk so problems are diagnosable after the fact.
                        if let Some(log_path) = &session.registry.extension_log_path {
                            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log_path) {
                                use std::io::Write as _;
                                let _ = writeln!(file, "[{}] [{}] {}", name.unwrap_or("Extensions"), level, message.chars().take(2048).collect::<String>());
                            }
                        }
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
