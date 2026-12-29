use super::{persistent_agent, NakrothRootWindow, QueuedPrompt};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Clone, Hash, Eq, PartialEq)]
pub(super) struct RunKey {
    project: Option<String>,
    thread: String,
}

impl RunKey {
    pub(super) fn new(root: &str, chat: bool, id: &str) -> Self {
        Self {
            project: (!chat).then(|| root.to_owned()),
            thread: id.to_owned(),
        }
    }
}

pub(super) fn new_thread_id(prefix: &str) -> String {
    format!("{prefix}-{}", uuid::Uuid::new_v4().simple())
}

#[derive(Default)]
pub(super) struct AgentRuntime {
    turn_id: uuid::Uuid,
    preparation_ms: u64,
    launched_ms: Option<u64>,
    first_answer_ms: Option<u64>,
    final_output_ms: Option<u64>,
    pub(super) mascot_agent_running: bool,
    pub(super) ai_turn_started_at: Option<std::time::Instant>,
    pub(super) ai_cancel_pid: std::sync::Arc<std::sync::atomic::AtomicU32>,
    pub(super) ai_cancel_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) ai_active_tool_hint: String,
    pub(super) persistent_claude_worker: Option<persistent_agent::PersistentClaudeWorker>,
    pub(super) persistent_claude_meta: Option<(String, String, String, String, String, String, bool)>,
    pub(super) persistent_claude_in_chat: bool,
    pub(super) persistent_claude_target_thread: String,
    pub(super) persistent_claude_root: String,
    pub(super) persistent_agy_worker: Option<persistent_agent::PersistentAgyWorker>,
    pub(super) persistent_agy_meta: Option<(String, String, String, String, String, String)>,
    pub(super) persistent_agy_in_chat: bool,
    pub(super) persistent_agy_target_thread: String,
    pub(super) persistent_agy_root: String,
    pub(super) prompt_queue: Vec<QueuedPrompt>,
    pub(super) persistent_protocol_worker: Option<persistent_agent::PersistentProtocolWorker>,
    pub(super) persistent_protocol_meta: Option<(String, String, String, String, String, String, bool)>,
    pub(super) persistent_protocol_in_chat: bool,
    pub(super) persistent_protocol_target_thread: String,
    pub(super) persistent_protocol_root: String,
    pub(super) active_worker_slot: u8,
    pub(super) prewarm_in_flight: bool,
    pub(super) pending_permissions: Vec<persistent_agent::StdioPermissionPrompt>,
}

impl AgentRuntime {
    pub(super) fn approval_id(&self, request_id: &str) -> String {
        format!("{}:{request_id}", self.turn_id.simple())
    }

    pub(super) fn begin_turn(&mut self) {
        self.begin_turn_at(std::time::Instant::now());
    }

    pub(super) fn begin_turn_at(&mut self, submitted_at: std::time::Instant) {
        self.turn_id = uuid::Uuid::new_v4();
        self.launched_ms = None;
        self.first_answer_ms = None;
        self.final_output_ms = None;
        self.ai_cancel_flag = Default::default();
        self.ai_cancel_pid = Default::default();
        self.ai_turn_started_at = Some(submitted_at);
        self.preparation_ms = self.elapsed_ms();
        self.ai_active_tool_hint.clear();
        self.mascot_agent_running = true;
        self.active_worker_slot = 0;
    }

    pub(super) fn owns(&self, token: &Arc<AtomicBool>) -> bool {
        Arc::ptr_eq(token, &self.ai_cancel_flag) && !token.load(Ordering::SeqCst)
    }

    fn elapsed_ms(&self) -> u64 {
        self.ai_turn_started_at.map_or(0, |t| t.elapsed().as_millis() as u64)
    }

    pub(super) fn launched(&mut self) {
        self.launched_ms = Some(self.elapsed_ms());
        self.ai_active_tool_hint = "Waiting for agent...".into();
    }

