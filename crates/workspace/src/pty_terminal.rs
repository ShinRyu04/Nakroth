mod shell_integration;
mod session;
use session::{OutputFlow, ShellState};
use anyhow::{anyhow, Context, Result};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

/// Strips ANSI CSI, OSC, DCS/PM/APC, and 2-byte ESC terminal escape sequences,
/// normalizes carriage-return overwrites/backspaces, and returns clean readable text.
pub fn strip_ansi_codes(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut cleaned_bytes = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if b == 0x1B {
            // ESC sequence
            i += 1;
            if i >= bytes.len() {
                break;
            }
            match bytes[i] {
                // CSI: ESC [ ... final_byte (0x40..=0x7E)
                b'[' => {
                    i += 1;
                    while i < bytes.len() {
                        let c = bytes[i];
                        i += 1;
                        if (0x40..=0x7E).contains(&c) {
                            break;
                        }
                    }
                }
                // OSC: ESC ] ... (BEL or ST ESC \)
                b']' => {
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1B && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                }
                // DCS (P), SOS (X), PM (^), APC (_): terminated by ST (ESC \) or BEL
                b'P' | b'X' | b'^' | b'_' => {
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1B && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                }
                // Character set designators: ESC ( X, ESC ) X, ESC * X, ESC + X
                b'(' | b')' | b'*' | b'+' => {
                    i += 1;
                    if i < bytes.len() {
                        i += 1;
                    }
                }
                // Standard 2-byte ESC sequence
                _ => {
                    i += 1;
                }
            }
            continue;
        }

        // Ignore BEL and NUL
        if b == 0x07 || b == 0x00 {
            i += 1;
            continue;
        }

        cleaned_bytes.push(b);
        i += 1;
    }

    let utf8 = String::from_utf8_lossy(&cleaned_bytes);
    let mut out = String::with_capacity(utf8.len());
    let mut line_start = 0usize;

    let mut chars = utf8.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                // Treat `\r\n` as a normal newline; standalone `\r` resets to start of current line.
                if chars.peek() == Some(&'\n') {
                    continue;
                }
                if chars.peek().is_some() {
                    out.truncate(line_start);
                }
            }
            '\n' => {
                out.push('\n');
                line_start = out.len();
            }
            '\x08' => {
                if out.len() > line_start {
                    out.pop();
                }
            }
            c if c.is_control() && c != '\t' => {}
            c => out.push(c),
        }
    }

    out
}

/// Detects whether a byte buffer ends in an incomplete ANSI ESC/CSI/OSC sequence
/// so streaming reads can carry those trailing bytes into the next chunk.
fn split_incomplete_ansi_tail(buf: &[u8]) -> (&[u8], &[u8]) {
    let search_start = buf.len().saturating_sub(64);
    let Some(rel_esc) = buf[search_start..].iter().rposition(|&b| b == 0x1B) else {
        return (buf, &[]);
    };
    let esc_idx = search_start + rel_esc;
    let tail = &buf[esc_idx..];

    if tail.len() == 1 {
        return (&buf[..esc_idx], tail);
    }

    match tail[1] {
        b'[' => {
            // Complete if any byte from index 2 onward is in 0x40..=0x7E
            if tail[2..].iter().any(|&c| (0x40..=0x7E).contains(&c)) {
                (buf, &[])
            } else {
                (&buf[..esc_idx], tail)
            }
        }
        b']' | b'P' | b'X' | b'^' | b'_' => {
            let has_bel = tail[2..].contains(&0x07);
            let has_st = tail[2..].windows(2).any(|w| w == [0x1B, b'\\']);
            if has_bel || has_st {
                (buf, &[])
            } else {
                (&buf[..esc_idx], tail)
            }
        }
        b'(' | b')' | b'*' | b'+' if tail.len() < 3 => (&buf[..esc_idx], tail),
        _ => (buf, &[]),
    }
}

/// Splits a shell-like argument string respecting single and double quotes.
fn split_shell_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;

    for ch in input.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}

fn resolve_git_bash_path() -> &'static str {
    #[cfg(windows)]
    {
        for candidate in [
            r"C:\Program Files\Git\bin\bash.exe",
            r"C:\Program Files\Git\usr\bin\bash.exe",
            r"C:\Program Files (x86)\Git\bin\bash.exe",
        ] {
            if Path::new(candidate).is_file() {
                return candidate;
            }
        }
        "bash.exe"
    }
    #[cfg(not(windows))]
    {
        "bash"
    }
}

fn build_shell_command(shell_profile: &str) -> (CommandBuilder, bool) {
    let trimmed = shell_profile.trim();
    let lower = trimmed.to_ascii_lowercase();

    // Support raw `ssh <target> [flags...]`
    if lower == "ssh" || lower.starts_with("ssh ") || lower.starts_with("ssh.exe ") {
        let parts = split_shell_args(trimmed);
        let prog = if cfg!(windows) { "ssh.exe" } else { "ssh" };
        let mut cmd = CommandBuilder::new(prog);
        for arg in parts.into_iter().skip(1) {
            cmd.arg(arg);
        }
        return (cmd, true);
    }

    // Support interactive `wsl -d <distro> ...` sessions directly inside PTY
    if lower.starts_with("wsl ") || lower.starts_with("wsl.exe ") {
        let parts = split_shell_args(trimmed);
        let prog = if cfg!(windows) { "wsl.exe" } else { "wsl" };
        let mut cmd = CommandBuilder::new(prog);
        for arg in parts.into_iter().skip(1) {
            cmd.arg(arg);
        }
        return (cmd, true);
    }

    match lower.as_str() {
        "cmd" | "cmd.exe" => (CommandBuilder::new("cmd.exe"), false),
        "wsl" | "wsl.exe" => (CommandBuilder::new("wsl.exe"), false),
        "git-bash" | "gitbash" | "git_bash" | "bash" => {
            let mut cmd = CommandBuilder::new(resolve_git_bash_path());
            cmd.arg("--login");
            (cmd, false)
        }
        "pwsh" | "pwsh.exe" => {
            if let Some(pwsh_bin) = resolve_pwsh_path() {
                let mut cmd = CommandBuilder::new(pwsh_bin);
                cmd.arg("-NoLogo");
                (cmd, false)
            } else {
                #[cfg(windows)]
                {
                    let mut cmd = CommandBuilder::new("powershell.exe");
                    cmd.arg("-NoLogo");
                    (cmd, false)
                }
                #[cfg(not(windows))]
                {
                    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
                    (CommandBuilder::new(shell), false)
                }
            }
        }
        "powershell" | "powershell.exe" | "" => {
            #[cfg(windows)]
            {
                let mut cmd = CommandBuilder::new("powershell.exe");
                cmd.arg("-NoLogo");
                (cmd, false)
            }
            #[cfg(not(windows))]
            {
                let shell = std::env::var("SHELL")
                    .ok()
                    .filter(|s| !s.trim().is_empty() && Path::new(s).exists())
                    .unwrap_or_else(|| {
                        if cfg!(target_os = "macos") && Path::new("/bin/zsh").exists() {
                            "/bin/zsh".to_string()
                        } else if Path::new("/bin/bash").exists() {
                            "/bin/bash".to_string()
                        } else {
                            "/bin/sh".to_string()
                        }
                    });
                let mut cmd = CommandBuilder::new(shell);
                cmd.arg("-l");
                (cmd, false)
            }
        }
        _ => {
            let parts = split_shell_args(trimmed);
            if let Some((first, rest)) = parts.split_first() {
                let mut cmd = CommandBuilder::new(first);
                for arg in rest {
                    cmd.arg(arg);
                }
                (cmd, false)
            } else {
                #[cfg(windows)]
                {
                    let mut cmd = CommandBuilder::new("powershell.exe");
                    cmd.arg("-NoLogo");
                    (cmd, false)
                }
                #[cfg(not(windows))]
                {
                    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
                    (CommandBuilder::new(shell), false)
                }
            }
        }
    }
}

/// Resolves PowerShell 7 (`pwsh.exe` / `pwsh`) from PATH or standard install locations.
pub fn resolve_pwsh_path() -> Option<String> {
    #[cfg(windows)]
    {
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let cand = dir.join("pwsh.exe");
                if cand.is_file() {
                    return Some(cand.to_string_lossy().into_owned());
                }
            }
        }
        let mut cands = vec![
            std::path::PathBuf::from(r"C:\Program Files\PowerShell\7\pwsh.exe"),
            std::path::PathBuf::from(r"C:\Program Files\PowerShell\7-preview\pwsh.exe"),
            std::path::PathBuf::from(r"C:\Program Files (x86)\PowerShell\7\pwsh.exe"),
        ];
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            cands.push(
                std::path::PathBuf::from(local)
                    .join("Microsoft")
                    .join("WindowsApps")
                    .join("pwsh.exe"),
            );
        }
        for c in cands {
            if c.is_file() {
                return Some(c.to_string_lossy().into_owned());
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let cand = dir.join("pwsh");
                if cand.is_file() {
                    return Some(cand.to_string_lossy().into_owned());
                }
            }
        }
        for p in ["/usr/local/bin/pwsh", "/opt/homebrew/bin/pwsh", "/usr/bin/pwsh"] {
            if Path::new(p).is_file() {
                return Some(p.to_string());
            }
        }
        None
    }
}

