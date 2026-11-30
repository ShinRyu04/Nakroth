use anyhow::Result;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellKind {
    PowerShell,
    Pwsh,
    Cmd,
    Wsl,
    GitBash,
}

impl ShellKind {
    pub fn program_and_args(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::PowerShell => ("powershell.exe", &["-NoLogo"]),
            Self::Pwsh => ("pwsh.exe", &["-NoLogo"]),
            Self::Cmd => ("cmd.exe", &[]),
            Self::Wsl => ("wsl.exe", &[]),
            Self::GitBash => ("bash.exe", &["--login"]),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedPythonVenv {
    pub env_dir: PathBuf,
    pub bin_dir: PathBuf,
    pub label: String,
}

/// Auto-detects `.venv`, `venv`, `.conda` inside `workspace_root` (FluxCode Python-friendly terminal).
pub fn detect_python_venv(workspace_root: &Path) -> Option<DetectedPythonVenv> {
    for name in [".venv", "venv", ".conda"] {
        let env_dir = workspace_root.join(name);
        if !env_dir.is_dir() {
            continue;
        }
        let scripts = env_dir.join("Scripts");
        let bin = env_dir.join("bin");
        let bin_dir = if scripts.is_dir() {
            scripts
        } else if bin.is_dir() {
            bin
        } else {
            continue;
        };
        return Some(DetectedPythonVenv {
            env_dir,
            bin_dir,
            label: format!("🐍 {name}"),
        });
    }
    None
}

pub fn build_venv_env_overrides(workspace_root: &Path) -> HashMap<String, String> {
    let mut env = HashMap::new();
    if let Some(venv) = detect_python_venv(workspace_root) {
        env.insert(
            "VIRTUAL_ENV".to_string(),
            venv.env_dir.to_string_lossy().into_owned(),
        );
        let cur_path = std::env::var("PATH").unwrap_or_default();
        let sep = if cfg!(windows) { ";" } else { ":" };
        env.insert(
            "PATH".to_string(),
            format!("{}{sep}{cur_path}", venv.bin_dir.display()),
        );
    }
    env
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalLinkMatch {
    pub raw: String,
    pub file_path: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub is_url: bool,
}

/// Detects clickable `file:line:col` compiler links and `http(s)://` URLs in terminal lines.
pub fn extract_terminal_links(line: &str) -> Vec<TerminalLinkMatch> {
    let mut out = Vec::new();
    let url_re = Regex::new(r"https?://[^\s\)\]>]+").unwrap();
    for m in url_re.find_iter(line) {
        out.push(TerminalLinkMatch {
            raw: m.as_str().to_string(),
            file_path: m.as_str().to_string(),
            line: None,
            column: None,
            is_url: true,
        });
    }
    let file_re =
        Regex::new(r"([A-Za-z0-9_./\\-]+\.[A-Za-z0-9]{1,8}):(\d+)(?::(\d+))?").unwrap();
    for caps in file_re.captures_iter(line) {
        let raw = caps.get(0).unwrap().as_str().to_string();
        if raw.starts_with("http") {
            continue;
        }
        let file_path = caps.get(1).unwrap().as_str().to_string();
        let line_no = caps.get(2).and_then(|m| m.as_str().parse::<usize>().ok());
        let col_no = caps.get(3).and_then(|m| m.as_str().parse::<usize>().ok());
        out.push(TerminalLinkMatch {
            raw,
            file_path,
            line: line_no,
            column: col_no,
            is_url: false,
        });
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalPane {
    pub id: u64,
    pub title: String,
    pub shell: ShellKind,
    pub cwd: PathBuf,
    pub venv_badge: Option<String>,
    pub cols: u16,
    pub rows: u16,
    pub scrollback: Vec<String>,
}

impl TerminalPane {
    pub fn new(id: u64, title: String, shell: ShellKind, cwd: PathBuf) -> Self {
        let venv_badge = detect_python_venv(&cwd).map(|v| v.label);
        Self {
            id,
            title,
            shell,
            cwd,
            venv_badge,
            cols: 120,
            rows: 30,
            scrollback: Vec::new(),
        }
    }

    pub fn push_output_line(&mut self, line: String) {
        self.scrollback.push(line);
        if self.scrollback.len() > 10_000 {
            self.scrollback.drain(0..1000);
        }
    }

    pub fn search_scrollback(&self, query: &str) -> Vec<(usize, &str)> {
        if query.is_empty() {
            return Vec::new();
        }
        let q = query.to_ascii_lowercase();
        self.scrollback
            .iter()
            .enumerate()
            .filter(|(_, l)| l.to_ascii_lowercase().contains(&q))
            .map(|(i, l)| (i, l.as_str()))
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalTab {
    pub id: u64,
    pub title: String,
    pub panes: Vec<TerminalPane>,
    pub active_pane_idx: usize,
    pub is_floating: bool,
}

impl TerminalTab {
    pub fn new(id: u64, title: &str, shell: ShellKind, cwd: PathBuf) -> Self {
        Self {
            id,
            title: title.to_string(),
            panes: vec![TerminalPane::new(1, title.to_string(), shell, cwd)],
            active_pane_idx: 0,
            is_floating: false,
        }
    }

    /// Splits the active tab up to 6 panes (Nakroth/FluxCode terminal grid limit).
    pub fn split_pane(&mut self, shell: ShellKind, cwd: PathBuf) -> bool {
        if self.panes.len() >= 6 {
            return false;
        }
        let next_id = self.panes.len() as u64 + 1;
        self.panes
            .push(TerminalPane::new(next_id, format!("Pane {next_id}"), shell, cwd));
        self.active_pane_idx = self.panes.len() - 1;
        true
    }
}

/// Smoke-verifies native Windows ConPTY / Unix PTY allocation via `portable-pty`.
pub fn spawn_and_verify_pty_pair(cols: u16, rows: u16) -> Result<bool> {
    let pty_system = native_pty_system();
    let pair = pty_system.openpty(PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    })?;
    let mut cmd = if cfg!(windows) {
        let mut c = CommandBuilder::new("cmd.exe");
        c.args(["/C", "echo NAKROTH_PTY_OK"]);
        c
    } else {
        let mut c = CommandBuilder::new("sh");
        c.args(["-c", "echo NAKROTH_PTY_OK"]);
        c
    };
    cmd.cwd(std::env::current_dir()?);
    let mut child = pair.slave.spawn_command(cmd)?;
    let status = child.wait()?;
    Ok(status.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn pty_smoke_spawns_real_conpty_and_exits_cleanly() {
        assert!(spawn_and_verify_pty_pair(100, 28).expect("ConPTY should spawn"));
    }

    #[test]
    fn extracts_clickable_compiler_file_line_col_and_urls() {
        let line = "  --> crates/editor_core/src/lib.rs:84:12 see http://localhost:5173/app";
        let links = extract_terminal_links(line);
        assert!(links.iter().any(|l| l.is_url && l.raw == "http://localhost:5173/app"));
        assert!(links.iter().any(|l| {
            !l.is_url
                && l.file_path == "crates/editor_core/src/lib.rs"
                && l.line == Some(84)
                && l.column == Some(12)
        }));
    }

    #[test]
    fn detects_python_venv_and_caps_split_panes_at_six() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("nakroth-venv-{nanos}"));
        std::fs::create_dir_all(root.join(".venv").join("Scripts")).unwrap();
        let venv = detect_python_venv(&root).expect("should detect .venv");
        assert_eq!(venv.label, "🐍 .venv");
        let env = build_venv_env_overrides(&root);
        assert!(env.contains_key("VIRTUAL_ENV"));

        let mut tab = TerminalTab::new(1, "PS", ShellKind::PowerShell, root.clone());
        for _ in 0..8 {
            tab.split_pane(ShellKind::PowerShell, root.clone());
        }
        assert_eq!(tab.panes.len(), 6);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_ghostty_config() {
        let cfg = settings_core::ghostty::parse_ghostty_config(
            "font-family = JetBrains Mono\nfont-size = 13.5\npalette = 1=#ff1f4b\n",
        );
        assert_eq!(cfg.font_family.as_deref(), Some("JetBrains Mono"));
        assert_eq!(cfg.font_size, Some(13.5));
        assert_eq!(cfg.palette.get(&1).map(String::as_str), Some("#ff1f4b"));
    }
}
