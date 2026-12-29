use super::shell_integration::{BufferPoint, Command, ShellEvent, ShellIntegration};
use super::InteractivePtySession;
use portable_pty::CommandBuilder;
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};

const HIGH: usize = 100_000;
const LOW: usize = 5_000;

#[derive(Default)]
struct Budget {
    pending: usize,
    closed: bool,
}

#[derive(Default)]
pub(super) struct OutputFlow {
    state: Mutex<Budget>,
    resumed: Condvar,
}

impl OutputFlow {
    pub(super) fn reserve(&self, size: usize) -> bool {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if s.pending >= HIGH {
            s = self.resumed.wait_while(s, |s| !s.closed && s.pending > LOW)
                .unwrap_or_else(|e| e.into_inner());
        }
        if s.closed { return false; }
        s.pending += size;
        true
    }

    pub(super) fn acknowledge(&self, size: usize) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.pending = s.pending.saturating_sub(size);
        if s.pending <= LOW { self.resumed.notify_one(); }
    }

    pub(super) fn close(&self) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        self.resumed.notify_all();
    }
}

#[derive(Default)]
pub(super) struct ShellState {
    pub(super) integration: ShellIntegration,
    pub(super) node_output: Option<String>,
    node_problem: Option<vsix_ext::tasks_runner::MatchedProblem>,
    marks: VecDeque<(usize, Command)>,
    start_row: usize,
    history: VecDeque<String>,
    prompt: bool,
}

impl ShellState {
    pub(super) fn reset(old: &Self) -> Self {
        Self { integration: ShellIntegration::new(old.integration.nonce.clone()), ..Default::default() }
    }

    pub(super) fn configure(cmd: &mut CommandBuilder, profile: &str) -> Self {
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let profile = profile.trim().to_ascii_lowercase();
        if (cfg!(windows) && matches!(profile.as_str(), "" | "powershell" | "powershell.exe"))
            || (matches!(profile.as_str(), "pwsh" | "pwsh.exe") && super::resolve_pwsh_path().is_some()) {
            cmd.arg("-NoExit");
            cmd.arg("-Command");
            cmd.arg(include_str!("integration.ps1").replace("__NONCE__", &nonce));
        }
        Self { integration: ShellIntegration::new(nonce), ..Default::default() }
    }
}

impl InteractivePtySession {
    pub(crate) fn begin_node_output(&mut self) {
        self.shell.node_output = Some(String::new());
        self.shell.node_problem = None;
    }

    pub(crate) fn take_node_problem(&mut self) -> Option<vsix_ext::tasks_runner::MatchedProblem> {
        self.shell.node_problem.take()
    }

