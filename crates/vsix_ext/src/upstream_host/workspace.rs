// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/exthost/src/main_thread_workspace.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
// Storage and disk methods follow main_thread_storage.rs and main_thread_files.rs.
use super::*;
use sha2::{Digest, Sha256};
mod preferences;
#[cfg(windows)]
pub(crate) use preferences::extension_secret;
use std::fs;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub(super) fn workspace_id(root: &Path) -> String {
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    format!(
        "{:x}",
        Sha256::digest(canonical.as_os_str().as_encoded_bytes())
    )
}

struct Scope {
    root: PathBuf,
    allowed: Vec<PathBuf>,
    state: PathBuf,
    project: String,
    #[cfg(windows)]
    extensions: std::collections::HashSet<String>,
}
pub(super) struct Services {
    pub(super) extension_log_path: Option<PathBuf>,
    scope: Arc<Scope>,
    blockers: power::PowerSaveBlockers,
    github: std::collections::HashSet<u64>,
    pub(super) terminal_env: crate::environment_collection::EnvironmentCollections,
    send: mpsc::Sender<Message>,
    replies: mpsc::Receiver<Message>,
    searches: HashMap<u32, Arc<AtomicBool>>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/config/src/model.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
use serde_json::Map;
fn add_to_value_tree(
    root: &mut Map<String, Value>,
    key: &str,
    value: Value,
    conflict: &mut dyn FnMut(String),
) {
    let segments: Vec<&str> = key.split('.').collect();
    let (last, parents) = segments.split_last().expect("split yields one segment");
    let mut current = root;
    for (index, segment) in parents.iter().enumerate() {
        let child = current
            .entry(segment.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        match child {
            Value::Object(map) => current = map,
            other => {
                let at = parents[..=index].join(".");
                let found = if other.is_null() {
                    "null".to_owned()
                } else {
                    other.to_string()
                };
                conflict(format!("Ignoring {key} as {at} is {found}"));
                return;
            }
        }
    }
    current.insert(last.to_string(), value);
}

fn model(values: Map<String, Value>) -> Value {
    let mut contents = Map::new();
    let mut keys = Vec::new();
    for (key, value) in values {
        if key.is_empty() || key.starts_with('[') || key.split('.').count() > 64 {
            continue;
        }
        add_to_value_tree(&mut contents, &key, value, &mut |_| {});
        keys.push(key);
    }
    json!({"contents":contents,"keys":keys,"overrides":[]})
}

impl Services {
    pub(super) fn save_terminal_env(&self) -> std::io::Result<()> {
        let dir = self.scope.state.join(&self.scope.project);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("terminal-environment.json"), self.terminal_env.serialize_persistent())
    }

    pub(super) fn root(&self)->&Path { &self.scope.root }

    pub(super) fn configuration(&self, init: &Value) -> Value {
        let mut defaults = Map::new();
        for extension in init["extensions"]["allExtensions"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let config = &extension["contributes"]["configuration"];
            for section in config
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_else(|| std::slice::from_ref(config))
            {
                for (key, def) in section["properties"].as_object().into_iter().flatten() {
                    if let Some(value) = def.get("default") {
                        defaults.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        let path = self.scope.root.join(".vscode/settings.json");
        let project = fs::read_to_string(path)
            .ok()
            .and_then(|s| {
                serde_json::from_str::<Map<String, Value>>(&theme_core::strip_jsonc(
                    s.trim_start_matches('\u{feff}'),
                ))
                .ok()
            })
            .unwrap_or_default();
        let (user,project)=self.preference_model(project);
        let empty = model(Map::new());
        json!({"defaults":model(defaults),"policy":empty,"application":empty,"userLocal":user,"userRemote":empty,"workspace":project,"folders":[],"layout":empty,"configurationScopes":[]})
    }
}

fn respond(req: u32, result: Result<Reply>) -> Message {
    match result {
        Ok(value) => Message::ReplyOk { req, value },
        Err(err) => {
            let name = match err.downcast_ref::<std::io::Error>().map(|e| e.kind()) {
                Some(std::io::ErrorKind::NotFound) => "EntryNotFound (FileSystemError)",
                Some(std::io::ErrorKind::PermissionDenied) => "NoPermissions (FileSystemError)",
                _ => "Error",
            };
            Message::ReplyErr {
                req,
                error: Some(
                    json!({"$isError":true,"name":name,"message":err.to_string(),"stack":""}),
                ),
            }
        }
    }
}
impl Services {
    pub fn new(
        root: &Path,
        state: PathBuf,
        extensions: &[(String, PathBuf, PathBuf)],
        extension_log_path: Option<PathBuf>,
    ) -> Result<Self> {
        let (send, replies) = mpsc::channel();
        // Windows tempfile persistence needs extended paths for deeply nested storage.
        let state = state.canonicalize()?;
        let mut allowed = vec![root.canonicalize()?, state.clone()];
        allowed.extend(
            extensions
                .iter()
                .filter_map(|(_, dir, _)| dir.canonicalize().ok()),
        );
        let path = state.join(workspace_id(root)).join("terminal-environment.json");
        let mut terminal_env = crate::environment_collection::EnvironmentCollections::load(std::fs::read_to_string(path).ok().as_deref());
        terminal_env.retain_installed(&extensions.iter().map(|e| e.0.clone()).collect::<Vec<_>>());
        Ok(Self {
            terminal_env,
            blockers: Default::default(),
            github: Default::default(),
            scope: Arc::new(Scope {
                root: root.to_owned(),
                allowed,
                state,
                project: workspace_id(root),
                #[cfg(windows)]
                extensions: extensions.iter().map(|e|e.0.to_ascii_lowercase()).collect(),
            }),
            extension_log_path,
            send,
            replies,
            searches: Default::default(),
            wake: None,
        })
    }
    pub fn set_waker(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.wake = Some(Arc::new(wake));
    }
    pub(super) fn read_document(&self, resource: &Value) -> Result<String> {
        let Reply::Buffer(bytes) = self.scope.file_request("$readFile", resource, None)? else {
            anyhow::bail!("Not a file")
        };
        ensure!(!bytes.contains(&0), "Expected a text file");
        Ok(String::from_utf8(bytes)?
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n"))
    }

    pub(super) fn queue_document_diff(&mut self, req: u32, job: Option<document_diff::Comparison>) -> Result<()> {
        let Some(job) = job else {
            self.send.send(respond(req, Err(anyhow!("Diff requires two open documents up to 4 MiB each"))))?;
            return Ok(());
        };
        self.queue_text_job(req, move || job.run())
    }

    pub(super) fn queue_text_job(&mut self, req: u32, job: impl FnOnce() -> Result<Reply> + Send + 'static) -> Result<()> {
        if self.searches.len() >= 4 {
            self.send.send(respond(req, Err(anyhow!("Too many concurrent extension operations"))))?;
            return Ok(());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.searches.insert(req, cancel.clone());
        let send = self.send.clone();
        let wake = self.wake.clone();
        let started = std::thread::Builder::new().name("nakroth-extension-text".into()).spawn(move || {
            let result = if cancel.load(Ordering::Acquire) { Err(anyhow!("Canceled")) } else { job() };
            let result = if cancel.load(Ordering::Acquire) { Err(anyhow!("Canceled")) } else { result };
            let _ = send.send(respond(req, result));
            if let Some(wake) = wake { wake(); }
        });
        if let Err(error) = started { self.send.send(respond(req, Err(error.into())))?; }
        Ok(())
    }

    pub fn cancel(&mut self, req: u32) {
        if let Some(flag) = self.searches.get(&req) {
            flag.store(true, Ordering::Release);
        }
    }
    pub fn next_reply(&mut self) -> Option<Message> {
        let msg = self.replies.try_recv().ok()?;
        if let Message::ReplyOk { req, .. } | Message::ReplyErr { req, .. } = &msg {
            self.searches.remove(req);
        }
        Some(msg)
    }
    pub fn dispatch(&mut self, req: u32, proxy: &str, method: &str, args: &[Arg]) -> Result<bool> {
        let get = |index: usize| match args.get(index) {
            Some(Arg::Json(value)) => value,
            _ => &Value::Null,
        };
        let reply = match (proxy, method) {
            ("MainThreadLocalization", "$fetchBundleContents") => {
                let resource=get(0);
                editor::file_path(resource).map(PathBuf::from).filter(|p| p.file_name().and_then(|n|n.to_str()).is_some_and(|file|file.starts_with("bundle.l10n.") && file.ends_with(".json")))
                    .and_then(|path|path.canonicalize().ok()).filter(|p|self.scope.allowed.iter().skip(2).any(|root|p.starts_with(root)))
                    .ok_or_else(||anyhow!("Invalid extension bundle"))
                    .and_then(|path|{ensure!(fs::metadata(&path)?.len()<=4*1024*1024,"Translation bundle too large");Ok(Reply::Json(Value::String(fs::read_to_string(path)?)))})
            }
            ("MainThreadPower", _) => {
                let args = [get(0).clone()];
                power::request(&mut self.blockers, method, &args).map(Reply::Json).map_err(|e| anyhow!(e))
            }
            ("MainThreadGitHub", _) => {
                let handle = get(0).as_u64().unwrap_or_default();
                match method {
                    "$getAnonymousClient" => Ok(Reply::Json(if self.github.insert(handle) {
                        json!({"kind":"ok"})
                    } else { github::error("unknown", "Duplicate GitHub client handle") })),
                    "$releaseClient" => { self.github.remove(&handle); Ok(Reply::Empty) }
                    "$getClient" => Ok(Reply::Json(github::error("authentication", "GitHub session unavailable"))),
                    "$getGist" if self.github.contains(&handle) && self.searches.len() < 8 => {
                        let id = get(1).as_str().unwrap_or_default().to_owned();
                        let send = self.send.clone();
                        let wake = self.wake.clone();
                        let cancel = Arc::new(AtomicBool::new(false));
                        self.searches.insert(req, cancel.clone());
                        std::thread::spawn(move || {
                            let result = github::fetch_gist(&id);
                            let reply = if cancel.load(Ordering::Acquire) { Err(anyhow!("Canceled")) } else { Ok(Reply::Json(result)) };
                            let _ = send.send(respond(req, reply));
                            if let Some(wake) = wake { wake(); }
                        });
                        return Ok(true);
                    }
                    "$getGist" if self.github.contains(&handle) => Ok(Reply::Json(github::error("rateLimit", "Too many pending requests"))),
                    _ => Ok(Reply::Json(github::error("disposed", "GitHub client disposed"))),
                }
            }
            ("MainThreadWorkspace", "$startFileSearch" | "$checkExists") => {
                if self.searches.len() >= 8 {
                    self.send
                        .send(respond(req, Err(anyhow!("Too many pending searches"))))?;
                    return Ok(true);
                }
                let exists = method == "$checkExists";
                let options = get(1).clone();
                let folder = get(0).clone();
                let scope = self.scope.clone();
                let send = self.send.clone();
                let cancel = Arc::new(AtomicBool::new(false));
                self.searches.insert(req, cancel.clone());
                let wake = self.wake.clone();
                std::thread::spawn(move || {
                    let _ = send.send(respond(req, scope.search(folder, options, exists, &cancel)));
                    if let Some(wake) = wake {
                        wake();
                    }
                });
                return Ok(true);
            }
            ("MainThreadStorage", "$initializeExtensionStorage" | "$setValue") => self
                .scope
                .state_request(method, get(0) == true, get(1), get(2)),
            (
                "MainThreadFileSystem",
                "$readFile" | "$stat" | "$readdir" | "$writeFile" | "$mkdir",
            ) => self.scope.file_request(method, get(0), args.get(1)),
            ("MainThreadFileSystem", "$delete" | "$rename" | "$copy") => Err(anyhow!(
                "This operation requires an explicit workspace file action"
            )),
            _ => return Ok(false),
        };
        self.send.send(respond(req, reply))?;
        Ok(true)
    }
}
impl Drop for Services {
    fn drop(&mut self) {
        for flag in self.searches.values() {
            flag.store(true, Ordering::Release);
        }
    }
}

impl Scope {
    fn state_request(
        &self,
        method: &str,
        shared: bool,
        id: &Value,
        value: &Value,
    ) -> Result<Reply> {
        let id = id
            .as_str()
            .ok_or_else(|| anyhow!("Missing extension ID"))?
            .to_ascii_lowercase();
        ensure!(
            !id.is_empty()
                && id.len() < 240
                && id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c)),
            "Invalid extension ID"
        );
        let folder =
            self.state
                .join("mementos")
                .join(if shared { "global" } else { &self.project });
        let path = folder.join(format!("{id}.json"));
        if method == "$initializeExtensionStorage" {
            return match fs::read_to_string(path) {
                Ok(raw) => Ok(Reply::Json(Value::String(raw))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Reply::Empty),
                Err(e) => Err(e.into()),
            };
        }
        fs::create_dir_all(&folder)?;
        let mut temp = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer(&mut temp, value)?;
        temp.persist(path)?;
        Ok(Reply::Empty)
    }

    fn file_request(&self, method: &str, resource: &Value, data: Option<&Arg>) -> Result<Reply> {
        let path = PathBuf::from(
            editor::file_path(resource).ok_or_else(|| anyhow!("Expected local file URI"))?,
        );
        ensure!(
            path.is_absolute()
                && !path
                    .components()
                    .any(|p| matches!(p, std::path::Component::ParentDir)),
            "Invalid resource path"
        );
        let writing = matches!(method, "$writeFile" | "$mkdir");
        let checked = if writing && !path.try_exists()? {
            ensure!(!path.is_symlink(), "Invalid link target");
            path.parent()
                .ok_or_else(|| anyhow!("No parent directory"))?
                .canonicalize()?
        } else {
            path.canonicalize()?
        };
        ensure!(
            self.allowed
                .iter()
                .take(if writing { 2 } else { self.allowed.len() })
                .any(|dir| checked.starts_with(dir)),
            "Resource outside workspace"
        );
        match method {
            "$stat" => {
                let meta = fs::metadata(&path)?;
                let time = |t: std::io::Result<std::time::SystemTime>| {
                    t.ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_millis() as u64)
                };
                Ok(Reply::Json(
                    json!({"type":if meta.is_dir(){2}else{1},"size":meta.len(),"ctime":time(meta.created()),"mtime":time(meta.modified()),"permissions":u8::from(meta.permissions().readonly())}),
                ))
            }
            "$readFile" => {
                let mut bytes = Vec::new();
                fs::File::open(path)?
                    .take(64 * 1024 * 1024 + 1)
                    .read_to_end(&mut bytes)?;
                ensure!(
                    bytes.len() <= 64 * 1024 * 1024,
                    "File exceeds IPC size limit"
                );
                Ok(Reply::Buffer(bytes))
            }
            "$readdir" => {
                let mut entries = Vec::new();
                for item in fs::read_dir(path)? {
                    let item = item?;
                    let ty = item.file_type()?;
                    entries.push(json!([
                        item.file_name().to_string_lossy(),
                        if ty.is_dir() {
                            2
                        } else if ty.is_symlink() {
                            64
                        } else {
                            1
                        }
                    ]));
                }
                Ok(Reply::Json(Value::Array(entries)))
            }
            "$mkdir" => {
                fs::create_dir_all(path)?;
                Ok(Reply::Empty)
            }
            "$writeFile" => {
                let Some(Arg::Buffer(bytes)) = data else {
                    anyhow::bail!("Expected a binary file payload")
                };
                fs::write(path, bytes)?;
                Ok(Reply::Empty)
            }
            _ => anyhow::bail!("Unsupported file operation"),
        }
    }

    fn search(
        &self,
        folder: Value,
        options: Value,
        exists: bool,
        cancel: &AtomicBool,
    ) -> Result<Reply> {
        let root = if exists || folder.is_null() {
            self.root.clone()
        } else {
            PathBuf::from(editor::file_path(&folder).ok_or_else(|| anyhow!("Invalid search root"))?)
        };
        ensure!(
            root.canonicalize()?.starts_with(&self.allowed[0]),
            "Search outside workspace"
        );
        let patterns = |value: &Value| -> Result<globset::GlobSet> {
            let mut set = globset::GlobSetBuilder::new();
            let values = value
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_else(|| std::slice::from_ref(value));
            for pattern in values {
                let Some(raw) = pattern.as_str().or_else(|| pattern["pattern"].as_str()) else {
                    continue;
                };
                let raw = raw.replace('\\', "/");
                set.add(
                    globset::GlobBuilder::new(&raw)
                        .literal_separator(true)
                        .case_insensitive(
                            options["ignoreGlobCase"].as_bool().unwrap_or(cfg!(windows)),
                        )
                        .build()?,
                );
            }
            Ok(set.build()?)
        };
        let includes = patterns(if exists {
            &options
        } else {
            options
                .get("includePattern")
                .unwrap_or(&options["filePattern"])
        })?;
        let excludes = patterns(&options["excludePattern"])?;
        let limit = if exists {
            1
        } else {
            options["maxResults"].as_u64().unwrap_or(100000).min(100000) as usize
        };
        let mut out = Vec::new();
        let mut walk = ignore::WalkBuilder::new(&root);
        walk.hidden(false)
            .follow_links(false)
            .git_ignore(options["disregardIgnoreFiles"] != true)
            .filter_entry(|entry| entry.file_name() != ".git");
        for entry in walk.build().flatten() {
            if cancel.load(Ordering::Acquire) || out.len() >= limit {
                break;
            }
            if !entry.file_type().is_some_and(|ty| ty.is_file()) {
                continue;
            }
            let rel = entry.path().strip_prefix(&root)?;
            if (includes.is_empty() || includes.is_match(rel)) && !excludes.is_match(rel) {
                out.push(uri(entry.path()));
            }
        }
        Ok(Reply::Json(if exists {
            json!(!out.is_empty())
        } else {
            Value::Array(out)
        }))
    }
}