/// One merged styled text span inside a VT100 terminal screen row.
#[derive(Debug, Clone)]
pub struct TerminalStyledSpan {
    pub text: String,
    pub col_count: u16,
    pub fg_rgb: Option<(u8, u8, u8)>,
    pub bg_rgb: Option<(u8, u8, u8)>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
    pub is_cursor: bool,
}

/// One visual row of the VT100 terminal grid.
#[derive(Debug, Clone)]
pub struct TerminalStyledRow {
    pub spans: Vec<TerminalStyledSpan>,
}

fn vt100_color_to_rgb(c: vt100::Color) -> Option<(u8, u8, u8)> {
    match c {
        vt100::Color::Default => None,
        vt100::Color::Rgb(r, g, b) => Some((r, g, b)),
        vt100::Color::Idx(idx) => Some(ansi_256_to_rgb(idx)),
    }
}

fn ansi_256_to_rgb(idx: u8) -> (u8, u8, u8) {
    const ANSI16: [(u8, u8, u8); 16] = [
        (24, 24, 27),    // 0 black
        (220, 38, 38),   // 1 red
        (34, 197, 94),   // 2 green
        (234, 179, 8),   // 3 yellow
        (96, 165, 250),  // 4 blue
        (192, 132, 252), // 5 magenta
        (34, 211, 238),  // 6 cyan
        (228, 228, 231), // 7 white
        (113, 113, 122), // 8 bright black
        (248, 113, 113), // 9 bright red
        (74, 222, 128),  // 10 bright green
        (250, 204, 21),  // 11 bright yellow
        (147, 197, 253), // 12 bright blue
        (216, 180, 254), // 13 bright magenta
        (103, 232, 249), // 14 bright cyan
        (250, 250, 250), // 15 bright white
    ];
    if idx < 16 {
        return ANSI16[idx as usize];
    }
    if idx < 232 {
        let v = idx - 16;
        let r = v / 36;
        let g = (v % 36) / 6;
        let b = v % 6;
        let step = |n: u8| if n == 0 { 0 } else { 55 + n * 40 };
        return (step(r), step(g), step(b));
    }
    let gray = 8 + (idx - 232) * 10;
    (gray, gray, gray)
}

/// Tracks the kitty keyboard mode requested by the program running inside the PTY.
/// Only disambiguation is advertised; other kitty flags are not implemented here.
#[derive(Default)]
struct KittyKeyboardState {
    modes: Vec<u8>,
    escape: bool,
    csi: Vec<u8>,
}

impl KittyKeyboardState {
    fn flags(&self) -> u8 {
        self.modes.last().copied().unwrap_or(0)
    }

    fn feed(&mut self, chunk: &[u8]) -> Option<String> {
        let mut reply = String::new();
        for &byte in chunk {
            if !self.csi.is_empty() {
                if byte == 0x1b {
                    self.csi.clear();
                    self.escape = true;
                    continue;
                }
                if self.csi.len() >= 32 {
                    self.csi.clear();
                    continue;
                }
                self.csi.push(byte);
                if (0x40..=0x7e).contains(&byte) {
                    let body = &self.csi[2..self.csi.len() - 1];
                    if byte == b'u' {
                        if body == b"?" {
                            reply.push_str(&format!("\x1b[?{}u", self.flags()));
                        } else if let Some(value) = body.strip_prefix(b">") {
                            if let Ok(value) = std::str::from_utf8(value).unwrap_or("").parse::<u8>() {
                                if self.modes.len() < 32 {
                                    self.modes.push(value & 1);
                                }
                            }
                        } else if let Some(value) = body.strip_prefix(b"<") {
                            let count = if value.is_empty() {
                                Some(1)
                            } else {
                                std::str::from_utf8(value).ok().and_then(|n| n.parse::<usize>().ok())
                            };
                            if let Some(count) = count {
                                self.modes.truncate(self.modes.len().saturating_sub(count));
                            }
                        }
                    }
                    self.csi.clear();
                }
            } else if self.escape {
                self.escape = false;
                if byte == b'[' {
                    self.csi.extend_from_slice(b"\x1b[");
                } else if byte == b'c' {
                    self.modes.clear();
                } else if byte == 0x1b {
                    self.escape = true;
                }
            } else if byte == 0x1b {
                self.escape = true;
            }
        }
        (!reply.is_empty()).then_some(reply)
    }
}

/// Send SGR wheel reports when requested; otherwise scroll alternate-screen TUIs with arrow keys.
fn sgr_wheel_sequence(screen: &vt100::Screen, up: bool, col: usize, row: usize) -> Option<String> {
    use vt100::{MouseProtocolEncoding, MouseProtocolMode};
    if screen.mouse_protocol_mode() != MouseProtocolMode::None {
        if screen.mouse_protocol_encoding() == MouseProtocolEncoding::Sgr {
            return Some(encode_sgr_mouse(if up { 64 } else { 65 }, col, row, true));
        }
        // Legacy X10/X11 mouse report (`CSI M Cb Cx Cy`, bytes offset by 32) for apps
        // that enable 1000/1002 tracking without SGR (1006) — otherwise wheel is dead.
        let cb = (if up { 64u16 } else { 65u16 }) as u8 + 32;
        let cx = col.clamp(1, 223) as u8 + 32;
        let cy = row.clamp(1, 223) as u8 + 32;
        return Some(String::from_utf8_lossy(&[0x1b, b'[', b'M', cb, cx, cy]).into_owned());
    }
    if screen.alternate_screen() {
        return Some(match (screen.application_cursor(), up) {
            (true, true) => "\x1bOA",
            (true, false) => "\x1bOB",
            (false, true) => "\x1b[A",
            (false, false) => "\x1b[B",
        }.to_string());
    }
    None
}

// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/terminal/flow_control.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
struct PtyWriter {
    queue: mpsc::SyncSender<(Vec<u8>, bool)>,
    pending_replies: Arc<std::sync::atomic::AtomicUsize>,
}

impl PtyWriter {
    fn start(mut output: impl Write + Send + 'static) -> std::io::Result<Self> {
        let (queue, rx) = mpsc::sync_channel::<(Vec<u8>, bool)>(1024);
        let pending_replies = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let pending = pending_replies.clone();
        thread::Builder::new().name("pty-write".into()).spawn(move || {
            for (bytes, reply) in rx {
                if output.write_all(&bytes).and_then(|_| output.flush()).is_err() { break; }
                if reply { pending.fetch_sub(1, Ordering::Relaxed); }
            }
        })?;
        Ok(Self { queue, pending_replies })
    }

    fn send(&self, bytes: &[u8], reply: bool) -> Result<()> {
        // Keep most slots available for typing even when an application floods terminal queries.
        if reply && self.pending_replies.load(Ordering::Relaxed) >= 128 { return Ok(()); }
        if reply { self.pending_replies.fetch_add(1, Ordering::Relaxed); }
        if let Err(error) = self.queue.try_send((bytes.to_vec(), reply)) {
            if reply { self.pending_replies.fetch_sub(1, Ordering::Relaxed); }
            return Err(anyhow!("PTY input unavailable: {error}"));
        }
        Ok(())
    }
}

/// Interactive ConPTY (Windows) / PTY (Unix) terminal session backed by `portable-pty`
/// and a real `vt100` ANSI 256/TrueColor screen grid emulator (supports TUI apps like
/// `claude`, `omp`, `opencode`, `vim`, `lazygit`, `htop`).
pub struct InteractivePtySession {
    master: Option<Box<dyn MasterPty + Send>>,
    writer: Option<PtyWriter>,
    child: Option<Box<dyn Child + Send + Sync>>,
    pub(super) extension_id: Option<u32>,
    extension_input: Option<String>,
    rx_raw: mpsc::Receiver<Vec<u8>>,
    parser: vt100::Parser,
    flow: Arc<OutputFlow>,
    shell: ShellState,
    history_len: usize,
    keyboard: KittyKeyboardState,
    cols: u16,
    rows: u16,
    scrollback_limit: usize,
    scrollback_offset: usize,
    running: Arc<AtomicBool>,
    draining_output: bool,
    pub osc_title: Option<String>,
    pub osc_cwd: Option<String>,
    /// Latest OSC 52 clipboard payload emitted by TUI apps (neovim, tmux, opencode, etc.).
    pending_osc52_clipboard: Option<String>,
    /// Retains incomplete trailing UTF-8 and ANSI sequences across PTY reads.
    pending_utf8: Vec<u8>,
    /// DEC Synchronized Output Mode (`CSI ? 2026 h` .. `CSI ? 2026 l`) anti-tearing state.
    sync_update_active: bool,
    sync_started_at: Option<Instant>,
    /// Last complete atomic frame snapshot returned during an in-progress synchronized TUI redraw.
    stable_frame_cache: Vec<TerminalStyledRow>,
    /// Original shell profile/command line the session was spawned with (e.g. `cmd /C dsh-tui --backend claude`).
    pub launch_command: String,
}