    pub(super) fn feed_shell_output(&mut self, bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes);
        let sequences = self.shell.integration.scan(&text);
        if let Some(output) = &mut self.shell.node_output {
            let end = sequences.iter().find(|seq| {
                let mut parts = seq.payload.split(';');
                matches!((parts.next(), parts.next()), (Some("633" | "133"), Some("D")))
            });
            let text = end.map_or(text.as_ref(), |seq| &text[..seq.start]);
            crate::ide_runtime::append_node_output(output, &super::strip_ansi_codes(text));
            if text.contains('\n') && output.contains("Error") {
                if let Some((complete, _)) = output.rsplit_once('\n') {
                    self.shell.node_problem = vsix_ext::tasks_runner::node_problem(complete);
                    if self.shell.node_problem.is_some() { self.shell.node_output = None; }
                }
            }
        }
        let mut offset = 0;
        for seq in sequences {
            if text.len() == bytes.len() {
                self.parser.process(&bytes[offset..seq.end]);
                offset = seq.end;
                self.refresh_history();
            }
            let (row, col) = self.cursor_position();
            let point = BufferPoint { line: (self.history_len + row as usize) as i64, column: col as usize };
            let payload = seq.payload.as_str();
            match payload {
                "633;B" | "133;B" => {
                    self.shell.prompt = true;
                    self.shell.start_row = point.line as usize;
                }
                "633;C" | "133;C" | "633;A" | "133;A" => self.shell.prompt = false,
                _ => {}
            }
            for event in self.shell.integration.handle(payload, point) {
                match event {
                    ShellEvent::Cwd(_) => self.osc_cwd = self.shell.integration.cwd().map(str::to_owned),
                    ShellEvent::CommandExecuted(cmd) => {
                        if self.shell.marks.len() >= 100 { self.shell.marks.pop_front(); }
                        self.shell.marks.push_back((self.shell.start_row, cmd));
                    }
                    ShellEvent::CommandFinished(cmd) => {
                        self.shell.node_output = None;
                        let line = &cmd.command_line;
                        if cmd.is_trusted && !line.is_empty() && line.len() <= 512 && !line.chars().any(char::is_control) {
                            self.shell.history.retain(|s| s != line);
                            self.shell.history.push_front(line.clone());
                            self.shell.history.truncate(100);
                        }
                        if let Some((_, current)) = self.shell.marks.back_mut() { *current = cmd; }
                    }
                    ShellEvent::CommandDetectionAdded => {}
                }
            }
        }
        if offset < bytes.len() { self.parser.process(&bytes[offset..]); }
    }

    pub fn prompt_prefix(&self) -> Option<String> {
        if self.is_alternate_screen() || !self.shell.prompt || self.shell.integration.executing() || self.scrollback() != 0 {
            return None;
        }
        let (start, _) = self.shell.integration.command_start_point()?;
        let (row, col) = self.cursor_position();
        if start.line != (self.history_len + row as usize) as i64 || usize::from(col) < start.column { return None; }
        let mut prefix = String::new();
        for c in start.column as u16..col {
            let cell = self.parser.screen().cell(row, c)?;
            if cell.is_wide_continuation() { continue; }
            if cell.contents().is_empty() { prefix.push(' '); } else { prefix.push_str(cell.contents()); }
        }
        Some(prefix)
    }

    pub fn command_status(&self) -> Option<(&str, Option<i32>)> {
        if self.scrollback_offset > 0 && self.history_len == self.scrollback_limit { return None; }
        let top = self.history_len.saturating_sub(self.scrollback_offset);
        let (_, cmd) = self.shell.marks.iter().rev().find(|(line, _)| self.scrollback_offset == 0 || *line <= top)?;
        Some((if cmd.is_trusted { cmd.command_line.as_str() } else { "" }, cmd.exit_code))
    }

    pub fn suggestions(&self) -> Vec<String> {
        let Some(prefix) = self.prompt_prefix() else { return Vec::new() };
        let mut items: Vec<_> = self.shell.history.iter().take(6).cloned().collect();
        for cmd in ["git status", "git diff", "git log --oneline", "cargo check", "cargo test", "npm run"] {
            if !items.iter().any(|s| s == cmd) { items.push(cmd.into()); }
        }
        items.retain(|item| item.starts_with(&prefix) && item.len() > prefix.len());
        items
    }

    pub(super) fn refresh_history(&mut self) {
        let screen = self.parser.screen_mut();
        let offset = if screen.alternate_screen() { 0 } else { screen.scrollback() };
        screen.set_scrollback(usize::MAX);
        let length = screen.scrollback();
        if length == self.scrollback_limit && self.history_len < length {
            self.shell.marks.clear();
        }
        self.history_len = length;
        screen.set_scrollback(offset);
        self.scrollback_offset = screen.scrollback();
    }

    pub fn history_len(&self) -> usize { self.history_len }

    pub fn find_rows(&mut self, query: &str) -> Vec<usize> {
        if query.is_empty() { return Vec::new(); }
        let query = query.to_lowercase();
        let screen = self.parser.screen_mut();
        let mut hits = Vec::new();
        let mut start = 0;
        loop {
            let remaining = self.history_len - start;
            screen.set_scrollback(remaining);
            let count = if remaining == 0 { self.rows as usize } else { remaining.min(self.rows as usize) };
            for (r, text) in screen.rows(0, self.cols).take(count).enumerate() {
                if text.to_lowercase().contains(&query) { hits.push(start + r); }
            }
            if remaining == 0 { break; }
            start += count;
        }
        screen.set_scrollback(self.scrollback_offset);
        hits
    }

    pub fn reveal_row(&mut self, row: usize) {
        let top = self.history_len.saturating_sub(self.scrollback_offset);
        if row < top || row >= top + self.rows as usize {
            self.set_scrollback(self.history_len.saturating_sub(row.saturating_sub(self.rows as usize / 2)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output_budget_resumes_at_low_water_and_closes_while_paused() {
        for close in [false, true] {
            let flow = std::sync::Arc::new(OutputFlow::default());
            assert!(flow.reserve(HIGH));
            let writer = flow.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let worker = std::thread::spawn(move || tx.send(writer.reserve(1)).unwrap());
            if close { flow.close(); } else { flow.acknowledge(HIGH - LOW); }
            assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap(), !close);
            worker.join().unwrap();
        }
    }
}
