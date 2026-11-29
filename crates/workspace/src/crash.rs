use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SettingsTab {
    General,
    AppearanceAndTheme,
    EditorAndLsp,
    Icons,
    ComputerUse,
    AiAgentsAndAcp,
    ByomAndConnections,
    TerminalAndRemoteSsh,
    McpComputerUseRelay,
    Skills,
    PhoneConnection,
    KeyboardShortcuts,
    About,
}

impl SettingsTab {
    pub fn all_8() -> &'static [(Self, &'static str)] {
        &[
            (Self::AppearanceAndTheme, "Appearance & Theme"),
            (Self::EditorAndLsp, "Editor & LSP"),
            (Self::AiAgentsAndAcp, "AI Agents & ACP"),
            (Self::ByomAndConnections, "BYOM & Connections"),
            (Self::TerminalAndRemoteSsh, "Terminal & Remote SSH"),
            (Self::McpComputerUseRelay, "MCP Broker, Computer Use & Relay"),
            (Self::KeyboardShortcuts, "Keyboard Shortcuts"),
            (Self::About, "About Nakroth"),
        ]
    }

    /// Clean primary SETTINGS sidebar items matching the split Settings reference.
    pub fn nav_primary() -> &'static [(Self, &'static str, &'static str)] {
        &[
            (Self::General, "General", "fluxicon/settings.svg"),
            (Self::EditorAndLsp, "Code Editor", "fluxicon/code.svg"),
            (Self::AppearanceAndTheme, "Theme", "fluxicon/sparkles.svg"),
            (Self::Icons, "Icons", "fluxicon/layout-grid.svg"),
            (Self::KeyboardShortcuts, "Shortcuts", "fluxicon/keyboard.svg"),
        ]
    }

    /// Agent, Connections, MCP Servers, Skills, Computer Use, Phone Connection & Remote settings.
    pub fn nav_agents_and_system() -> &'static [(Self, &'static str, &'static str)] {
        &[
            (Self::AiAgentsAndAcp, "AI Agents", "fluxicon/brand-claude.svg"),
            (Self::ByomAndConnections, "Connections", "fluxicon/key.svg"),
            (Self::McpComputerUseRelay, "MCP Servers", "fluxicon/server.svg"),
            (Self::Skills, "Skills", "fluxicon/notebook.svg"),
            (Self::ComputerUse, "Computer Use", "fluxicon/eye.svg"),
            (Self::PhoneConnection, "Phone connection", "fluxicon/external-link.svg"),
            (Self::TerminalAndRemoteSsh, "Terminal & SSH", "fluxicon/square-terminal.svg"),
            (Self::About, "About Nakroth", "fluxicon/settings.svg"),
        ]
    }
}

/// Sentinel lockfile + panic backtrace guard for `⚠ Crashed last time — click to report`.
#[derive(Debug, Clone)]
pub struct CrashGuard {
    lock_file: PathBuf,
    crash_log: PathBuf,
    pub crashed_last_time: bool,
}

impl CrashGuard {
    pub fn startup(data_dir: &Path) -> Result<Self> {
        let lock_file = data_dir.join("running.lock");
        let crash_log = data_dir.join("logs").join("crash-latest.log");
        let crashed_last_time = lock_file.exists();
        if let Some(parent) = lock_file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&lock_file, format!("pid={}", std::process::id()))?;
        Ok(Self {
            lock_file,
            crash_log,
            crashed_last_time,
        })
    }

    pub fn crash_log_path(&self) -> &Path {
        &self.crash_log
    }

    pub fn install_panic_hook(&self) {
        let log_path = self.crash_log.clone();
        std::panic::set_hook(Box::new(move |info| {
            let msg = format!(
                "NAKROTH CRASH REPORT\nTimestamp: {}\nInfo: {info}\n",
                chrono::Utc::now().to_rfc3339()
            );
            if let Some(parent) = log_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&log_path, msg);
        }));
    }

    pub fn dismiss_crash_banner(&mut self) {
        self.crashed_last_time = false;
    }

    pub fn clean_shutdown(&self) -> Result<()> {
        if self.lock_file.exists() {
            fs::remove_file(&self.lock_file)?;
        }
        Ok(())
    }
}