impl InteractivePtySession {
    pub fn spawn(
        shell_profile: &str,
        cwd: &str,
        cols: u16,
        rows: u16,
        initial_cmd: Option<&str>,
    ) -> Result<Self> {
        Self::spawn_with_scrollback(shell_profile, cwd, cols, rows, initial_cmd, 1500)
    }

    pub fn spawn_with_scrollback(
        shell_profile: &str,
        cwd: &str,
        cols: u16,
        rows: u16,
        initial_cmd: Option<&str>,
        scrollback_len: usize,
    ) -> Result<Self> {
        Self::spawn_configured(&Default::default(), shell_profile, cwd, cols, rows, initial_cmd, scrollback_len)
    }

    pub(super) fn spawn_configured(
        env: &vsix_ext::environment_collection::EnvironmentCollections,
        shell_profile: &str, cwd: &str, cols: u16, rows: u16,
        initial_cmd: Option<&str>, scrollback_len: usize,
    ) -> Result<Self> {
        let (mut cmd, is_ssh) = build_shell_command(shell_profile);
        let shell = ShellState::configure(&mut cmd, shell_profile);
        Self::spawn_command(cmd, is_ssh, shell, env, shell_profile, cwd, cols, rows, initial_cmd, scrollback_len)
    }

    pub(super) fn spawn_extension(program: &str, args: &[String], cwd: &str, cols: u16, rows: u16, scrollback: usize) -> Result<Self> {
        let mut cmd = CommandBuilder::new(program);
        for arg in args { cmd.arg(arg); }
        Self::spawn_command(cmd, false, ShellState::default(), &Default::default(), program, cwd, cols, rows, None, scrollback)
    }

    fn spawn_command(mut cmd: CommandBuilder, is_ssh: bool, shell: ShellState,
        env: &vsix_ext::environment_collection::EnvironmentCollections,
        shell_profile: &str, cwd: &str, cols: u16, rows: u16, initial_cmd: Option<&str>, scrollback_len: usize,
    ) -> Result<Self> {
        let pty_system = native_pty_system();
        let rows = rows.max(6);
        let cols = cols.max(40);
        let size = PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = pty_system
            .openpty(size)
            .context("failed to allocate native PTY pair")?;

        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Nakroth");
        // dsh-TUI's documented opt-out: embedded VT hosts cannot send ConPTY INPUT_RECORD keys.
        cmd.env("DSH_TUI_DISABLE_WIN32_INPUT_MODE", "1");
        cmd.env("FORCE_COLOR", "3");
        cmd.env("CLICOLOR", "1");
        cmd.env("PYTHONIOENCODING", "utf-8");
        cmd.env("LANG", "en_US.UTF-8");

        let cwd_trimmed = cwd.trim();
        if !cwd_trimmed.is_empty() && Path::new(cwd_trimmed).is_dir() {
            cmd.cwd(cwd_trimmed);
            if !is_ssh {
                for (k, v) in terminal_view::build_venv_env_overrides(Path::new(cwd_trimmed)) {
                    cmd.env(k, v);
                }
            }
        } else if let Ok(cur) = std::env::current_dir() {
            cmd.cwd(cur);
        }

        if !is_ssh && !env.is_empty() && !matches!(shell_profile, "wsl" | "wsl.exe") {
            let mut vars = cmd.iter_full_env_as_str().map(|(k,v)| (k.to_owned(), v.to_owned())).collect();
            env.apply(&mut vars, Some(0));
            for (key, value) in vars {
                if cmd.get_env(&key) != Some(std::ffi::OsStr::new(&value)) { cmd.env(key, value); }
            }
        }
        let child = pair
            .slave
            .spawn_command(cmd)
            .with_context(|| format!("failed to spawn PTY shell profile `{shell_profile}`"))?;

        // Drop slave immediately so EOF propagates to the master reader when the child exits.
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .context("failed to clone PTY master reader")?;
        let writer = pair
            .master
            .take_writer()
            .context("failed to take PTY master writer")?;

        let (tx_raw, rx_raw) = mpsc::sync_channel::<Vec<u8>>(128);
        let running = Arc::new(AtomicBool::new(true));
        let running_reader = Arc::clone(&running);
        let flow = Arc::new(OutputFlow::default());
        let reader_flow = flow.clone();

        thread::spawn(move || {
            let mut read_buf = [0u8; 8192];
            loop {
                match reader.read(&mut read_buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if !reader_flow.reserve(n) { break; }
                        if tx_raw.send(read_buf[..n].to_vec()).is_err() {
                            running_reader.store(false, Ordering::SeqCst);
                            return;
                        }
                    }
                    Err(_) => break,
                }
            }
            running_reader.store(false, Ordering::SeqCst);
        });

        let writer = PtyWriter::start(writer).context("failed to start PTY writer")?;
        if let Some(init) = initial_cmd.map(str::trim).filter(|s| !s.is_empty()) {
            writer.send(format!("{init}\r").as_bytes(), false)?;
        }

