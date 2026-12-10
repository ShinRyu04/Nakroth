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

#[cfg(target_os = "windows")]
fn pid_is_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    const STILL_ACTIVE: u32 = 259;
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code).is_ok();
        let _ = CloseHandle(handle);
        ok && code == STILL_ACTIVE
    }
}

#[cfg(not(target_os = "windows"))]
fn pid_is_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

impl CrashGuard {
    pub fn startup(data_dir: &Path) -> Result<Self> {
        let lock_file = data_dir.join("running.lock");
        let crash_log = data_dir.join("logs").join("crash-latest.log");
        // A live lock owner is another running instance, not a crash. Only a lock whose
        // process is gone (or is unreadable) marks the previous session as crashed.
        let crashed_last_time = match fs::read_to_string(&lock_file) {
            Ok(contents) => contents
                .trim()
                .strip_prefix("pid=")
                .and_then(|pid| pid.trim().parse::<u32>().ok())
                .map(|pid| !pid_is_alive(pid))
                .unwrap_or(true),
            Err(_) => lock_file.exists(),
        };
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
