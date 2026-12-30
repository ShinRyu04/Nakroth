// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/exthost/src/session.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
mod actors_core;
mod workbench;
mod github;
mod power;
mod actors_views;
mod editor;
mod document_diff;
pub(crate) use document_diff::legacy_diff;
mod frame;
#[cfg(windows)]
mod pipe;
mod proxy_ids;
mod rpc;
mod views;
mod trust;
mod tasks;
mod debug;
mod terminals;
mod workspace;
#[cfg(windows)]
pub(crate) use workspace::extension_secret;

use crate::node_host::NodeHostEvent as Event;
use anyhow::{anyhow, ensure, Result};
use frame::{Frame, FrameReader, FrameType};
#[cfg(windows)]
use pipe::{Listener, Stream};
use rpc::{Arg, Message, Reply};
use serde_json::{json, Value};
#[cfg(unix)]
use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};
use std::{
    collections::HashMap,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};

fn uri(p: &Path) -> Value {
    let mut path = p.to_string_lossy().replace('\\', "/");
    if cfg!(windows) && path.as_bytes().get(1) == Some(&b':') {
        path.insert(0, '/');
    }
    json!({"$mid":1, "scheme":"file", "path":path, "authority":"", "query":"", "fragment":""})
}

fn workspace(root: &Path) -> Value {
    let name = root.file_name().unwrap_or_default().to_string_lossy();
    let id = workspace::workspace_id(root);
    json!({"id":id, "name":name, "transient":false, "isUntitled":false, "configuration":null,
        "folders":[{"uri":uri(root), "index":0, "name":name}]})
}

fn init_data(
    app: &Path,
    state: &Path,
    folder: &Value,
    extensions: &[(String, PathBuf, PathBuf)],
    locale:&str,
) -> Result<Value> {
    let mut all = Vec::new();
    let mut identifiers = Vec::new();
    let mut events = json!({});
    for (id, dir, main) in extensions {
        let mut pkg: Value = serde_json::from_slice(&std::fs::read(dir.join("package.json"))?)?;
        let entry = pkg["main"]
            .as_str()
            .and_then(|m| crate::resolve_main(dir, m));
        ensure!(
            entry.as_ref() == Some(main),
            "invalid extension entry for {id}"
        );
        crate::runtime::localize_manifest(&mut pkg, dir, locale);
        let lower = id.to_lowercase();
        let identifier = json!({"value":id,"_lower":lower});
        pkg["id"] = json!(id);
        pkg["identifier"] = identifier.clone();
        pkg["extensionLocation"] = uri(dir);
        pkg["main"] = json!(main.strip_prefix(dir)?.to_string_lossy().replace('\\', "/"));
        for key in [
            "isBuiltin",
            "isUserBuiltin",
            "isUnderDevelopment",
            "preRelease",
        ] {
            pkg[key] = json!(false);
        }
        pkg["isBuiltin"] = json!(crate::is_builtin(dir));
        pkg["targetPlatform"] = json!("undefined");
        // Keep each extension's declared proposals: the host only grants the APIs listed
        // here (ms-python.python needs terminalDataWriteEvent, etc.).
        if let Some(obj) = pkg.as_object_mut() {
            if !obj.contains_key("enabledApiProposals") {
                obj.insert("enabledApiProposals".into(), json!([]));
            }
        }
        events[&lower] = json!(crate::activation_events::read_activation_events(id, &pkg));
        identifiers.push(identifier);
        all.push(pkg);
    }
    let mut identity = folder.clone();
    if let Some(obj) = identity.as_object_mut() {
        obj.remove("folders");
    }
    Ok(
        json!({"version":"1.151.0", "quality":null, "parentPid":std::process::id(),
        "environment":{"isExtensionDevelopmentDebug":false,"appName":"Nakroth","appHost":"desktop",
            "appRoot":uri(app), "appLanguage":locale, "isExtensionTelemetryLoggingOnly":false, "appUriScheme":"nakroth",
            "globalStorageHome":uri(&state.join("globalStorage")), "workspaceStorageHome":uri(&state.join("workspaceStorage")),"extensionLogLevel":[]},
        "workspace":identity,"extensions":{"versionId":1,"allExtensions":all,"activationEvents":events,"myExtensions":identifiers},
        "telemetryInfo":{"sessionId":"", "machineId":"", "sqmId":"", "devDeviceId":"", "firstSessionDate":""},
        "logLevel":3,"loggers":[], "logsLocation":uri(&state.join("logs")), "autoStart":false,
        "remote":{"isRemote":false,"authority":null,"connectionData":null},
        "consoleForward":{"includeStack":false,"logNative":false},"uiKind":1}),
    )
}

/// Minimum Bun version the upstream extension host bundle requires (`--conditions=module-sync`).
const MIN_BUN: (u32, u32, u32) = (1, 4, 5);