        let mut session = Self::screen(cols, rows, scrollback_len, rx_raw);
        session.master = Some(pair.master);
        session.writer = Some(writer);
        session.child = Some(child);
        session.flow = flow;
        session.running = running;
        session.shell = shell;
        session.launch_command = shell_profile.to_owned();
        Ok(session)
    }

    pub(super) fn extension_pty(cols: u16, rows: u16, scrollback: usize) -> Self {
        let mut session = Self::screen(cols, rows, scrollback, mpsc::channel().1);
        session.extension_input = Some(String::new());
        session
    }

    fn screen(cols: u16, rows: u16, scrollback_len: usize, rx_raw: mpsc::Receiver<Vec<u8>>) -> Self {
        let clamped_sb = scrollback_len.clamp(200, 15_000);
        Self {
            master: None, writer: None, child: None, extension_id: None, extension_input: None,
            rx_raw,
            parser: vt100::Parser::new(rows, cols, clamped_sb),
            flow: Default::default(), shell: Default::default(), history_len: 0,
            keyboard: KittyKeyboardState::default(),
            cols,
            rows,
            scrollback_limit: clamped_sb,
            scrollback_offset: 0,
            running: Arc::new(AtomicBool::new(true)),
            draining_output: false,
            osc_title: None,
            osc_cwd: None,
            pending_osc52_clipboard: None,
            pending_utf8: Vec::new(),
            sync_update_active: false,
            sync_started_at: None,
            stable_frame_cache: Vec::new(),
            launch_command: String::new(),
        }
    }

    pub(super) fn extension_output(&mut self, text: &str) {
        if self.extension_input.is_some() {
            // Virtual output may paint the screen but must never drive shell or clipboard integration.
            self.parser.process(text.as_bytes());
            self.refresh_history();
        }
    }

    pub(super) fn take_extension_input(&mut self) -> Option<String> {
        self.extension_input.as_mut().filter(|s| !s.is_empty()).map(std::mem::take)
    }

    pub(super) fn exit_code(&mut self) -> Option<i32> {
        self.child.as_mut()?.try_wait().ok()??.exit_code().try_into().ok()
    }

    /// Writes live input bytes (raw keystrokes, arrow escapes, `\r`, `\x03`) into the PTY.
    pub fn write_input(&mut self, data: &str) -> Result<()> {
        if let Some(input) = &mut self.extension_input {
            anyhow::ensure!(input.len() + data.len() <= 65536, "extension terminal input queue full");
            input.push_str(data);
            return Ok(());
        }
        let writer = self
            .writer
            .as_mut()
            .ok_or_else(|| anyhow!("PTY session writer is closed"))?;
        writer.send(data.as_bytes(), false)?;
        if data.contains(['\r', '\n']) && !self.shell.integration.executing() {
            self.shell.node_output = None;
        }
        if self.scrollback_offset > 0 {
            self.set_scrollback(0);
        }
        Ok(())
    }

    /// Writes clipboard paste text respecting VT100 Bracketed Paste mode (`CSI ? 2004 h`)
    /// so multiline pastes into TUI apps (`vim`, `omp`, `claude`, `bash`, `powershell`) stay intact.
    pub fn write_paste(&mut self, text: &str) -> Result<()> {
        let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
        if self.parser.screen().bracketed_paste() {
            let wrapped = format!("\x1b[200~{normalized}\x1b[201~");
            self.write_input(&wrapped)
        } else {
            self.write_input(&normalized)
        }
    }

    pub fn application_cursor(&self) -> bool {
        self.parser.screen().application_cursor()
    }

    pub fn keyboard_flags(&self) -> u8 {
        self.keyboard.flags()
    }

    pub fn sgr_mouse_active(&self) -> bool {
        use vt100::{MouseProtocolEncoding, MouseProtocolMode};
        self.parser.screen().mouse_protocol_mode() != MouseProtocolMode::None
            && self.parser.screen().mouse_protocol_encoding() == MouseProtocolEncoding::Sgr
    }

    pub fn wheel_sequence(&self, up: bool, col: usize, row: usize) -> Option<String> {
        sgr_wheel_sequence(self.parser.screen(), up, col, row)
    }

    /// Sends `Ctrl+C` (`\x03`) interrupt to the active PTY foreground process.
    pub fn send_ctrl_c(&mut self) {
        let _ = self.write_input("\x03");
    }

    /// Resizes both the OS PTY and the `vt100` emulator grid when dimensions change.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(40);
        let rows = rows.max(6);
        if cols == self.cols && rows == self.rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        // Guard against vt100 0.15.2 grid.rs:125 integer-underflow panic when resizing while scrolled back.
        self.parser.screen_mut().set_scrollback(0);
        self.scrollback_offset = 0;
        self.parser.screen_mut().set_size(rows, cols);
        self.refresh_history();
        if let Some(master) = self.master.as_ref() {
            let _ = master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    pub fn set_scrollback(&mut self, offset: usize) {
        if self.parser.screen().alternate_screen() {
            self.parser.screen_mut().set_scrollback(0);
            self.scrollback_offset = 0;
            return;
        }
        self.parser.screen_mut().set_scrollback(offset);
        self.scrollback_offset = self.parser.screen().scrollback();
    }

    pub fn process_id(&self) -> Option<u32> { self.child.as_ref()?.process_id() }

    pub fn history_usage(&self) -> (usize, usize) { (self.history_len, self.scrollback_limit) }

    pub fn scrollback(&self) -> usize {
        self.scrollback_offset
    }

    pub fn is_alternate_screen(&self) -> bool {
        self.parser.screen().alternate_screen()
    }

    pub fn cursor_position(&self) -> (u16, u16) {
        self.parser.screen().cursor_position()
    }

    pub fn size(&self) -> (u16, u16) {
        (self.cols, self.rows)
    }

    /// Replies to standard VT100/xterm/Kitty terminal capability queries (`ESC[6n`, `ESC[c`,
    /// `ESC[>c`, `ESC[?u`, `OSC 11;?`) so modern TUIs (`omp`, `claude`, `opencode`, `vim`)
    /// never hang or print broken capability fallback output inside ConPTY.
    fn respond_to_terminal_queries(&mut self, chunk: &[u8]) {
        let keyboard_reply = self.keyboard.feed(chunk);
        if !chunk.contains(&0x1B) && keyboard_reply.is_none() {
            return;
        }
        let mut reply = Vec::new();
        if let Some(response) = keyboard_reply {
            reply.extend_from_slice(response.as_bytes());
        }
        // DSR cursor position query: ESC [ 6 n
        if chunk.windows(4).any(|w| w == b"\x1b[6n") {
            let (r, c) = self.parser.screen().cursor_position();
            reply.extend_from_slice(format!("\x1b[{};{}R", r + 1, c + 1).as_bytes());
        }
        // Device status OK: ESC [ 5 n
        if chunk.windows(4).any(|w| w == b"\x1b[5n") {
            reply.extend_from_slice(b"\x1b[0n");
        }
        // DA1 primary device attributes: ESC [ c or ESC [ 0 c
        if chunk.windows(3).any(|w| w == b"\x1b[c") || chunk.windows(4).any(|w| w == b"\x1b[0c") {
            reply.extend_from_slice(b"\x1b[?62;22c");
        }
        // DA2 secondary device attributes: ESC [ > c or ESC [ > 0 c
        if chunk.windows(4).any(|w| w == b"\x1b[>c") || chunk.windows(5).any(|w| w == b"\x1b[>0c") {
            reply.extend_from_slice(b"\x1b[>0;276;0c");
        }
        // OSC 11 background color query: ESC ] 11 ; ?
        if chunk.windows(6).any(|w| w == b"\x1b]11;?") {
            reply.extend_from_slice(b"\x1b]11;rgb:1212/1212/1414\x07");
        }
        // XTWINOPS text area size in characters: ESC [ 18 t -> ESC [ 8 ; rows ; cols t
        if chunk.windows(5).any(|w| w == b"\x1b[18t") {
            reply.extend_from_slice(format!("\x1b[8;{};{}t", self.rows, self.cols).as_bytes());
        }
        // XTWINOPS cell size in pixels: ESC [ 16 t -> ESC [ 6 ; 16 ; 8 t
        if chunk.windows(5).any(|w| w == b"\x1b[16t") {
            reply.extend_from_slice(b"\x1b[6;16;8t");
        }
        if !reply.is_empty() {
            if let Some(writer) = self.writer.as_mut() {
                let _ = writer.send(&reply, true);
            }
        }
    }

    /// Splits a raw PTY byte slice into `(valid_prefix, incomplete_utf8_tail)` so multi-byte
    /// box-drawing/CJK/emoji codepoints split across `ReadFile` boundaries never corrupt into ``.
    fn split_incomplete_utf8_tail(bytes: &[u8]) -> (&[u8], &[u8]) {
        if bytes.is_empty() {
            return (bytes, &[]);
        }
        let check_len = bytes.len().min(3);
        for back in 1..=check_len {
            let idx = bytes.len() - back;
            let b = bytes[idx];
            // UTF-8 leading byte determines expected codepoint byte length
            let expected = if b & 0b1000_0000 == 0 {
                return (bytes, &[]); // ASCII terminator
            } else if b & 0b1110_0000 == 0b1100_0000 {
                2
            } else if b & 0b1111_0000 == 0b1110_0000 {
                3
            } else if b & 0b1111_1000 == 0b1111_0000 {
                4
            } else {
                continue; // continuation byte (10xxxxxx), keep scanning left
            };
            if back < expected {
                return (&bytes[..idx], &bytes[idx..]);
            }
            return (bytes, &[]);
        }
        (bytes, &[])
    }

    fn process_frame_bytes(&mut self, ready: &[u8]) {
        let (title, cwd) = crate::v113_features::parse_osc_title_and_cwd(ready);
        if let Some(t) = title {
            self.osc_title = Some(t);
        }
        if let Some(c) = cwd {
            self.osc_cwd = Some(c);
        }
        if let Some(clip) = crate::workspace_ui_helpers::parse_osc52_clipboard(ready) {
            self.pending_osc52_clipboard = Some(clip);
        }
        // vt100 0.15.2 does not implement CSI 3 J (Erase Saved Lines / clear scrollback).
        // Modern inline TUIs like `omp` emit `\x1b[3J` + `\x1b[2J` on startup/redraw; without
        // clearing scrollback here, old banners/logs persist above the live frame (double logo!).
        let has_csi_3j = ready.windows(4).rposition(|w| w == b"\x1b[3J");
        if let Some(pos_3j) = has_csi_3j {
            let was_alt = self.parser.screen().alternate_screen();
            let mut fresh = vt100::Parser::new(self.rows, self.cols, self.scrollback_limit);
            if was_alt {
                fresh.process(b"\x1b[?1049h");
            }
            let after = &ready[pos_3j + 4..];
            self.parser = fresh;
            self.shell = ShellState::reset(&self.shell);
            self.history_len = 0;
            if !after.is_empty() { self.feed_shell_output(after); }
            self.scrollback_offset = 0;
        } else {
            // Plain `CSI 2 J` (clear visible screen) must NOT reset the user's scrollback
            // position: streaming agent TUIs redraw constantly, and snapping to the bottom
            // on every redraw makes scroll-up impossible while an agent is running.
            self.feed_shell_output(ready);
        }
        self.respond_to_terminal_queries(ready);
    }

    /// Feeds all newly received PTY byte chunks into the VT100 parser and returns whether a visual
    /// frame update is ready (honoring DEC Synchronized Output `CSI ? 2026 h/l` to prevent tearing).
    pub fn poll_bytes(&mut self) -> bool {
        let mut any = false;
        let mut completed_frame = false;
        let mut coalesced = Vec::new();
        if !self.pending_utf8.is_empty() {
            coalesced.append(&mut self.pending_utf8);
        }
        let mut consumed = 0;
        // Drain up to 64KB per tick so rapid TUI redraws coalesce into one atomic frame
        while coalesced.len() < 65_536 {
            match self.rx_raw.try_recv() {
                Ok(chunk) => {
                    consumed += chunk.len();
                    coalesced.extend_from_slice(&chunk);
                    any = true;
                }
                Err(_) => break,
            }
        }
        self.draining_output = coalesced.len() >= 65_536;
        if !any {
            if !coalesced.is_empty() {
                self.pending_utf8 = coalesced;
            }
        } else {
            let (utf8_ready, utf8_tail) = Self::split_incomplete_utf8_tail(&coalesced);
            let (ready, ansi_tail) = split_incomplete_ansi_tail(utf8_ready);
            self.pending_utf8.extend_from_slice(ansi_tail);
            self.pending_utf8.extend_from_slice(utf8_tail);
            if !ready.is_empty() {
                // Apply boundaries in stream order: END(N), BEGIN(N+1) must retain N.
                let mut offset = 0;
                while let Some(relative) = ready[offset..].windows(8).position(|w|
                    w == b"\x1b[?2026h" || w == b"\x1b[?2026l") {
                    let boundary = offset + relative;
                    if boundary > offset {
                        self.process_frame_bytes(&ready[offset..boundary]);
                    }
                    if ready[boundary + 7] == b'h' {
                        if !self.sync_update_active {
                            self.stable_frame_cache = self.build_grid_rows_now();
                            self.sync_started_at = Some(Instant::now());
                        }
                        self.sync_update_active = true;
                    } else {
                        self.sync_update_active = false;
                        self.sync_started_at = None;
                        self.stable_frame_cache.clear();
                        completed_frame = true;
                    }
                    offset = boundary + 8;
                }
                if offset < ready.len() {
                    self.process_frame_bytes(&ready[offset..]);
                }
            }

            self.refresh_history();
            self.flow.acknowledge(consumed);
        }
        // Failsafe timeout (55ms) so an app that emits ?2026h without ?2026l never stalls paint
        if self.sync_update_active {
            if self
                .sync_started_at
                .map(|t| t.elapsed() >= Duration::from_millis(55))
                .unwrap_or(true)
            {
                self.sync_update_active = false;
                self.sync_started_at = None;
                self.stable_frame_cache.clear();
                any = true;
            }
        }
        completed_frame || (any && !self.sync_update_active)
    }

    pub fn plain_rows(&self) -> Vec<String> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let screen = self.parser.screen();
            let (rows, cols) = screen.size();
            let mut out = Vec::with_capacity(rows as usize);
            for r in 0..rows {
                let mut s = String::new();
                for c in 0..cols {
                    if let Some(cell) = screen.cell(r, c) {
                        if !cell.is_wide_continuation() {
                            let ch = cell.contents();
                            if ch.is_empty() {
                                s.push(' ');
                            } else {
                                s.push_str(&ch);
                            }
                        }
                    }
                }
                out.push(s.trim_end().to_string());
            }
            out
        }))
        .unwrap_or_default()
    }

    /// Backwards-compatible drain helper returning stripped text snippets when new PTY output arrived.
    pub fn poll_lines(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        while let Ok(chunk) = self.rx_raw.try_recv() {
            self.process_frame_bytes(&chunk);
            self.flow.acknowledge(chunk.len());
            let cleaned = strip_ansi_codes(&String::from_utf8_lossy(&chunk));
            for seg in cleaned.split('\n') {
                let s = seg.trim_end_matches('\r');
                if !s.is_empty() {
                    out.push(s.to_string());
                }
            }
        }
        self.refresh_history();
        out
    }

    /// Returns the plain visible text of the current VT100 viewport (used for Ctrl+Shift+C copy).
    pub fn visible_text(&self) -> String {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.parser.screen().contents()
        }))
        .unwrap_or_default()
    }

    /// Renders the current visible VT100 viewport into merged color spans for 120 FPS GPUI rendering.
    /// Returns the last stable atomic frame while DEC Synchronized Output (`CSI ? 2026 h`) is in progress.
    pub fn render_grid_rows(&self, _pane_focused: bool) -> Vec<TerminalStyledRow> {
        if self.sync_update_active && !self.stable_frame_cache.is_empty() {
            return self.stable_frame_cache.clone();
        }
        self.build_grid_rows_now()
    }

    fn build_grid_rows_now(&self) -> Vec<TerminalStyledRow> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let screen = self.parser.screen();
            let (rows, cols) = screen.size();
            let (cur_r, cur_c) = screen.cursor_position();
            let alt_screen = screen.alternate_screen();
            let cursor_visible = !screen.hide_cursor() && self.scrollback_offset == 0;
            let mut result = Vec::with_capacity(rows as usize);

            for r in 0..rows {
                let mut spans: Vec<TerminalStyledSpan> = Vec::new();
                let render_cols = if alt_screen {
                    cols as usize
                } else {
                    let mut last_non_empty_col: usize = 0;
                    for c in 0..cols {
                        let is_cur = cursor_visible && r == cur_r && c == cur_c;
                        if let Some(cell) = screen.cell(r, c) {
                            if is_cur
                                || (!cell.contents().is_empty() && cell.contents() != " ")
                                || cell.bgcolor() != vt100::Color::Default
                            {
                                last_non_empty_col = (c as usize) + 1;
                            }
                        }
                    }
                    last_non_empty_col.max(if cursor_visible && r == cur_r {
                        (cur_c as usize) + 1
                    } else {
                        0
                    })
                };

                for c in 0..render_cols as u16 {
                    let Some(cell) = screen.cell(r, c) else {
                        continue;
                    };
                    if cell.is_wide_continuation() {
                        continue;
                    }
                    let cell_w: u16 = if cell.is_wide() { 2 } else { 1 };
                    let is_cur = cursor_visible && r == cur_r && c == cur_c;
                    let ch = cell.contents();
                    let txt = if ch.is_empty() { " " } else { &ch };
                    let fg_rgb = vt100_color_to_rgb(cell.fgcolor());
                    let bg_rgb = vt100_color_to_rgb(cell.bgcolor());
                    let bold = cell.bold();
                    let dim = false;
                    let italic = cell.italic();
                    let underline = cell.underline();
                    let inverse = cell.inverse();

                    if !is_cur {
                        if let Some(last) = spans.last_mut() {
                            if !last.is_cursor
                                && last.fg_rgb == fg_rgb
                                && last.bg_rgb == bg_rgb
                                && last.bold == bold
                                && last.dim == dim
                                && last.italic == italic
                                && last.underline == underline
                                && last.inverse == inverse
                            {
                                last.text.push_str(txt);
                                last.col_count = last.col_count.saturating_add(cell_w);
                                continue;
                            }
                        }
                    }
                    spans.push(TerminalStyledSpan {
                        text: txt.to_string(),
                        col_count: cell_w,
                        fg_rgb,
                        bg_rgb,
                        bold,
                        dim,
                        italic,
                        underline,
                        inverse,
                        is_cursor: is_cur,
                    });
                }

                result.push(TerminalStyledRow { spans });
            }
            result
        }))
        .unwrap_or_default()
    }

    pub fn is_running(&self) -> bool {
        self.draining_output || self.running.load(Ordering::SeqCst)
    }

    /// Drains any pending OSC 52 clipboard text emitted by a TUI app inside this PTY.
    pub fn take_osc52_clipboard(&mut self) -> Option<String> {
        self.pending_osc52_clipboard.take()
    }

    pub fn link_at(&self, row: usize, col: usize, line: &str) -> Option<crate::v113_features::TerminalLinkTarget> {
        let screen = self.parser.screen();
        let mut byte = 0;
        for i in 0..col.min(self.cols as usize) {
            let cell = screen.cell(row as u16, i as u16)?;
            if !cell.is_wide_continuation() { byte += cell.contents().len().max(1); }
        }
        crate::v113_features::terminal_link_at(line, byte)
    }

    pub fn grid_cols(&self) -> usize {
        self.cols as usize
    }

    pub fn close(&mut self) {
        self.flow.close();
        self.running.store(false, Ordering::SeqCst);
        self.writer.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.master.take();
    }
}

