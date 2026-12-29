//! Session Persistence, Hot Exit, Single-Instance Local IPC, and Real-Time File Watcher.

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

// ============================================================================
// 1. Saved Session State (Last Workspace, Window Bounds, Open Tabs)
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedWindowBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedProjectThreads {
    #[serde(default)]
    pub active_idx: usize,
    #[serde(default)]
    pub threads: Vec<agent_panel::chat::AgentThread>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedSessionState {
    pub last_workspace: Option<String>,
    #[serde(default)]
    pub recent_projects: Vec<String>,
    #[serde(default)]
    pub open_tabs: Vec<String>,
    pub active_tab: Option<String>,
    pub window_bounds: Option<SavedWindowBounds>,
    #[serde(default)]
    pub project_threads: std::collections::HashMap<String, SavedProjectThreads>,
    #[serde(default)]
    pub chat_threads: Vec<agent_panel::chat::AgentThread>,
    #[serde(default)]
    pub active_chat_thread_idx: usize,
}

pub fn session_state_path() -> PathBuf {
    paths::app_data_dir().join("session.json")
}

pub fn load_session_state() -> SavedSessionState {
    let p = session_state_path();
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_session_state(state: &SavedSessionState) {
    let _ = paths::ensure_all_dirs();
    let p = session_state_path();
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

// ============================================================================
// 2. Hot Exit Buffer Persistence
// ============================================================================

fn hot_exit_file_for(path: &Path) -> PathBuf {
    let hash = hex::encode(Sha256::digest(path.to_string_lossy().as_bytes()));
    paths::hot_exit_dir().join(format!("{hash}.hot"))
}

pub fn save_hot_exit_buffer(path: &Path, contents: &str) {
    let _ = std::fs::create_dir_all(paths::hot_exit_dir());
    let _ = std::fs::write(hot_exit_file_for(path), contents);
}

pub fn load_hot_exit_buffer(path: &Path) -> Option<String> {
    std::fs::read_to_string(hot_exit_file_for(path)).ok()
}

pub fn clear_hot_exit_buffer(path: &Path) {
    let _ = std::fs::remove_file(hot_exit_file_for(path));
}

// ============================================================================
// 3. Single-Instance Local IPC (Open File / Folder / Diff in Existing Window)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcCommand {
    Focus,
    OpenPath {
        path: String,
        line: Option<usize>,
        col: Option<usize>,
    },
    DiffFiles {
        left: String,
        right: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IpcLockFile {
    port: u16,
    token: String,
    pid: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IpcEnvelope {
    token: String,
    command: IpcCommand,
}

fn ipc_lock_path() -> PathBuf {
    paths::app_data_dir().join("ipc.lock")
}

/// Attempts to forward an `IpcCommand` to an already-running Nakroth instance.
/// Returns `true` if delivered and acknowledged (caller can exit immediately).
pub fn try_send_to_existing_instance(command: &IpcCommand) -> bool {
    let Ok(raw) = std::fs::read_to_string(ipc_lock_path()) else {
        return false;
    };
    let Ok(lock) = serde_json::from_str::<IpcLockFile>(&raw) else {
        return false;
    };
    let addr = format!("127.0.0.1:{}", lock.port);
    let Ok(sock_addr) = addr.parse() else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&sock_addr, Duration::from_millis(200)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    let env = IpcEnvelope {
        token: lock.token,
        command: command.clone(),
    };
    let Ok(mut line) = serde_json::to_string(&env) else {
        return false;
    };
    line.push('\n');
    if stream.write_all(line.as_bytes()).is_err() || stream.flush().is_err() {
        return false;
    }
    let mut reader = BufReader::new(stream);
    let mut ack = String::new();
    reader.read_line(&mut ack).is_ok() && ack.trim() == "OK"
}

pub struct IpcServerGuard {
    lock_path: PathBuf,
    own_pid: u32,
}

impl Drop for IpcServerGuard {
    fn drop(&mut self) {
        if let Ok(raw) = std::fs::read_to_string(&self.lock_path) {
            if let Ok(lock) = serde_json::from_str::<IpcLockFile>(&raw) {
                if lock.pid == self.own_pid {
                    let _ = std::fs::remove_file(&self.lock_path);
                }
            }
        }
    }
}

/// Starts a loopback IPC listener for this Nakroth window so subsequent `nk <file>` calls
/// open directly in the existing window instead of spawning duplicate processes.
pub fn start_ipc_server() -> Option<(mpsc::Receiver<IpcCommand>, IpcServerGuard)> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    let pid = std::process::id();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let token = hex::encode(Sha256::digest(format!("nakroth-ipc-{pid}-{port}-{ts}").as_bytes()));
    let lock = IpcLockFile {
        port,
        token: token.clone(),
        pid,
    };
    let _ = paths::ensure_all_dirs();
    let lock_path = ipc_lock_path();
    let _ = std::fs::write(&lock_path, serde_json::to_string(&lock).ok()?);

    let (tx, rx) = mpsc::channel::<IpcCommand>();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                if let Ok(env) = serde_json::from_str::<IpcEnvelope>(line.trim()) {
                    if env.token == token {
                        let _ = tx.send(env.command);
                        let mut writer = stream;
                        let _ = writer.write_all(b"OK\n");
                        let _ = writer.flush();
                    }
                }
            }
        }
    });

    Some((rx, IpcServerGuard { lock_path, own_pid: pid }))
}