    pub(super) fn first_answer(&mut self) {
        let now = self.elapsed_ms();
        self.first_answer_ms.get_or_insert(now);
    }

    pub(super) fn finishing(&mut self) {
        let now = self.elapsed_ms();
        self.final_output_ms.get_or_insert(now);
        self.ai_active_tool_hint = "Finishing CLI...".into();
    }

    pub(super) fn timing(&self) -> String {
        let show = |ms: Option<u64>| ms.map_or_else(|| "—".into(), |t| format!("{:.2}s", t as f64 / 1000.));
        let elapsed = self.elapsed_ms();
        format!("Prep {}   ·   Launch {}   ·   First reply {}   ·   Finalizing {}   ·   Total {}",
            show(Some(self.preparation_ms)), show(self.launched_ms), show(self.first_answer_ms),
            show(self.final_output_ms.map(|n| elapsed.saturating_sub(n))),show(Some(elapsed)))
    }

    pub(super) fn companion_state(&self, fallback: acp_client::AgentActivityState) -> acp_client::AgentActivityState {
        use acp_client::AgentActivityState::*;
        if !self.pending_permissions.is_empty() { return WaitingApproval; }
        if !self.mascot_agent_running {
            return match fallback { Thinking | ExecutingTool | WaitingApproval | Compacting => Idle, _ => fallback };
        }
        match self.ai_active_tool_hint.as_str() {
            "Thinking..." => Thinking,
            "Responding..." => Typing,
            "Finishing CLI..." | "Waiting for agent..." => Idle,
            _ if self.ai_active_tool_hint.starts_with("Booting ") => Idle,
            "" => fallback,
            _ => ExecutingTool,
        }
    }

    pub(super) fn finish_turn(&mut self) {
        self.ai_cancel_pid.store(0, Ordering::SeqCst);
        self.mascot_agent_running = false;
        self.ai_turn_started_at = None;
        self.ai_active_tool_hint.clear();
        self.active_worker_slot = 0;
        self.pending_permissions.clear();
    }

    pub(super) fn cancel(&mut self) {
        self.ai_cancel_flag.store(true, Ordering::SeqCst);
        let pid = self.ai_cancel_pid.swap(0, Ordering::SeqCst);
        match self.active_worker_slot {
            1 => {
                self.persistent_claude_worker = None;
                self.persistent_claude_meta = None;
            }
            2 => {
                if let Some(mut worker) = self.persistent_agy_worker.take() {
                    worker.abort_active_turn();
                }
                self.persistent_agy_meta = None;
            }
            3 => {
                if let Some(mut worker) = self.persistent_protocol_worker.take() {
                    worker.abort_active_turn();
                }
                self.persistent_protocol_meta = None;
            }
            _ if pid > 0 => {
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    let _ = std::process::Command::new("taskkill")
                        .args(["/F", "/T", "/PID", &pid.to_string()])
                        .creation_flags(0x0800_0000)
                        .output();
                }
                #[cfg(not(windows))]
                let _ = std::process::Command::new("kill")
                    .args(["-9", &pid.to_string()])
                    .output();
            }
            _ => {}
        }
        self.finish_turn();
    }

    pub(super) fn reset_workers(&mut self) {
        self.cancel();
        self.persistent_claude_worker = None;
        self.persistent_claude_meta = None;
        self.persistent_agy_worker = None;
        self.persistent_agy_meta = None;
        self.persistent_protocol_worker = None;
        self.persistent_protocol_meta = None;
    }

    pub(super) fn retained(&self) -> bool {
        self.mascot_agent_running
            || self.prewarm_in_flight
            || !self.prompt_queue.is_empty()
            || !self.pending_permissions.is_empty()
            || self.persistent_claude_worker.is_some()
            || self.persistent_agy_worker.is_some()
            || self.persistent_protocol_worker.is_some()
    }
}