/// Encodes an SGR 1006 mouse event (`\x1b[<btn;col;rowM` or `m`) for TUI apps (vim, btop, lazygit, omp).
pub fn encode_sgr_mouse(button: u8, col_1based: usize, row_1based: usize, pressed: bool) -> String {
    let suffix = if pressed { 'M' } else { 'm' };
    format!("\x1b[<{button};{};{}{suffix}", col_1based.max(1), row_1based.max(1))
}

/// Computes `(start_col, end_col_inclusive)` word boundaries around `col` for double-click terminal word selection.
pub fn select_word_bounds(line: &str, col: usize) -> (usize, usize) {
    let chars: Vec<char> = line.chars().collect();
    if chars.is_empty() {
        return (0, 0);
    }
    let idx = col.min(chars.len().saturating_sub(1));
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '\\');
    if !is_word(chars[idx]) {
        return (idx, idx);
    }
    let mut lo = idx;
    while lo > 0 && is_word(chars[lo - 1]) {
        lo -= 1;
    }
    let mut hi = idx;
    while hi + 1 < chars.len() && is_word(chars[hi + 1]) {
        hi += 1;
    }
    (lo, hi)
}

/// Extracts exact character-level `(row, col)` selection text across single or multiple terminal rows.
pub fn extract_char_selection(
    rows: &[String],
    anchor: (usize, usize),
    end: (usize, usize),
) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let ((r0, c0), (r1, c1)) = if anchor <= end {
        (anchor, end)
    } else {
        (end, anchor)
    };
    let r0 = r0.min(rows.len() - 1);
    let r1 = r1.min(rows.len() - 1);
    let mut out = Vec::new();
    for r in r0..=r1 {
        let chars: Vec<char> = rows[r].chars().collect();
        if chars.is_empty() {
            out.push(String::new());
            continue;
        }
        let lo = if r == r0 { c0.min(chars.len()) } else { 0 };
        let hi_excl = if r == r1 {
            (c1.saturating_add(1)).min(chars.len())
        } else {
            chars.len()
        };
        if lo < hi_excl {
            let slice: String = chars[lo..hi_excl].iter().collect();
            out.push(slice.trim_end().to_string());
        } else {
            out.push(String::new());
        }
    }
    out.join("\n")
}