// ============================================================================
// 4. Real-Time Background File Watcher (`notify`)
// ============================================================================

#[cfg(test)]
#[test]
fn nk06_watcher_sees_external_save_and_rename_in_isolation() {
    use crate::v113_features::{disk_action, read_disk, watch_affects, DiskAction};
    let root = std::env::temp_dir().join(format!("nk-sync-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("config.toml");
    std::fs::write(&path, b"a = 1\n").unwrap();
    let saved = Some(editor_core::disk_fingerprint(b"a = 1\n"));
    let watcher = WorkspaceFileWatcher::watch(&root).expect("fixture watcher");
    let event = |kind: &str| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while let Ok(batch) = watcher.rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            if batch.iter().any(|(p, k)| watch_affects(&path, p) && (kind.is_empty() || *k == kind)) {
                return;
            }
        }
        panic!("missing filesystem event: {kind}");
    };
    std::fs::write(&path, b"a = 2\n").unwrap();
    event("");
    let revision = read_disk(&path).unwrap().as_deref().map(editor_core::disk_fingerprint);
    assert_eq!(disk_action(saved, revision, false), DiskAction::Reload);
    assert_eq!(disk_action(saved, revision, true), DiskAction::Conflict);
    std::fs::rename(&path, root.join("moved.toml")).unwrap();
    event("delete");
    assert!(read_disk(&path).unwrap().is_none());
    assert_eq!(disk_action(revision, None, true), DiskAction::Conflict);
    assert_eq!(disk_action(revision, None, false), DiskAction::Close);
}

pub struct WorkspaceFileWatcher {
    _watcher: RecommendedWatcher,
    rx: mpsc::Receiver<Vec<(PathBuf, &'static str)>>,
    last_emit: Instant,
}

impl WorkspaceFileWatcher {
    pub fn watch(root: &Path) -> Option<Self> {
        if !root.is_dir() {
            return None;
        }
        let (tx, rx) = mpsc::channel::<Vec<(PathBuf, &'static str)>>();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                match ev.kind {
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) => {
                        let filtered: Vec<_> = ev
                            .paths
                            .into_iter()
                            .enumerate()
                            .filter(|(_, p)| {
                                let s = p.to_string_lossy();
                                !s.contains("\\.git\\")
                                    && !s.contains("/.git/")
                                    && !s.contains("\\target\\")
                                    && !s.contains("/target/")
                                    && !s.contains("\\node_modules\\")
                                    && !s.contains("/node_modules/")
                            })
                            .map(|(index, path)| {
                                use notify::event::{ModifyKind, RenameMode};
                                let kind = match ev.kind {
                                    EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(RenameMode::To)) => "create",
                                    EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(RenameMode::From)) => "delete",
                                    EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => if index == 0 { "delete" } else { "create" },
                                    _ => "change",
                                };
                                (path, kind)
                            })
                            .collect();
                        if !filtered.is_empty() {
                            let _ = tx.send(filtered);
                        }
                    }
                    _ => {}
                }
            }
        })
        .ok()?;
        watcher.watch(root, RecursiveMode::Recursive).ok()?;
        Some(Self {
            _watcher: watcher,
            rx,
            last_emit: Instant::now() - Duration::from_secs(10),
        })
    }

    /// Drains debounced filesystem change paths (returns empty if throttled or no events).
    pub fn poll_changes(&mut self) -> Vec<(PathBuf, &'static str)> {
        if self.last_emit.elapsed() < Duration::from_millis(650) {
            return Vec::new();
        }
        let mut out: Vec<_> = self.rx.try_iter().take(1024).flatten().collect();
        out.dedup();
        if !out.is_empty() {
            self.last_emit = Instant::now();
        }
        out
    }
}

/// Parses `<path>[:line[:col]]` preserving Windows drive letters like `D:\Nakroth\App\Cargo.toml:12:4`.
pub fn parse_path_with_line_col(arg: &str) -> (PathBuf, Option<usize>, Option<usize>) {
    let trimmed = arg.trim();
    let (prefix, rest) = if trimmed.len() >= 2
        && trimmed.is_char_boundary(2)
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
        && trimmed.as_bytes()[1] == b':'
    {
        (&trimmed[..2], &trimmed[2..])
    } else {
        ("", trimmed)
    };
    let parts: Vec<&str> = rest.split(':').collect();
    if parts.len() >= 2 {
        if let Ok(line) = parts[1].parse::<usize>() {
            let col = parts.get(2).and_then(|c| c.parse::<usize>().ok());
            return (PathBuf::from(format!("{prefix}{}", parts[0])), Some(line), col);
        }
    }
    (PathBuf::from(trimmed), None, None)
}