#[test]
fn nk21_inactive_tab_does_not_inherit_thinking() {
    use acp_client::AgentActivityState::*;
    let mut active = AgentRuntime::default();
    assert_eq!(active.companion_state(Thinking), Idle);
    active.begin_turn();
    active.launched();
    assert_eq!(active.companion_state(Thinking), Idle);
    active.ai_active_tool_hint = "Thinking...".into();
    assert_eq!(active.companion_state(Idle), Thinking);
    active.first_answer();
    active.finishing();
    assert!(active.first_answer_ms.is_some());
    let submitted = std::time::Instant::now() - std::time::Duration::from_secs(2);
    active.begin_turn_at(submitted);
    assert!(active.preparation_ms >= 2000);
    assert_eq!(active.first_answer_ms, None);
    active.launched();
    active.first_answer();
    assert!(active.first_answer_ms >= active.launched_ms);
    assert!(active.launched_ms.unwrap() >= active.preparation_ms);
    active.finish_turn();
    assert_eq!(active.companion_state(Thinking), Idle);
}

pub(super) fn normalize_thread_ids(threads: &mut [super::AgentThread], prefix: &str) {
    let mut seen = std::collections::HashSet::new();
    for thread in threads {
        if thread.id.trim().is_empty() || !seen.insert(thread.id.clone()) {
            thread.id = new_thread_id(prefix);
            seen.insert(thread.id.clone());
        }
    }
}

impl NakrothRootWindow {
    pub(super) fn thread_running(&self, project: &str, chat: bool, id: &str) -> bool {
        self.agent_runs
            .get(&RunKey::new(project, chat, id))
            .is_some_and(|r| r.mascot_agent_running)
    }

    pub(super) fn run_key(&self) -> RunKey {
        RunKey::new(
            &self.project_path,
            self.is_chat_pool_active(),
            &self.current_thread().id,
        )
    }

    pub(super) fn current_run(&self) -> &AgentRuntime {
        self.agent_runs.get(&self.run_key()).unwrap_or(&self.idle_run)
    }

    pub(super) fn current_run_mut(&mut self) -> &mut AgentRuntime {
        let key = self.run_key();
        self.agent_runs.entry(key).or_default()
    }

    pub(super) fn enqueue_prompt(&mut self, prompt: QueuedPrompt) {
        self.current_run_mut().prompt_queue.push(prompt);
    }

    pub(super) fn discard_run(&mut self, chat: bool, id: &str) {
        if let Some(mut run) = self.agent_runs.remove(&RunKey::new(&self.project_path, chat, id)) {
            run.cancel();
        }
    }

    pub(super) fn agent_metrics(&self) -> Vec<(String, u32, u64, bool)> {
        let mut metrics = self.fleet_worker_runner.metrics();
        for run in self.agent_runs.values() {
            let mut worker = |label: &str, pid, idle, slot| {
                metrics.push((
                    label.to_owned(),
                    pid,
                    idle,
                    run.mascot_agent_running && run.active_worker_slot == slot,
                ));
            };
            if let Some(w) = run.persistent_claude_worker.as_ref().filter(|w| w.is_alive()) {
                worker("Claude", w.pid(), w.idle_ms(), 1);
            }
            if let Some(w) = run.persistent_agy_worker.as_ref().filter(|w| w.is_alive()) {
                worker("Antigravity", w.pid(), w.idle_ms(), 2);
            }
            if let Some(w) = run.persistent_protocol_worker.as_ref().filter(|w| w.is_alive()) {
                worker(&format!("{:?}", w.protocol), w.pid(), w.idle_ms(), 3);
            }
            if run.mascot_agent_running
                && (run.ai_cancel_pid.load(Ordering::Relaxed) == 0 || run.active_worker_slot == 0)
            {
                metrics.push(("Agent".into(), run.ai_cancel_pid.load(Ordering::Relaxed), 0, true));
            }
        }
        metrics
    }
}