impl Drop for InteractivePtySession {
    fn drop(&mut self) {
        self.close();
    }
}

/// Encode a key using the terminal's negotiated kitty keyboard disambiguation mode.
pub fn encode_terminal_keystroke_with_mode(
    key: &str,
    key_char: Option<&str>,
    ctrl: bool,
    shift: bool,
    alt: bool,
    app_cursor: bool,
    keyboard_flags: u8,
) -> Option<String> {
    if keyboard_flags & 1 != 0 {
        let modifier = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
        if matches!(key, "enter" | "return") {
            return Some(if modifier > 1 {
                format!("\x1b[13;{modifier}u")
            } else {
                "\r".into()
            });
        }
    }
    encode_terminal_keystroke(key, key_char, ctrl, shift, alt, app_cursor)
}

/// Encodes a GPUI keyboard event into canonical VT100 / xterm escape sequences.
/// Supports `DECCKM` (`application_cursor`), xterm modifier codes (`Shift`=2, `Alt`=3, `Ctrl`=5,
/// `Ctrl+Shift`=6, `Ctrl+Alt`=7, etc.), `Home`/`End`/`PageUp`/`PageDown`, `F1..F12`,
/// `Ctrl+Space`/`[`/`\\`/`]`/`/`, and `Alt+<char>` escapes cleanly.
pub fn encode_terminal_keystroke(
    key: &str,
    key_char: Option<&str>,
    ctrl: bool,
    shift: bool,
    alt: bool,
    app_cursor: bool,
) -> Option<String> {
    let k = match key {
        "arrowup" => "up",
        "arrowdown" => "down",
        "arrowright" => "right",
        "arrowleft" => "left",
        other => other,
    };
    let mod_code: u8 = 1 + if shift { 1 } else { 0 } + if alt { 2 } else { 0 } + if ctrl { 4 } else { 0 };

    if matches!(k, "up" | "down" | "right" | "left" | "home" | "end") {
        let final_ch = match k {
            "up" => 'A',
            "down" => 'B',
            "right" => 'C',
            "left" => 'D',
            "home" => 'H',
            "end" => 'F',
            _ => unreachable!(),
        };
        if mod_code == 1 {
            let prefix = if app_cursor { "\x1bO" } else { "\x1b[" };
            return Some(format!("{prefix}{final_ch}"));
        }
        return Some(format!("\x1b[1;{mod_code}{final_ch}"));
    }

    if let Some(tilde_num) = match k {
        "insert" => Some(2),
        "delete" => Some(3),
        "pageup" => Some(5),
        "pagedown" => Some(6),
        "f5" => Some(15),
        "f6" => Some(17),
        "f7" => Some(18),
        "f8" => Some(19),
        "f9" => Some(20),
        "f10" => Some(21),
        "f11" => Some(23),
        "f12" => Some(24),
        _ => None,
    } {
        if mod_code == 1 {
            return Some(format!("\x1b[{tilde_num}~"));
        }
        return Some(format!("\x1b[{tilde_num};{mod_code}~"));
    }

    if let Some(fn_ch) = match k {
        "f1" => Some('P'),
        "f2" => Some('Q'),
        "f3" => Some('R'),
        "f4" => Some('S'),
        _ => None,
    } {
        if mod_code == 1 {
            return Some(format!("\x1bO{fn_ch}"));
        }
        return Some(format!("\x1b[1;{mod_code}{fn_ch}"));
    }

    if ctrl {
        match k {
            "backspace" => return Some(if alt { "\x1b\x17" } else { "\x17" }.to_string()),
            "space" | "2" | "@" => return Some("\x00".to_string()),
            "[" => return Some("\x1b".to_string()),
            "\\" => return Some("\x1c".to_string()),
            "]" => return Some("\x1d".to_string()),
            "^" | "6" => return Some("\x1e".to_string()),
            "_" | "-" | "/" => return Some("\x1f".to_string()),
            _ if k.len() == 1 => {
                let b = k.as_bytes()[0].to_ascii_lowercase();
                if (b'a'..=b'z').contains(&b) {
                    let ctrl_ch = (b - b'a' + 1) as char;
                    return Some(if alt {
                        format!("\x1b{ctrl_ch}")
                    } else {
                        ctrl_ch.to_string()
                    });
                }
            }
            _ => {}
        }
    }

    match k {
        "enter" | "return" => Some(if shift || alt { "\x1b\r" } else { "\r" }.to_string()),
        "backspace" => Some(if alt { "\x1b\x7f" } else { "\x7f" }.to_string()),
        "tab" => Some(if shift { "\x1b[Z" } else { "\t" }.to_string()),
        "escape" => Some("\x1b".to_string()),
        "space" => Some(if alt { "\x1b " } else { " " }.to_string()),
        "control" | "shift" | "alt" | "platform" | "meta" | "capslock" | "numlock"
        | "scrolllock" => None,
        _ => {
            let typed = key_char.filter(|s| !s.is_empty() && !s.chars().any(char::is_control))?;
            if alt {
                Some(format!("\x1b{typed}"))
            } else {
                Some(typed.to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct FinishedChild;
    impl portable_pty::ChildKiller for FinishedChild {
        fn kill(&mut self) -> std::io::Result<()> { Ok(()) }
        fn clone_killer(&self) -> Box<dyn portable_pty::ChildKiller + Send + Sync> { Box::new(Self) }
    }
    impl portable_pty::Child for FinishedChild {
        fn try_wait(&mut self) -> std::io::Result<Option<portable_pty::ExitStatus>> { Ok(Some(portable_pty::ExitStatus::with_exit_code(0))) }
        fn wait(&mut self) -> std::io::Result<portable_pty::ExitStatus> { Ok(portable_pty::ExitStatus::with_exit_code(0)) }
        fn process_id(&self) -> Option<u32> { None }
        #[cfg(windows)]
        fn as_raw_handle(&self) -> Option<std::os::windows::io::RawHandle> { None }
    }

    #[test]
    fn extension_terminal_virtual_screen_never_spawns_or_drives_clipboard() {
        let mut session = InteractivePtySession::extension_pty(80, 20, 500);
        assert_eq!(session.process_id(), None);
        session.extension_output("hello\x1b]52;c;b2s=\x07");
        assert!(session.visible_text().contains("hello"));
        assert!(session.take_osc52_clipboard().is_none());
        session.write_input("abc\r").unwrap();
        assert_eq!(session.take_extension_input().as_deref(), Some("abc\r"));
        assert!(session.take_extension_input().is_none());
        assert!(session.write_input(&"x".repeat(65537)).is_err());
        let (mut native, _) = frame_session();
        native.extension_output("ignored");
        assert!(!native.visible_text().contains("ignored"));
        assert_eq!(native.exit_code(), Some(0));
    }

    fn frame_session() -> (InteractivePtySession, mpsc::Sender<Vec<u8>>) {
        let (tx, rx_raw) = mpsc::channel();
        (InteractivePtySession {
            master: None, writer: None, child: Some(Box::new(FinishedChild)), rx_raw, extension_id: None, extension_input: None,
            flow: Default::default(), shell: Default::default(), history_len: 0,
            parser: vt100::Parser::new(6, 40, 200), keyboard: KittyKeyboardState::default(),
            cols: 40, rows: 6, scrollback_limit: 200, scrollback_offset: 0,
            draining_output: false, running: Arc::new(AtomicBool::new(false)), osc_title: None, osc_cwd: None,
            pending_osc52_clipboard: None, pending_utf8: Vec::new(),
            sync_update_active: false, sync_started_at: None, stable_frame_cache: Vec::new(),
            launch_command: String::new(),
        }, tx)
    }

    #[test]
    fn nk12_interactive_node_diagnostics_span_frames_and_stop_at_prompt() {
        let (mut pty, tx) = frame_session();
        pty.begin_node_output();
        tx.send(b"\x1b]633;A\x07> \x1b]633;B\x07\x1b]633;C\x07\r\nD:\\work\\app.js:4\r\nfoo()\r\n^\r\n\r\n\x1b[31mReferenceEr".to_vec()).unwrap();
        pty.poll_bytes();
        assert!(pty.take_node_problem().is_none());
        tx.send(b"ror: foo is not defined\x1b[0m\r\n\x1b]633;D;1\x07".to_vec()).unwrap();
        pty.poll_bytes();
        let problem = pty.take_node_problem().unwrap();
        assert_eq!(problem.message, "ReferenceError: foo is not defined");
        assert_eq!(problem.line, 4);
        pty.begin_node_output();
        tx.send(b"\x1b]633;A\x07> \x1b]633;B\x07\x1b]633;C\x07ok\r\n\x1b]633;D;0\x07other.js:2\r\nx\r\n^\r\nError: later command\r\n".to_vec()).unwrap();
        pty.poll_bytes();
        assert!(pty.take_node_problem().is_none());
        tx.send(b"other.js:2\r\nx\r\n^\r\nError: unrelated\r\n".to_vec()).unwrap();
        pty.poll_bytes();
        assert!(pty.take_node_problem().is_none());
    }

    #[test]
    fn terminal_find_reaches_history_without_moving_the_screen() {
        let (mut pty, tx) = frame_session();
        tx.send(b"needle\r\n1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9\r\n10\r\n11\r\n12\r\n13\r\nneedle".to_vec()).unwrap();
        pty.poll_bytes();
        assert_eq!(pty.history_len(), 9);
        assert_eq!(pty.find_rows("NEEDLE"), [0, 14]);
        assert_eq!(pty.scrollback(), 0);
        pty.reveal_row(0);
        assert_eq!(pty.plain_rows()[0], "needle");
        pty.reveal_row(14);
        assert_eq!(pty.scrollback(), 0);
        tx.send(b"\x1b[3J".to_vec()).unwrap();
        pty.poll_bytes();
        assert!(pty.find_rows("needle").is_empty());
    }

    #[test]
    fn terminal_sticky_header_tracks_the_command_above_the_view() {
        let (mut pty, tx) = frame_session();
        pty.shell.integration.nonce = "nonce".into();
        for command in ["first", "second"] {
            tx.send(format!("\x1b]633;A\x07> \x1b]633;B\x07\x1b]633;E;{command};nonce\x07\x1b]633;C\x07\r\n1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n\x1b]633;D;0\x07").into_bytes()).unwrap();
            pty.poll_bytes();
        }
        assert_eq!(pty.command_status(), Some(("second", Some(0))));
        pty.set_scrollback(pty.history_len() - 2);
        assert_eq!(pty.command_status(), Some(("first", Some(0))));
    }

    #[test]
    fn terminal_suggestions_filter_the_live_prompt_and_skip_fullscreen_programs() {
        let (mut pty, tx) = frame_session();
        tx.send(b"\x1b]633;A\x07PS> \x1b]633;B\x07git st".to_vec()).unwrap();
        pty.poll_bytes();
        assert_eq!(pty.suggestions(), ["git status"]);
        tx.send(b"\x1b[?1049h".to_vec()).unwrap();
        pty.poll_bytes();
        assert!(pty.suggestions().is_empty());
    }

    #[test]
    fn shell_commands_survive_fragmented_osc_and_preserve_exit_status() {
        let (mut pty, tx) = frame_session();
        pty.shell.integration.nonce = "nonce".into();
        for part in ["\x1b]633;A\x07> \x1b]633;B\x07\x1b]633;E;git status;no", "nce\x07\x1b]633;C\x07", "\x1b]633;D;2\x07\x1b]633;A\x07> \x1b]633;B\x07"] {
            tx.send(part.as_bytes().to_vec()).unwrap();
            pty.poll_bytes();
        }
        assert_eq!(pty.command_status(), Some(("git status", Some(2))));
        assert_eq!(pty.suggestions()[0], "git status");
    }

    #[test]
    fn terminal_drains_final_output_before_reporting_exit() {
        let (mut session, tx) = frame_session();
        tx.send(vec![b'x'; 65536]).unwrap();
        tx.send(b"\r\nFINAL".to_vec()).unwrap();
        drop(tx);
        session.poll_bytes();
        assert!(session.is_running(), "exit signalled with unread terminal output");
        session.poll_bytes();
        assert!(session.plain_rows().iter().any(|line| line.contains("FINAL")));
        assert!(!session.is_running());
    }

    #[test]
    fn blocked_pty_output_does_not_block_input_or_reorder_keys() {
        struct Sink(mpsc::Sender<Vec<u8>>, mpsc::Receiver<()>);
        impl Write for Sink {
            fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
                self.0.send(data.to_vec()).unwrap();
                self.1.recv_timeout(Duration::from_secs(3)).unwrap();
                Ok(data.len())
            }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }
        let (record, reads) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        let writer = PtyWriter::start(Sink(record, wait)).unwrap();
        writer.send(b"first", false).unwrap();
        assert_eq!(reads.recv_timeout(Duration::from_secs(2)).unwrap(), b"first");
        writer.send(b"reply", true).unwrap();
        writer.send(b"last", false).unwrap();
        for expected in [b"reply".as_slice(), b"last"] {
            release.send(()).unwrap();
            assert_eq!(reads.recv_timeout(Duration::from_secs(2)).unwrap(), expected);
        }
        release.send(()).unwrap();
    }

    #[test]
    fn synchronized_frame_markers_survive_every_read_split() {
        for split in 1..8 {
            let (mut session, tx) = frame_session();
            tx.send(b"old".to_vec()).unwrap();
            session.poll_bytes();
            let old = format!("{:?}", session.render_grid_rows(false));
            tx.send(b"\x1b[?2026h"[..split].to_vec()).unwrap();
            session.poll_bytes();
            let mut rest = b"\x1b[?2026h"[split..].to_vec();
            rest.extend_from_slice(b"\rnew");
            tx.send(rest).unwrap();
            assert!(!session.poll_bytes(), "partial frame exposed at split {split}");
            assert_eq!(format!("{:?}", session.render_grid_rows(false)), old);
            tx.send(b"\x1b[?2026l"[..split].to_vec()).unwrap();
            session.poll_bytes();
            tx.send(b"\x1b[?2026l"[split..].to_vec()).unwrap();
            assert!(session.poll_bytes());
            assert!(!session.sync_update_active);
            assert!(session.visible_text().starts_with("new"));
        }
    }

    #[test]
    fn synchronized_frame_preserves_latest_complete_frame_between_batches() {
        let (mut session, tx) = frame_session();
        tx.send(b"old\x1b[?2026h\rnew".to_vec()).unwrap();
        session.poll_bytes();
        tx.send(b"\x1b[?2026l\x1b[?2026h\rnext".to_vec()).unwrap();
        assert!(session.poll_bytes(), "completed frame must trigger paint even while next is pending");
        assert!(session.sync_update_active);
        let stable = format!("{:?}", session.render_grid_rows(false));
        assert!(stable.contains("new"), "latest complete frame missing: {stable}");
        assert!(!stable.contains("next"));
    }

    #[test]
    fn strips_csi_osc_and_control_ansi_sequences() {
        let raw = "\x1b]0;C:\\Windows\\System32\\cmd.exe\x07\x1b[?25l\x1b[38;2;255;31;75mNAKROTH\x1b[0m ready\r\n";
        assert_eq!(strip_ansi_codes(raw), "NAKROTH ready\n");
    }

    #[test]
    fn handles_carriage_return_overwrite_and_backspace() {
        let raw = "Loading 10%\rLoading 100%\r\nfooX\x08bar";
        assert_eq!(strip_ansi_codes(raw), "Loading 100%\nfoobar");
    }

    #[test]
    fn splits_incomplete_ansi_sequence_at_chunk_boundary() {
        let chunk = b"hello \x1b[38;2;255";
        let (ready, tail) = split_incomplete_ansi_tail(chunk);
        assert_eq!(ready, b"hello ");
        assert_eq!(tail, b"\x1b[38;2;255");

        let complete = b"hello \x1b[32mgreen\x1b[0m";
        let (ready2, tail2) = split_incomplete_ansi_tail(complete);
        assert_eq!(ready2, complete);
        assert!(tail2.is_empty());
    }

    #[test]
    fn parses_ssh_shell_profile_arguments() {
        let args = split_shell_args("ssh -i \"C:\\Users\\Me\\id_ed25519\" root@10.0.0.5 -p 2222");
        assert_eq!(
            args,
            vec![
                "ssh",
                "-i",
                r"C:\Users\Me\id_ed25519",
                "root@10.0.0.5",
                "-p",
                "2222"
            ]
        );
    }

    #[test]
    fn supports_vscode_char_selection_word_bounds_and_sgr_mouse() {
        let rows = vec![
            "cargo test --release -j 2".to_string(),
            "running 64 tests".to_string(),
        ];
        assert_eq!(extract_char_selection(&rows, (0, 6), (0, 9)), "test");
        assert_eq!(
            extract_char_selection(&rows, (0, 11), (1, 6)),
            "--release -j 2\nrunning"
        );
        assert_eq!(select_word_bounds("src/lib.rs:42 error", 5), (0, 12));
        assert_eq!(encode_sgr_mouse(0, 12, 5, true), "\x1b[<0;12;5M");
        assert_eq!(encode_sgr_mouse(0, 12, 5, false), "\x1b[<0;12;5m");
    }

    #[test]
    fn preserves_split_multibyte_utf8_box_drawing_chars() {
        // '─' is UTF-8 [0xE2, 0x94, 0x80]
        let split_chunk = b"border \xe2\x94";
        let (ready, tail) = InteractivePtySession::split_incomplete_utf8_tail(split_chunk);
        assert_eq!(ready, b"border ");
        assert_eq!(tail, b"\xe2\x94");

        let mut merged = tail.to_vec();
        merged.push(0x80);
        let (ready2, tail2) = InteractivePtySession::split_incomplete_utf8_tail(&merged);
        assert_eq!(std::str::from_utf8(ready2).unwrap(), "─");
        assert!(tail2.is_empty());
    }

    #[test]
    fn csi_3j_clears_scrollback_and_snaps_to_live() {
        let mut parser = vt100::Parser::new(6, 40, 200);
        for i in 0..20 {
            parser.process(format!("old-banner-line-{i}\r\n").as_bytes());
        }
        parser.screen_mut().set_scrollback(10);
        assert!(parser.screen().scrollback() > 0);
        let chunk = b"stale\x1b[3J\x1b[Hfresh-omp-frame";
        let pos_3j = chunk.windows(4).rposition(|w| w == b"\x1b[3J").unwrap();
        let mut fresh = vt100::Parser::new(6, 40, 200);
        fresh.process(&chunk[pos_3j + 4..]);
        fresh.screen_mut().set_scrollback(10);
        assert_eq!(fresh.screen().scrollback(), 0);
        assert!(fresh.screen().contents().contains("fresh-omp-frame"));
        assert!(!fresh.screen().contents().contains("old-banner"));
    }

    #[test]
    fn scrollback_beyond_visible_rows_renders_without_panic() {
        let mut parser = vt100::Parser::new(6, 40, 200);
        for i in 0..20 {
            parser.process(format!("line-{i}\r\n").as_bytes());
        }
        parser.screen_mut().set_scrollback(12);
        assert_eq!(parser.screen().scrollback(), 12);
        assert!(parser.screen().cell(0, 0).is_some());
        assert!(!parser.screen().contents().is_empty());
    }

    #[test]
    fn modified_enter_keeps_cli_newline_distinct_from_submit() {
        assert_eq!(encode_terminal_keystroke("enter", None, false, false, false, false).as_deref(), Some("\r"));
        assert_eq!(encode_terminal_keystroke("enter", None, false, true, false, false).as_deref(), Some("\x1b\r"));
        assert_eq!(encode_terminal_keystroke("enter", None, false, false, true, false).as_deref(), Some("\x1b\r"));
    }

    #[test]
    fn kitty_keyboard_enter_modifiers_follow_negotiated_mode() {
        let mut mode = KittyKeyboardState::default();
        assert_eq!(mode.feed(b"\x1b[?u"), Some("\x1b[?0u".to_string()));
        assert_eq!(mode.feed(b"\x1b[>1u"), None);
        assert_eq!(mode.feed(b"\x1b[?u"), Some("\x1b[?1u".to_string()));
        assert_eq!(encode_terminal_keystroke_with_mode("enter", None, true, false, false, false, mode.flags()).as_deref(), Some("\x1b[13;5u"));
        assert_eq!(encode_terminal_keystroke_with_mode("enter", None, false, true, false, false, mode.flags()).as_deref(), Some("\x1b[13;2u"));
        assert_eq!(encode_terminal_keystroke_with_mode("enter", None, false, false, false, false, mode.flags()).as_deref(), Some("\r"));
        assert_eq!(mode.feed(b"\x1b[<u"), None);
        assert_eq!(encode_terminal_keystroke_with_mode("enter", None, true, false, false, false, mode.flags()).as_deref(), Some("\r"));
    }

    #[test]
    fn kitty_keyboard_escape_sequences_split_across_reads() {
        let mut mode = KittyKeyboardState::default();
        assert_eq!(mode.feed(b"\x1b[>"), None);
        assert_eq!(mode.feed(b"1u\x1b[?"), None);
        assert_eq!(mode.feed(b"u"), Some("\x1b[?1u".to_string()));
        assert_eq!(mode.feed(b"\x1b[<1u"), None);
        assert_eq!(encode_terminal_keystroke_with_mode("enter", None, true, false, false, false, mode.flags()).as_deref(), Some("\r"));
    }

    #[test]
    fn kitty_keyboard_reset_clears_negotiated_mode() {
        let mut mode = KittyKeyboardState::default();
        mode.feed(b"\x1b[>1u");
        assert_eq!(mode.flags(), 1);
        mode.feed(b"\x1bc");
        assert_eq!(mode.flags(), 0);
    }

    #[test]
    fn wheel_events_require_sgr_mouse_mode_and_use_pointer_cell() {
        let mut parser = vt100::Parser::new(24, 80, 200);
        parser.process(b"\x1b[?1049h");
        assert_eq!(sgr_wheel_sequence(parser.screen(), true, 21, 7).as_deref(), Some("\x1b[A"));
        assert_eq!(sgr_wheel_sequence(parser.screen(), false, 21, 7).as_deref(), Some("\x1b[B"));
        parser.process(b"\x1b[?1h");
        assert_eq!(sgr_wheel_sequence(parser.screen(), true, 21, 7).as_deref(), Some("\x1bOA"));
        parser.process(b"\x1b[?1l");
        parser.process(b"\x1b[?1000h\x1b[?1006h");
        assert_eq!(sgr_wheel_sequence(parser.screen(), true, 21, 7).as_deref(), Some("\x1b[<64;21;7M"));
        assert_eq!(sgr_wheel_sequence(parser.screen(), false, 3, 2).as_deref(), Some("\x1b[<65;3;2M"));
        parser.process(b"\x1b[?1006l");
        // 1000 tracking is still on, so fall back to a legacy X10 wheel report (not arrows).
        assert_eq!(sgr_wheel_sequence(parser.screen(), true, 21, 7).as_deref(), Some("\x1b[M`5'"));
        parser.process(b"\x1b[?1000l\x1b[?1049l");
        assert_eq!(sgr_wheel_sequence(parser.screen(), true, 21, 7), None);
    }

    #[test]
    fn encodes_terminal_arrows_decckm_and_modifiers() {
        assert_eq!(encode_terminal_keystroke("up", None, false, false, false, false).as_deref(), Some("\x1b[A"));
        assert_eq!(encode_terminal_keystroke("up", None, false, false, false, true).as_deref(), Some("\x1bOA"));
        assert_eq!(encode_terminal_keystroke("arrowright", None, true, false, false, false).as_deref(), Some("\x1b[1;5C"));
        assert_eq!(encode_terminal_keystroke("left", None, false, true, false, true).as_deref(), Some("\x1b[1;2D"));
        assert_eq!(encode_terminal_keystroke("down", None, false, false, true, false).as_deref(), Some("\x1b[1;3B"));
        assert_eq!(encode_terminal_keystroke("f", Some("f"), false, false, true, false).as_deref(), Some("\x1bf"));
        assert_eq!(encode_terminal_keystroke("space", None, true, false, false, false).as_deref(), Some("\x00"));
    }
}
