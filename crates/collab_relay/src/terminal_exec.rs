use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalLine {
    pub kind: String, // "cmd" | "out" | "err" | "sys"
    pub text: String,
    pub ts: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalSnapshot {
    pub shell: String,
    pub cwd: String,
    pub running: bool,
    pub pid: Option<u32>,
    pub last_exit_code: Option<i32>,
    pub lines: Vec<TerminalLine>,
    pub history: Vec<String>,
}

pub struct TerminalManager {
    state: Arc<Mutex<TerminalInner>>,
}

struct TerminalInner {
    root: PathBuf,
    cwd: PathBuf,
    running: bool,
    pid: Option<u32>,
    active_child: Option<Child>,
    last_exit_code: Option<i32>,
    lines: Vec<TerminalLine>,
    history: Vec<String>,
}

impl TerminalManager {
    pub fn new(workspace: PathBuf) -> Self {
        let shell = if cfg!(windows) { "pwsh / powershell" } else { "sh" };
        let canonical_root = std::fs::canonicalize(&workspace).unwrap_or_else(|_| workspace.clone());
        let welcome = TerminalLine {
            kind: "sys".into(),
            text: format!("Nakroth Mobile Shell ({shell}) ready in {}", canonical_root.display()),
            ts: now_hhmmss(),
        };
        Self {
            state: Arc::new(Mutex::new(TerminalInner {
                root: canonical_root.clone(),
                cwd: canonical_root,
                running: false,
                pid: None,
                active_child: None,
                last_exit_code: Some(0),
                lines: vec![welcome],
                history: Vec::new(),
            })),
        }
    }

    pub fn snapshot(&self) -> TerminalSnapshot {
        let g = self.state.lock().unwrap();
        TerminalSnapshot {
            shell: if cfg!(windows) { "PowerShell".into() } else { "sh".into() },
            cwd: g.cwd.display().to_string(),
            running: g.running,
            pid: g.pid,
            last_exit_code: g.last_exit_code,
            lines: g.lines.iter().rev().take(160).rev().cloned().collect(),
            history: g.history.iter().rev().take(20).rev().cloned().collect(),
        }
    }

    pub fn clear(&self) {
        let mut g = self.state.lock().unwrap();
        let cwd_str = g.cwd.display().to_string();
        g.lines.clear();
        g.lines.push(TerminalLine {
            kind: "sys".into(),
            text: format!("Cleared — {cwd_str}"),
            ts: now_hhmmss(),
        });
    }

    pub fn interrupt(&self) -> bool {
        let mut g = self.state.lock().unwrap();
        if let Some(mut child) = g.active_child.take() {
            let _ = child.kill();
            let _ = child.wait();
            g.running = false;
            g.pid = None;
            g.last_exit_code = Some(130);
            g.lines.push(TerminalLine {
                kind: "err".into(),
                text: "^C — Process interrupted".into(),
                ts: now_hhmmss(),
            });
            return true;
        }
        false
    }

    /// Executes a real command asynchronously in the workspace directory, streaming stdout & stderr live.
    pub fn run_command(&self, raw_cmd: &str) -> Result<Option<u32>, String> {
        let cmd_str = raw_cmd.trim();
        if cmd_str.is_empty() {
            return Err("Empty command".into());
        }

        // Handle built-in `cd <dir>` cleanly so mobile terminal keeps persistent CWD
        if let Some(rest) = cmd_str.strip_prefix("cd ") {
            let target = rest.trim().trim_matches('"');
            let mut g = self.state.lock().unwrap();
            let next = if PathBuf::from(target).is_absolute() {
                PathBuf::from(target)
            } else {
                g.cwd.join(target)
            };
            if next.is_dir() {
                let canon = std::fs::canonicalize(&next).unwrap_or(next);
                if !canon.starts_with(&g.root) {
                    let root_disp = g.root.display().to_string();
                    push_line(&mut g.lines, "cmd", &format!("> {cmd_str}"));
                    push_line(
                        &mut g.lines,
                        "err",
                        &format!("Blocked: target escapes workspace root ({root_disp})"),
                    );
                    g.last_exit_code = Some(1);
                    return Ok(None);
                }
                g.cwd = canon.clone();
                push_line(&mut g.lines, "cmd", &format!("> {cmd_str}"));
                push_line(&mut g.lines, "sys", &format!("cwd → {}", canon.display()));
                g.history.push(cmd_str.to_string());
                g.last_exit_code = Some(0);
                return Ok(None);
            } else {
                push_line(&mut g.lines, "cmd", &format!("> {cmd_str}"));
                push_line(&mut g.lines, "err", &format!("Directory not found: {target}"));
                g.last_exit_code = Some(1);
                return Ok(None);
            }
        }

        let cwd = {
            let mut g = self.state.lock().unwrap();
            if g.running {
                return Err("A command is already running — press ^C to stop it first".into());
            }
            let prompt_line = format!("{} > {}", g.cwd.display(), cmd_str);
            push_line(&mut g.lines, "cmd", &prompt_line);
            g.history.push(cmd_str.to_string());
            g.running = true;
            g.last_exit_code = None;
            g.cwd.clone()
        };

        let mut proc = if cfg!(windows) {
            let mut c = Command::new("powershell");
            c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", cmd_str]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", cmd_str]);
            c
        };
        proc.current_dir(&cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            proc.creation_flags(0x0800_0000);
        }

        let mut child = match proc.spawn() {
            Ok(c) => c,
            Err(e) => {
                let mut g = self.state.lock().unwrap();
                g.running = false;
                g.last_exit_code = Some(127);
                push_line(&mut g.lines, "err", &format!("Spawn failed: {e}"));
                return Err(format!("Spawn failed: {e}"));
            }
        };

        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        {
            let mut g = self.state.lock().unwrap();
            g.pid = Some(pid);
            g.active_child = Some(child);
        }

        let st_out = Arc::clone(&self.state);
        let t_out = std::thread::spawn(move || {
            if let Some(out) = stdout {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    let mut g = st_out.lock().unwrap();
                    push_line(&mut g.lines, "out", &line);
                }
            }
        });

        let st_err = Arc::clone(&self.state);
        let t_err = std::thread::spawn(move || {
            if let Some(err) = stderr {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    let mut g = st_err.lock().unwrap();
                    push_line(&mut g.lines, "err", &line);
                }
            }
        });

        let st_wait = Arc::clone(&self.state);
        std::thread::spawn(move || {
            let _ = t_out.join();
            let _ = t_err.join();
            let code = {
                let mut g = st_wait.lock().unwrap();
                if let Some(mut child) = g.active_child.take() {
                    let status = child.wait().ok();
                    let code = status.and_then(|s| s.code()).unwrap_or(0);
                    g.running = false;
                    g.pid = None;
                    g.last_exit_code = Some(code);
                    push_line(&mut g.lines, "sys", &format!("exit {code}"));
                    Some(code)
                } else {
                    g.running = false;
                    g.pid = None;
                    None
                }
            };
            let _ = code;
        });

        Ok(Some(pid))
    }
}

fn push_line(buf: &mut Vec<TerminalLine>, kind: &str, text: &str) {
    buf.push(TerminalLine {
        kind: kind.to_string(),
        text: text.to_string(),
        ts: now_hhmmss(),
    });
    if buf.len() > 400 {
        let excess = buf.len() - 400;
        buf.drain(0..excess);
    }
}

fn now_hhmmss() -> String {
    Utc::now().format("%H:%M:%S").to_string()
}