fn bun_at_least_minimum(bun: &Path) -> bool {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new(bun);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let Ok(out) = cmd.output() else { return false };
    if !out.status.success() { return false; }
    let text = String::from_utf8_lossy(&out.stdout);
    let start = text.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
    let digits: String = text[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let mut parts = digits.split('.');
    let major = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    (major, minor, patch) >= MIN_BUN
}

/// Resolves the JS runtime for the extension host: explicit `NAKROTH_BUN` override, then a supported
/// Bun next to the executable or in the user's `.bun/bin`, else `node` on PATH. No console window is spawned.
fn pick_extension_runtime(exe_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("NAKROTH_BUN").filter(|p| Path::new(p).is_absolute()) {
        return Some(PathBuf::from(path));
    }
    let mut candidates = Vec::new();
    if let Some(dir) = exe_dir {
        candidates.push(dir.join(format!("bun{}", std::env::consts::EXE_SUFFIX)));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        candidates.push(PathBuf::from(home).join(".bun").join("bin").join(format!("bun{}", std::env::consts::EXE_SUFFIX)));
    }
    candidates.into_iter().find(|bun| bun.is_file() && bun_at_least_minimum(bun))
}

fn runtime_entry() -> Result<PathBuf> {
    let rel = "third-party/rscode/vscode-host/bootstrap-exthost.js";
    let executable = std::env::current_exe()?;
    let base = executable
        .parent()
        .ok_or_else(|| anyhow!("missing application directory"))?;
    [
        base.join(rel),
        base.join("resources").join(rel),
        #[cfg(target_os="macos")]
        base.join("../Resources").join(rel),
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(rel),
    ]
    .into_iter()
    .find(|entry| entry.is_file())
    .ok_or_else(|| anyhow!("VS Code extension runtime was not found"))
}

#[cfg(test)]
pub(super) fn spawn(
    cache: &Path,
    root: &Path,
    extensions: &[(String, PathBuf, PathBuf)],
    commands: mpsc::Receiver<Value>,
    events: mpsc::SyncSender<Event>,
) -> Result<Child> {
    spawn_localized(cache,root,extensions,commands,events,"en",false,crate::runtime::VsixLanguageRuntime::default().language_ids(), Value::Null, Default::default())
}

pub(super) fn spawn_localized(cache:&Path,root:&Path,extensions:&[(String,PathBuf,PathBuf)],commands:mpsc::Receiver<Value>,events:mpsc::SyncSender<Event>,locale:&str,light:bool,language_ids:Vec<String>, syntax_colors:Value, zed_extensions:crate::zed::Catalog) -> Result<Child> {
    let entry = runtime_entry()?;
    let app = entry.parent().ok_or_else(|| anyhow!("invalid host path"))?;
    let state = cache.join("vscode-host");
    for part in ["logs", "globalStorage", "workspaceStorage"] {
        std::fs::create_dir_all(state.join(part))?;
    }
    let folder = workspace(root);
    let init = init_data(app, &state, &folder, extensions, locale)?;
    let exthost_log = state.join("logs").join("exthost-stderr.log");
    let extension_log = state.join("logs").join("extension-output.log");
    let files = workspace::Services::new(root, state, extensions, Some(extension_log))?;
    #[cfg(windows)]
    let socket = PathBuf::from(pipe::random_ipc_handle());
    #[cfg(unix)]
    let socket = std::env::temp_dir().join(format!("nk-{}.sock", uuid::Uuid::new_v4()));
    let mut listener = Listener::bind(&socket)?;
    let runtime = pick_extension_runtime(Some(app));
    let mut cmd = match runtime {
        Some(bun) => {
            let mut c = Command::new(bun);
            c.args(["--conditions=module-sync", "--no-env-file", "--no-install"]);
            c
        }
        None => Command::new("node"),
    };
    cmd.arg(&entry)
        .arg("--skipWorkspaceStorageLock")
        .current_dir(root)
        .env("VSCODE_PID", std::process::id().to_string())
        .env("VSCODE_EXTHOST_IPC_HOOK", &socket)
        .env("VSCODE_HANDLES_UNCAUGHT_ERRORS", "true")
        .env("DO_NOT_TRACK", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr({
            // Keep the extension host's own stderr (SDK errors, crashes) on disk for diagnosis.
            match std::fs::OpenOptions::new().create(true).append(true).open(&exthost_log) {
                Ok(file) => Stdio::from(file),
                Err(_) if cfg!(test) => Stdio::inherit(),
                Err(_) => Stdio::null(),
            }
        });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn()?;
    let start = std::thread::Builder::new()
        .name("nakroth-vscode-session".into())
        .spawn(move || {
            let result = (|| -> Result<()> {
                #[cfg(windows)]
                let stream = listener.accept(Some(Duration::from_secs(12)))?;
                #[cfg(unix)]
                let stream = {
                    listener.set_nonblocking(true)?;
                    let deadline = std::time::Instant::now() + Duration::from_secs(12);
                    loop {
                        match listener.accept() {
                            Ok((stream, _)) => {
                                stream.set_nonblocking(false)?;
                                break stream;
                            }
                            Err(e)
                                if e.kind() == std::io::ErrorKind::WouldBlock
                                    && std::time::Instant::now() < deadline =>
                            {
                                std::thread::sleep(Duration::from_millis(15))
                            }
                            Err(e) => return Err(e.into()),
                        }
                    }
                };
                drop(listener);
                let mut session = Session::new(stream, events.clone(), files);
                session.zed_extensions = zed_extensions;
                session.workbench.syntax_colors = syntax_colors;
                session.editor.language_ids.extend(language_ids);
                let queued = session.start(init, folder, light, &commands)?;
                session.serve(commands, queued)
            })();
            #[cfg(unix)]
            let _ = std::fs::remove_file(socket);
            if let Err(err) = result {
                let _ = events.send(Event::Log {
                    level: "error".into(),
                    message: format!("VS Code host: {err:#}"),
                });
            }
        });
    if let Err(e) = start {
        let _ = child.kill();
        let _ = child.wait();
        return Err(e.into());
    }
    Ok(child)
}

struct Session {
    stream: Stream,
    reader: FrameReader,
    outgoing: u32,
    incoming: u32,
    sequence: u32,
    events: mpsc::SyncSender<Event>,
    commands: std::collections::HashSet<String>,
    activating: HashMap<u32, (String, Vec<Value>)>,
    editor: editor::Editors,
    views: views::Views,
    trust: trust::WorkspaceTrust,
    zed_extensions: crate::zed::Catalog,
    tasks: tasks::Tasks,
    debug: debug::DebugService,
    terminals: terminals::Terminals,
    workbench: workbench::Workbench,
    registry: actors_views::Registries,
    files: workspace::Services,
    clipboard: String,
}

impl Session {
    fn new(stream: Stream, events: mpsc::SyncSender<Event>, files: workspace::Services) -> Self {
        let registry = actors_views::Registries { extension_log_path: files.extension_log_path.clone(), ..Default::default() };
        Self {
            stream,
            events,
            files,
            clipboard: String::new(),
            reader: Default::default(),
            outgoing: 0,
            incoming: 0,
            sequence: 0,
            commands: Default::default(),
            activating: Default::default(),
            editor: Default::default(),
            views: Default::default(),
            trust: Default::default(),
            zed_extensions: Default::default(),
            tasks: Default::default(),
            debug: Default::default(),
            terminals: Default::default(),
            workbench: Default::default(),
            registry,
        }
    }

    fn send(&mut self, data: Vec<u8>) -> Result<()> {
        self.outgoing += 1;
        let mut bytes = Vec::new();
        frame::encode_frame(
            &Frame {
                kind: FrameType::Regular,
                id: self.outgoing,
                ack: self.incoming,
                data,
            },
            &mut bytes,
        );
        self.stream.write_all(&bytes)?;
        Ok(())
    }

    fn receive(&mut self) -> Result<Option<Vec<u8>>> {
        loop {
            if let Some(frame) = self.reader.next_frame()? {
                if frame.kind != FrameType::Regular {
                    continue;
                }
                ensure!(
                    frame.id == self.incoming.wrapping_add(1),
                    "out-of-order extension host message"
                );
                self.incoming = frame.id;
                let mut bytes = Vec::new();
                frame::encode_frame(
                    &Frame {
                        kind: FrameType::Ack,
                        id: 0,
                        ack: self.incoming,
                        data: Vec::new(),
                    },
                    &mut bytes,
                );
                self.stream.write_all(&bytes)?;
                return Ok(Some(frame.data));
            }
            let mut bytes = [0u8; 65536];
            match self.stream.read(&mut bytes) {
                Ok(0) => anyhow::bail!("host disconnected"),
                Ok(n) => self.reader.push(&bytes[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) =>
                {
                    return Ok(None)
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn request(&mut self, proxy: &str, method: &str, args: Vec<Value>) -> Result<u32> {
        let index = proxy_ids::PROXY_NAMES
            .iter()
            .position(|&name| name == proxy)
            .ok_or_else(|| anyhow!("unknown extension proxy {proxy}"))?;
        self.sequence += 1;
        self.send(rpc::encode(&Message::Request {
            req: self.sequence,
            rpc_id: (index + 1) as u8,
            method: method.to_owned(),
            args: args.into_iter().map(Arg::from_value).collect(),
            cancellable: (proxy == "ExtHostDecorations" && method == "$provideDecorations")
                || (proxy == "ExtHostTreeViews" && matches!(method, "$handleDrag" | "$handleDrop" | "$resolve"))
                || (proxy == "ExtHostDebugService" && matches!(method, "$provideDebugConfigurations" | "$resolveDebugConfiguration" | "$resolveDebugConfigurationWithSubstitutedVariables"))
                || (proxy == "ExtHostLanguageFeatures" && method.starts_with("$provide"))
                || (proxy == "ExtHostWebviewViews" && method == "$resolveWebviewView"),
        }))?;
        Ok(self.sequence)
    }

    fn start(&mut self, init: Value, folder: Value, light: bool, commands: &mpsc::Receiver<Value>) -> Result<Vec<Value>> {
        let mut queued = Vec::new();
        self.stream
            .set_read_timeout(Some(Duration::from_secs(12)))?;
        ensure!(
            self.receive()?.as_deref() == Some(&[2][..]),
            "missing Ready handshake"
        );
        self.send(serde_json::to_vec(&init)?)?;
        ensure!(
            self.receive()?.as_deref() == Some(&[1][..]),
            "missing Initialized handshake"
        );
        for pkg in init["extensions"]["allExtensions"].as_array().into_iter().flatten() {
            self.editor.language_ids.extend(pkg["contributes"]["languages"].as_array().into_iter().flatten()
                .filter_map(|l| l["id"].as_str().map(str::to_owned)));
        }
        self.request("ExtHostLanguages", "$acceptLanguageIds", vec![json!(self.editor.language_ids)])?;
        let config=self.files.configuration(&init);
        self.workbench.defaults=config["defaults"].clone();
        self.workbench.configure_watchers(&config);
        self.request(
            "ExtHostConfiguration",
            "$initializeConfiguration",
            vec![config],
        )?;
        self.request(
            "ExtHostWorkspace",
            "$initializeWorkspace",
            vec![folder, json!(1), json!(false)],
        )?;
        self.request(
            "ExtHostFileSystemInfo",
            "$acceptProviderInfos",
            vec![
                json!({"$mid":1,"scheme":"file","path":"/dummy"}),
                json!(if cfg!(windows) { 2 } else { 1026 }),
            ],
        )?;
        self.request(
            "ExtHostTelemetry",
            "$initializeTelemetryLevel",
            vec![json!(0), json!(false), json!({"usage":false,"error":false})],
        )?;
        self.request(
            "ExtHostEditorTabs",
            "$acceptEditorTabModel",
            vec![json!([{"isActive":true,"viewColumn":0,"groupId":0,"tabs":[]}])],
        )?;
        if !self.files.terminal_env.is_empty() {
            self.request("ExtHostTerminalService", "$initEnvironmentVariableCollections", vec![self.files.terminal_env.serialized()])?;
            self.emit(Event::TerminalEnvironment { root: self.files.root().into(), collections: self.files.terminal_env.clone() });
        }
        self.request("ExtHostTheming","$onColorThemeChange",vec![json!(if light {"light"} else {"dark"})])?;
        let start = self.request("ExtHostExtensionService","$startExtensionHost",vec![json!({"versionId":1,"toRemove":[],"toAdd":[],"addActivationEvents":{},"myToRemove":[],"myToAdd":[]})])?;
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        self.stream
            .set_read_timeout(Some(Duration::from_millis(50)))?;
        loop {
            while let Some(reply) = self.files.next_reply() {
                self.send(rpc::encode(&reply))?;
            }
            ensure!(
                std::time::Instant::now() < deadline,
                "extension host start timed out"
            );
            // Activation may itself await consent. Preserve document/command ordering until Ready.
            for input in commands.try_iter().take(32) {
                match input["type"].as_str() {
                    Some("terminal_status") => self.terminal_status(&input)?,
                    _ if self.debug_input(&input)? => {}
                    Some("task_status" | "quick_pick_response" | "input_box_response" | "cancel_progress" | "webview_message" | "save_result" | "dialog_response" | "tab_operations" | "tab_close_response") => {
                        if !self.workbench_input(&input)? { self.view_message(input)?; }
                    }
                    Some("shutdown") => anyhow::bail!("host stopped during activation"),
                    _ => queued.push(input),
                }
            }
            let Some(data) = self.receive()? else {
                continue;
            };
            let msg = rpc::decode(&data)?;
            if matches!(msg,Message::ReplyOk {req,..} if req == start) {
                break;
            }
            if let Message::ReplyErr { req, error } = &msg {
                if *req == start {
                    anyhow::bail!("start failed: {error:?}");
                }
            }
            self.route(msg)?;
        }
        self.stream.set_read_timeout(None)?;
        self.emit(Event::Ready);
        Ok(queued)
    }

    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
    }

    fn route(&mut self, msg: Message) -> Result<()> {
        match msg {
            Message::Request {
                req,
                rpc_id,
                method,
                args,
                ..
            } => {
                self.send(rpc::encode(&Message::Acknowledged { req }))?;
                let proxy = proxy_ids::PROXY_NAMES
                    .get(usize::from(rpc_id).wrapping_sub(1))
                    .copied()
                    .unwrap_or_default();
                if self.files.dispatch(req, proxy, &method, &args)? { return Ok(()); }
                if actors_core::dispatch(self, req, proxy, &method, &args)? { return Ok(()); }
                if self.dispatch_view_actor(req, proxy, &method, &args)? { return Ok(()); }
                let args: Vec<Value> = args
                    .into_iter()
                    .map(|a| match a {
                        Arg::Json(v) | Arg::JsonWithBuffers { json: v, .. } => v,
                        _ => Value::Null,
                    })
                    .collect();
                if proxy == "MainThreadLanguages" && method == "$computeFullSyntaxHighlighting" {
                    let colors = self.workbench.syntax_colors.clone();
                    return self.files.queue_text_job(req, move || {
                        let source = args.first().and_then(Value::as_str).ok_or_else(|| anyhow!("Expected source text"))?;
                        let language = args.get(1).and_then(Value::as_str).unwrap_or_default();
                        crate::syntax::highlight(source, language, &colors).map(Reply::Json)
                    });
                }
                if proxy == "MainThreadTextEditors" && method == "$getDiffInformation" {
                    let job = args.first().and_then(Value::as_str).and_then(|id| self.editor.saved_diff(id));
                    return self.files.queue_document_diff(req, job);
                }
                if proxy == "MainThreadDocumentDiff" && method == "$computeDocumentDiff" {
                    let job = document_diff::Comparison::new(&self.editor, &args);
                    return self.files.queue_document_diff(req, job);
                }
                if self.virtual_request(req, proxy, &method, &args)? { return Ok(()); }
                if matches!(
                    (proxy, method.as_str()),
                    ("MainThreadDocuments", "$tryOpenDocument")
                        | ("MainThreadTextEditors", "$tryShowTextDocument")
                ) {
                    let response = match self
                        .document_request(&method, args.first().unwrap_or(&Value::Null), args.get(1))
                    {
                        Ok(value) => Message::ReplyOk { req, value },
                        Err(error) => Message::ReplyErr {
                            req,
                            error: Some(
                                json!({"$isError":true,"name":"Error","message":error.to_string(),"stack":""}),
                            ),
                        },
                    };
                    self.send(rpc::encode(&response))?;
                    return Ok(());
                }
                if proxy == "MainThreadTextEditors" && method == "$trySetOptions" {
                    self.set_editor_options(&args)?;
                    return self.send(rpc::encode(&Message::ReplyOk {req, value: Reply::Empty}));
                }
                if proxy == "MainThreadLanguages" && method == "$changeLanguage" {
                    let reply = match self.change_document_language(&args) {
                        Ok(()) => Message::ReplyOk { req, value: Reply::Empty },
                        Err(error) => Message::ReplyErr { req, error: Some(json!({"$isError":true,"name":"Error","message":error.to_string(),"stack":""})) },
                    };
                    return self.send(rpc::encode(&reply));
                }
                if proxy == "MainThreadDebugService" { return self.debug_request(req, &method, &args); }
                if proxy == "MainThreadTask" && self.task_request(req, &method, &args)? { return Ok(()); }
                if self.view_teardown(proxy, &method, &args)? {
                    self.send(rpc::encode(&Message::ReplyOk { req, value: Reply::Empty }))?;
                    return Ok(());
                }
                if self.workbench_request(req,proxy,&method,&args)? {return Ok(());}
                if self.views.hold(req, proxy, &method, &args, &self.events) {
                    return Ok(());
                }
                if matches!(
                    (proxy, method.as_str()),
                    ("MainThreadBulkEdits", "$tryApplyWorkspaceEdit")
                        | (
                            "MainThreadTextEditors",
                            "$tryApplyEdits" | "$tryInsertSnippet"
                        )
                ) {
                    if let Some(edits) = self.editor.prepare_edits(&method, &args) {
                        self.emit(Event::WorkspaceEdits {
                            request_id: req,
                            edits,
                        });
                    } else {
                        self.send(rpc::encode(&Message::ReplyOk {
                            req,
                            value: Reply::Json(json!(false)),
                        }))?;
                    }
                    return Ok(());
                }
                let result = self.serve_request(proxy, &method, &args);
                self.send(rpc::encode(&Message::ReplyOk { req, value: result }))?;
            }
            Message::ReplyOk { req, value } => {
                let result = match value {
                    Reply::Json(data) | Reply::JsonWithBuffers { json: data, .. } => data,
                    _ => Value::Null,
                };
                if self.debug_reply(req, &result, false)? { return Ok(()); }
                if self.virtual_reply(req, &result)? { return Ok(()); }
                if self.terminal_start_reply(req, result.is_object())? { return Ok(()); }
                if self.task_start_reply(req, false)? || self.task_reply(req, &result)? { return Ok(()); }
                if self.workbench_reply(req,&result,false)? {return Ok(());}
                self.view_resolved(req, false);
                self.view_activated(req)?;
                self.editor_response(req, result)?;
                if let Some((command, args)) = self.activating.remove(&req) {
                    if self.commands.contains(&command) {
                        self.request(
                            "ExtHostCommands",
                            "$executeContributedCommand",
                            args,
                        )?;
                    } else {
                        self.emit(Event::Log {
                            level: "error".into(),
                            message: format!("Unregistered extension command: {command}"),
                        });
                    }
                }
            }
            Message::Cancel { req } => {
                self.cancel_debug(req)?;
                self.cancel_task_request(req);
                self.trust.cancel(req);
                self.workbench.cancel_request(req);
                self.files.cancel(req);
                if self.views.cancel_prompt(req) {
                    self.send(rpc::encode(&Message::ReplyOk { req, value: Reply::Json(Value::Null) }))?;
                }
            }
            Message::ReplyErr { req, error } => {
                if self.debug_reply(req, &Value::Null, true)? { return Ok(()); }
                if self.virtual_reply(req, &Value::Null)? { return Ok(()); }
                if self.terminal_start_reply(req, true)? { return Ok(()); }
                if self.task_start_reply(req, true)? || self.task_reply(req, &Value::Null)? { return Ok(()); }
                if self.workbench_reply(req,&Value::Null,true)? {return Ok(());}
                self.activating.remove(&req);
                self.view_resolved(req, true);
                self.editor_response(req, Value::Null)?;
                self.emit(Event::Log {
                    level: "error".into(),
                    message: format!("RPC {req}: {}", error.unwrap_or_default()["message"]),
                });
            }
            _ => {}
        }
        Ok(())
    }

    fn serve_request(&mut self, proxy: &str, method: &str, args: &[Value]) -> Reply {
        let arg = |i: usize| args.get(i).unwrap_or(&Value::Null);
        let text = |i| arg(i).as_str().unwrap_or_default().to_owned();
        if let Some(reply) = self.view_request(proxy, method, args) {
            return reply;
        }
        if let Some(reply) = self.editor_service(proxy, method, args) {
            return reply;
        }
        match (proxy, method) {
            ("MainThreadWindow", "$getInitialState") => {
                return Reply::Json(json!({"isFocused":true,"isActive":true}))
            }
            ("MainThreadCommands", "$executeCommand") => {
                let target = &arg(1)[0];
                match text(0).as_str() {
                    "setContext" | "_setContext" => self.emit(Event::ContextKey {
                        key: target.as_str().unwrap_or_default().into(), value: arg(1)[1].clone(),
                    }),
                    cmd if cmd.starts_with("workbench.view.extension.") || cmd.ends_with(".focus") => {
                        self.emit(Event::FocusView { command: cmd.to_owned() });
                    }
                    "workbench.action.openSettings" => self.emit(Event::OpenSettings {
                        query: target.as_str().unwrap_or_default().into(),
                    }),
                    "vscode.open" | "vscode.openWith" | "_workbench.open" | "_workbench.openWith" => {
                        if let Some(path) = editor::file_path(target) {
                            self.emit(Event::OpenFile { path });
                        }
                    }
                    _ => self.emit(Event::Log {
                        level: "warn".into(),
                        message: format!("Unsupported workbench command: {}", text(0)),
                    }),
                }
            }
            ("MainThreadClipboard", "$writeText") => {
                self.clipboard = text(0);
                self.emit(Event::ClipboardWrite {
                    text: self.clipboard.clone(),
                })
            }
            ("MainThreadClipboard", "$readText") => {
                return Reply::Json(Value::String(self.clipboard.clone()))
            }

            ("MainThreadWindow", "$openUri") => {
                let uri = text(1);
                let allowed = (uri.starts_with("https://") || uri.starts_with("http://"))
                    && !uri.contains(['\r', '\n', '"', '&', '|', '<', '>', '^', '%']);
                if allowed {
                    self.emit(Event::OpenExternal { uri });
                }
                return Reply::Json(json!(allowed));
            }
            ("MainThreadCommands", "$registerCommand") => {
                self.commands.insert(text(0));
                if !text(0).starts_with('_') {
                    self.emit(Event::CommandRegistered { command: text(0) });
                }
            }
            ("MainThreadCommands", "$unregisterCommand") => {
                self.commands.remove(&text(0));
            }
            ("MainThreadCommands", "$getCommands") => return Reply::Json(json!(self.commands)),
            (
                "MainThreadExtensionService",
                "$onDidActivateExtension" | "$onExtensionActivationError",
            ) => {
                self.emit(Event::Activated {
                    id: arg(0)["value"].as_str().unwrap_or_default().to_owned(),
                    ok: method == "$onDidActivateExtension",
                    activation_ms: arg(1).as_u64().and_then(|load| load.checked_add(arg(2).as_u64()?))
                        .and_then(|total| total.checked_add(arg(3).as_u64()?)),
                    error: arg(1)["message"].as_str().map(str::to_owned),
                });
            }
            ("MainThreadMessageService", "$showMessage") => self.emit(Event::Notification {
                level: match arg(0).as_u64() {
                    Some(3) => "error",
                    Some(2) => "warn",
                    _ => "info",
                }
                .into(),
                message: text(1),
            }),
            ("MainThreadErrors", "$onUnexpectedError") => self.emit(Event::Log {
                level: "error".into(),
                message: arg(0)["message"].to_string(),
            }),
            (_, "$getAccounts" | "$getTools" | "$selectChatModels") => {
                return Reply::Json(json!([]))
            }
            _ => {}
        }
        Reply::Empty
    }

    fn serve(&mut self, commands: mpsc::Receiver<Value>, queued: Vec<Value>) -> Result<()> {
        // Like RSCode's Inbox, one wakeup source serves the socket, editor and completed searches.
        enum Input {
            Command(Value),
            Host(Frame),
            Closed,
            Files,
            #[cfg(windows)]
            Power(power::PowerEvent),
        }
        let (send, inbox) = mpsc::sync_channel(32);
        #[cfg(windows)]
        let _power_events = {
            let sink = send.clone();
            let listener: std::sync::Arc<dyn Fn(power::PowerEvent) + Send + Sync> =
                std::sync::Arc::new(move |event| { let _ = sink.try_send(Input::Power(event)); });
            power::watch(&listener);
            listener
        };
        let inputs = send.clone();
        std::thread::Builder::new()
            .name("nakroth-host-commands".into())
            .spawn(move || {
                for command in queued.into_iter().chain(commands) {
                    if inputs.send(Input::Command(command)).is_err() {
                        return;
                    }
                }
                let _ = inputs.send(Input::Command(json!({"type":"shutdown"})));
            })?;
        let mut stream = self.stream.try_clone()?;
        let mut reader = std::mem::take(&mut self.reader);
        let data = send.clone();
        std::thread::Builder::new()
            .name("nakroth-host-reader".into())
            .spawn(move || {
                let mut bytes = vec![0; 65536];
                loop {
                    match reader.next_frame() {
                        Ok(Some(frame)) => {
                            if frame.kind == FrameType::Regular
                                && data.send(Input::Host(frame)).is_err()
                            {
                                return;
                            }
                        }
                        Ok(None) => match stream.read(&mut bytes) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => reader.push(&bytes[..n]),
                        },
                        Err(_) => break,
                    }
                }
                let _ = data.send(Input::Closed);
            })?;
        self.files.set_waker(move || {
            let _ = send.send(Input::Files);
        });
        loop {
            while let Some(reply) = self.files.next_reply() {
                self.send(rpc::encode(&reply))?;
            }
            let msg = match inbox.recv()? {
                Input::Host(frame) => {
                    ensure!(
                        frame.id == self.incoming.wrapping_add(1),
                        "out-of-order extension host message"
                    );
                    self.incoming = frame.id;
                    let mut bytes = Vec::new();
                    frame::encode_frame(
                        &Frame {
                            kind: FrameType::Ack,
                            id: 0,
                            ack: self.incoming,
                            data: Vec::new(),
                        },
                        &mut bytes,
                    );
                    self.stream.write_all(&bytes)?;
                    self.route(rpc::decode(&frame.data)?)?;
                    continue;
                }
                #[cfg(windows)]
                Input::Power((method, args)) => { self.request("ExtHostPower", method, args)?; continue; }
                Input::Files => continue,
                Input::Closed => return Ok(()),
                Input::Command(msg) => msg,
            };
            if self.debug_input(&msg)? || self.workbench_input(&msg)? {continue;}
            match msg["type"].as_str().unwrap_or_default() {
                "terminal_status" => self.terminal_status(&msg)?,
                "shutdown" => return self.send(vec![3]),
                "edits_applied" => {
                    if let Some(req) = msg["request_id"]
                        .as_u64()
                        .and_then(|n| u32::try_from(n).ok())
                    {
                        self.send(rpc::encode(&Message::ReplyOk {
                            req,
                            value: Reply::Json(json!(msg["ok"] == true)),
                        }))?;
                    }
                }
                "execute_command" => {
                    let command = msg["command"].as_str().unwrap_or_default();
                    let mut args = vec![json!(command)];
                    args.extend(msg["args"].as_array().into_iter().flatten().cloned());
                    if self.commands.contains(command) {
                        self.request("ExtHostCommands", "$executeContributedCommand", args)?;
                    } else {
                        let id = self.request(
                            "ExtHostExtensionService",
                            "$activateByEvent",
                            vec![json!(format!("onCommand:{command}")), json!(0)],
                        )?;
                        self.activating.insert(id, (command.into(), args));
                    }
                }
                "open_webview_view"
                | "webview_visibility"
                | "webview_message"
                | "close_webview"
                | "input_box_response"
                | "quick_pick_response" => self.view_message(msg)?,
                _ => self.editor_message(msg)?,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upstream_editor_command_completion_hover_and_document_updates() {
        let root = std::env::temp_dir().join(format!("nk-host-editor-{}", uuid::Uuid::new_v4()));
        let ext = root.join("fixture");
        std::fs::create_dir_all(&ext).unwrap();
        let main = ext.join("extension.js");
        std::fs::write(ext.join("package.json"),r#"{"name":"demo","publisher":"test","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.90.0"},"activationEvents":["onLanguage:rust"],"contributes":{"commands":[{"command":"test.edit","title":"Edit"}]}}"#).unwrap();
        std::fs::write(&main,r#"const v=require('vscode');
exports.activate=ctx=>{
 ctx.subscriptions.push(v.commands.registerTextEditorCommand('test.edit',(editor,edit)=>{
    edit.replace(editor.selection,'done');
    v.window.showInformationMessage(editor.document.getText()+' '+editor.selection.active.character);
 }));
 ctx.subscriptions.push(v.languages.registerInlineCompletionItemProvider('rust',{provideInlineCompletionItems(){return [new v.InlineCompletionItem('world')]}}));
 ctx.subscriptions.push(v.languages.registerDocumentSymbolProvider('rust',{provideDocumentSymbols(){return [new v.DocumentSymbol('demo','details',v.SymbolKind.Function,new v.Range(0,0,0,5),new v.Range(0,0,0,5))]}}));
 ctx.subscriptions.push(v.languages.registerCodeActionsProvider('rust',{provideCodeActions(doc){const a=new v.CodeAction('Fix demo',v.CodeActionKind.QuickFix);a.edit=new v.WorkspaceEdit();a.edit.replace(doc.uri,new v.Range(0,0,0,1),'H');return [a]}}));
 const diags = v.languages.createDiagnosticCollection('fixture');
 diags.set(v.window.activeTextEditor.document.uri,[new v.Diagnostic(new v.Range(0,0,0,1),'test diagnostic',v.DiagnosticSeverity.Warning)]);
 ctx.subscriptions.push(v.languages.registerCompletionItemProvider('rust',{provideCompletionItems(){return [new v.CompletionItem('hello',v.CompletionItemKind.Function)]}}));
 ctx.subscriptions.push(v.languages.registerHoverProvider('rust',{provideHover(doc){return new v.Hover('doc '+doc.getText())}}));
};"#).unwrap();
        let (input, rx) = mpsc::sync_channel(16);
        let (events, out) = mpsc::sync_channel(128);
        let mut child = spawn(
            &root.join("cache"),
            &root,
            &[("test.demo".into(), ext, main)],
            rx,
            events,
        )
        .unwrap();
        let path = root.join("main.rs");
        for event in [
            json!({"type":"open_document","path":path,"language_id":"rust","text":"old"}),
            json!({"type":"change_document","path":path,"language_id":"rust","text":"hello"}),
            json!({"type":"focus_document","path":path,"selections":[[0,1,0,4]]}),
            json!({"type":"execute_command","command":"test.edit"}),
            json!({"type":"request_inline_completions","path":path,"request_id":"inl-1","line":0,"character":4}),
            json!({"type":"request_document_symbols","path":path,"request_id":"sym-1"}),
            json!({"type":"request_code_actions","path":path,"request_id":"act-1","line":0,"character":4}),
            json!({"type":"request_completions","path":path,"request_id":"cmp-1","line":0,"character":4}),
            json!({"type":"request_hover","path":path,"request_id":"hov-2","line":0,"character":4}),
        ] {
            input.send(event).unwrap();
        }
        let mut passed = [false; 8];
        for _ in 0..64 {
            match out.recv_timeout(Duration::from_secs(5)) {
                Ok(Event::Notification { message, .. }) => passed[0] = message == "hello 4",
                Ok(Event::WorkspaceEdits { edits, request_id }) => {
                    passed[1] = edits
                        .iter()
                        .any(|e| e.start_char == 1 && e.end_char == 4 && e.new_text == "done");
                    input
                        .send(
                            json!({"type":"edits_applied","request_id":request_id,"ok":passed[1]}),
                        )
                        .unwrap();
                }
                Ok(Event::CompletionsResult { items, .. }) => {
                    passed[2] = items.iter().any(|e| e.label == "hello")
                }
                Ok(Event::HoverResult { contents, .. }) => {
                    passed[3] = contents.contains("doc hello")
                }
                Ok(Event::InlineCompletionsResult { text, .. }) => passed[4] = text == "world",
                Ok(Event::DocumentSymbolsResult { symbols, .. }) => {
                    passed[5] = symbols.iter().any(|s| s.name == "demo")
                }
                Ok(Event::CodeActionsResult { actions, .. }) => {
                    passed[6] = actions
                        .iter()
                        .any(|a| a.title == "Fix demo" && a.edits.iter().any(|e| e.new_text == "H"))
                }
                Ok(Event::Diagnostics { items, .. }) => {
                    passed[7] = items
                        .iter()
                        .any(|d| d.message == "test diagnostic" && d.severity == "warning")
                }
                Ok(event) => eprintln!("{event:?}"),
                Err(_) => break,
            }
            if passed.iter().all(|b| *b) {
                break;
            }
        }
        drop(input);
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(root);
        assert_eq!(passed, [true; 8]);
    }

    #[test]
    fn rscode_power_and_github_requests_have_typed_replies() {
        let root = tempfile::tempdir().unwrap();
        let mut service = workspace::Services::new(root.path(), root.path().into(), &[], None).unwrap();
        let mut ask = |actor, method, args: Vec<Arg>| {
            assert!(service.dispatch(3, actor, method, &args).unwrap(), "unhandled {actor}.{method}");
            match service.next_reply() {
                Some(Message::ReplyOk { value: Reply::Json(value), .. }) => value,
                Some(Message::ReplyOk { value: Reply::Empty, .. }) => Value::Null,
                other => panic!("unexpected reply: {other:?}"),
            }
        };
        assert!(ask("MainThreadPower", "$getSystemIdleTime", vec![]).is_u64());
        assert!(ask("MainThreadPower", "$isOnBatteryPower", vec![]).is_boolean());
        let handle = || vec![Arg::Json(json!(2))];
        assert_eq!(ask("MainThreadGitHub", "$getAnonymousClient", handle())["kind"], "ok");
        assert_eq!(ask("MainThreadGitHub", "$getAnonymousClient", handle())["kind"], "error");
        assert_eq!(ask("MainThreadGitHub", "$getClient", handle())["error"]["code"], "authentication");
        ask("MainThreadGitHub", "$releaseClient", handle());
        assert_eq!(ask("MainThreadGitHub", "$getGist", handle())["error"]["code"], "disposed");
    }

    #[test]
    fn webview_assets_keep_module_directory_and_query() {
        let raw = r#"<script type="module" nonce="a" src="https://file%2B.vscode-resource.vscode-cdn.net/c%3A/ext/webview/index.js?retry=1"></script>"#;
        let html = super::views::rewrite_webview_resources(raw);
        assert!(html.contains("/webview/index.js?retry=1"), "{html}");
        assert!(html.contains("nonce=\"a\""));
    }

    #[test]
    fn encoded_vscode_resource_urls_are_rewritten() {
        let html = r#"<html><script src="https://file%2B.vscode-resource.vscode-cdn.net/c%3A/Users/demo/panel.js"></script></html>"#;
        let rewritten = super::views::rewrite_webview_resources(html);
        assert!(rewritten.contains("./__nakroth_asset/C%3A/Users/demo/panel.js"), "{rewritten}");
    }

    fn panel_get(url: &str, asset: &str) -> String {
        use std::io::{Read, Write};
        let (host, prefix) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut stream = std::net::TcpStream::connect(host).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(stream, "GET /{prefix}{asset} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[test]
    fn installed_extension_resolves_webview_resources() {
        let Some(folder) = std::env::var_os("NAKROTH_TEST_WEBVIEW_EXTENSION") else { return };
        let ext = PathBuf::from(folder);
        let package: Value = serde_json::from_slice(&std::fs::read(ext.join("package.json")).unwrap()).unwrap();
        let id = format!("{}.{}", package["publisher"].as_str().unwrap(), package["name"].as_str().unwrap());
        let main = crate::resolve_main(&ext, package["main"].as_str().unwrap()).unwrap();
        let view = package["contributes"]["views"].as_object().unwrap().values().filter_map(Value::as_array)
            .flatten().find(|v| v["type"] == "webview").unwrap();
        let root = tempfile::tempdir().unwrap();
        let (input, rx) = mpsc::sync_channel(16);
        let (events, out) = mpsc::sync_channel(512);
        let mut child = spawn(&root.path().join("cache"), root.path(), &[(id.clone(),ext.clone(),main)], rx, events).unwrap();
        input.send(json!({"type":"open_webview_view","view_id":view["id"],"title":view["name"]})).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let mut owner = String::new();
        let mut page = String::new();
        let mut options = Value::Null;
        while std::time::Instant::now() < deadline {
            match out.recv_timeout(Duration::from_millis(500)) {
                Ok(Event::WebviewOpen {owner:found,..}) => owner = found,
                Ok(Event::WebviewMeta {field, value, ..}) if field == "options" => options = value,
                Ok(Event::WebviewHtml {html,..}) if !html.is_empty() => { page = html; break; }
                Ok(Event::Log {message,..}) => assert!(!message.contains("@vscode/spdlog")),
                Ok(Event::Activated {ok:false,..}) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
        }
        drop(input);
        let _ = child.kill(); let _ = child.wait();
        assert!(owner.eq_ignore_ascii_case(&id), "extension did not own the view");
        assert!(!page.is_empty(), "no HTML delivered by the provider");
        let server = crate::webview_host::WebviewBridgeServer::start("installed".into(),id,page,uuid::Uuid::new_v4().simple().to_string(),vec![ext]).unwrap();
        server.set_options(&options);
        let html = panel_get(&server.url, "");
        let mut assets = std::collections::BTreeSet::new();
        for fragment in html.split("./__nakroth_asset/").skip(1) {
            let path = fragment.split(['\'', '"', '<', '>', ' ']).next().unwrap();
            if path.ends_with(".js") || path.ends_with(".css") { assets.insert(path); }
        }
        assert!(!assets.is_empty(), "no JS or CSS paths in the generated HTML");
        for path in assets {
            let reply = panel_get(&server.url, &format!("__nakroth_asset/{path}"));
            eprintln!("asset {} status {} bytes {}", path.rsplit('/').next().unwrap(), reply.lines().next().unwrap_or_default(), reply.len());
            assert!(reply.starts_with("HTTP/1.1 200 OK"));
        }
    }

    #[test]
    fn panel_delivers_module_imports_fonts_and_queued_messages() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Demo + test");
        let dir = root.join("webview");
        std::fs::create_dir_all(dir.join("fonts")).unwrap();
        std::fs::write(dir.join("index.js"), "import './math.js'").unwrap();
        std::fs::write(dir.join("math.js"), "export default 42").unwrap();
        std::fs::write(dir.join("fonts/test.woff2"), "FONT").unwrap();
        std::fs::write(temp.path().join("private.txt"), "private").unwrap();
        let path = uri(&dir.join("index.js"))["path"].as_str().unwrap().replace(' ', "%20");
        let html = views::rewrite_webview_resources(&format!(r#"<html><head><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'nonce-test'"></head><body><template><script nonce="test" type="module" src="https://file%2B.vscode-resource.vscode-cdn.net{path}?retry=1"></script></template></body></html>"#));
        let server = crate::webview_host::WebviewBridgeServer::start("fixture".into(), "demo".into(), String::new(), uuid::Uuid::new_v4().simple().to_string(), vec![root]).unwrap();
        server.push_host_message(json!({"init":true}));
        server.set_html(html);
        let page = panel_get(&server.url, "");
        assert_eq!(server.take_outbound().messages, [json!({"init":true})]);
        server.set_html("<p>new</p>".into());
        let payload = json!({"__nakroth_reload":true});
        server.push_host_message(payload.clone());
        assert!(server.take_outbound().reload);
        let next = server.take_outbound();
        assert!(!next.reload);
        assert_eq!(next.messages, [payload]);
        let src = page.split("src=\"./").nth(1).unwrap().split('"').next().unwrap();
        let folder = src.rsplit_once('/').unwrap().0;
        assert!(panel_get(&server.url, src).ends_with("import './math.js'"));
        assert!(panel_get(&server.url, &format!("{folder}/math.js")).ends_with("export default 42"));
        assert!(panel_get(&server.url, &format!("{folder}/fonts/test.woff2")).ends_with("FONT"));
        assert!(panel_get(&server.url, &format!("{folder}/../../private.txt")).starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn full_actor_surface_replies_and_webview_resource_loads() {
        let root = std::env::temp_dir().join(format!("nk-actors-{}", uuid::Uuid::new_v4()));
        let ext = root.join("fixture");
        std::fs::create_dir_all(&ext).unwrap();
        let asset = ext.join("panel.js");
        std::fs::write(&asset, "window.__nak_asset = 1").unwrap();
        let main = ext.join("extension.js");
        std::fs::write(ext.join("package.json"), r#"{"publisher":"test","name":"actors","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.95.0"},"contributes":{"commands":[{"command":"test.actors","title":"Actors"}]}}"#).unwrap();
        std::fs::write(&main, "const v=require('vscode');\nexports.activate=ctx=>ctx.subscriptions.push(v.commands.registerCommand('test.actors',async()=>{\n const results=[];\n try {\n   await v.workspace.findFiles('**/*.js');\n   await v.commands.executeCommand('workbench.action.openSettings','editor.fontSize');\n   const panel=v.window.createWebviewPanel('demo','Demo',1,{enableScripts:true,localResourceRoots:[v.Uri.file(__dirname)]});\n   panel.webview.html='<html><head><meta http-equiv=\"Content-Security-Policy\" content=\"default-src none; script-src https://file+.vscode-resource.vscode-cdn.net;\"></head><body><script src=\"'+panel.webview.asWebviewUri(v.Uri.file(__dirname+'/panel.js'))+'\"></script></body></html>';\n   results.push('panel:'+panel.webview.html.includes('vscode-resource'));\n   const ok=await v.window.showSaveDialog({defaultUri:v.Uri.file(__dirname+'/out.txt')});\n   results.push('dialog:'+(ok===undefined));\n   await v.window.showInformationMessage(results.join('|'));\n } catch(e){ await v.window.showErrorMessage(String(e)); }\n}));\n").unwrap();
        let (input, rx) = mpsc::sync_channel(16);
        let (events, out) = mpsc::sync_channel(128);
        let mut child = spawn(&root.join("cache"), &root, &[("test.actors".into(), ext, main)], rx, events).unwrap();
        let start = std::time::Instant::now();
        while !matches!(out.recv_timeout(Duration::from_secs(12)).unwrap(), Event::Ready) && start.elapsed().as_secs() < 12 {}
        input.send(json!({"type":"execute_command","command":"test.actors"})).unwrap();
        let mut seen_html = String::new();
        let mut options = Value::Null;

        let mut result = String::new();
        while start.elapsed().as_secs() < 15 && !(seen_html.contains("__nakroth_asset/") && !result.is_empty()) {
            match out.recv_timeout(Duration::from_millis(200)) {
                Ok(Event::FileDialog {request, save, ..}) => {
                    assert!(save);
                    input.send(json!({"type":"dialog_response","request_id":request,"paths":[]})).unwrap();
                }
                Ok(Event::WebviewMeta {field, value, ..}) if field == "options" => options = value,
                Ok(Event::WebviewHtml { html, .. }) => {
                    seen_html = html.clone();

                    let server = crate::webview_host::WebviewBridgeServer::start(
                        "probe".into(), "Demo".into(), html,
                        uuid::Uuid::new_v4().simple().to_string(), vec![root.clone()]).unwrap();
                    server.set_options(&options);
                    let page = panel_get(&server.url, "");
                    assert!(page.contains("window.acquireVsCodeApi"));
                    let src = page.split("src=\"./").nth(1).unwrap().split('"').next().unwrap();
                    let script = panel_get(&server.url, src);
                    assert!(script.starts_with("HTTP/1.1 200 OK"), "{script}");
                    assert!(script.ends_with("window.__nak_asset = 1"));
                }
                Ok(Event::Notification { message, .. }) => result = message,
                _ => {}
            }
        }
        assert_eq!(result, "panel:true|dialog:true");
        assert!(seen_html.contains("__nakroth_asset/"), "resource url not rewritten");
        drop(input);
        let _ = child.kill(); let _ = child.wait();
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn upstream_host_executes_real_vscode_api_command() {
        let root = std::env::temp_dir().join(format!("nk-upstream-{}", uuid::Uuid::new_v4()));
        let ext = root.join("fixture");
        std::fs::create_dir_all(&ext).unwrap();
        let main = ext.join("extension.js");
        std::fs::write(ext.join("package.json"),r#"{"name":"demo","publisher":"test","version":"1.0.0","main":"./extension.js","engines":{"vscode":"^1.90.0"},"contributes":{"commands":[{"command":"test.greet","title":"Test"}]}}"#).unwrap();
        std::fs::write(&main,r#"const v=require('vscode');exports.activate=ctx=>ctx.subscriptions.push(v.commands.registerCommand('test.greet',()=>v.window.showInformationMessage(v.version+' '+v.env.appName+' '+typeof v.workspace.registerNotebookSerializer)));"#).unwrap();
        let (input, rx) = mpsc::sync_channel(16);
        let (events, out) = mpsc::sync_channel(128);
        let mut child = spawn(
            &root.join("cache"),
            &root,
            &[("test.demo".into(), ext, main)],
            rx,
            events,
        )
        .unwrap();
        input
            .send(json!({"type":"execute_command","command":"test.greet"}))
            .unwrap();
        let mut result = String::new();
        for _ in 0..64 {
            match out.recv_timeout(Duration::from_secs(15)) {
                Ok(Event::Notification { message, .. }) => {
                    result = message;
                    break;
                }
                Ok(event) => eprintln!("{event:?}"),
                Err(_) => break,
            }
        }
        drop(input);
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(root);
        assert_eq!(result, "1.151.0 Nakroth function");
    }
}
