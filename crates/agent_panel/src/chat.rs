use acp_client::{AcpStreamEvent, AgentActivityState, AgentPermissionPolicy, AgentProviderKind};
use gpui::{div, prelude::*, px, Div};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use theme_core::{NakrothTheme, ProjectColorPalette};
use ui::{h_flex, v_flex};

use crate::companion_bar::{format_compact_tokens, render_companion_bar, ContextMeterState};
use crate::idle::MascotAnimator;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ContextAttachmentKind {
    File(PathBuf, Option<(usize, usize)>),
    Folder(PathBuf),
    Symbol(String),
    GitDiff,
    TerminalOutput,
    LspProblems,
    StudioDiagram(String),
    Image(PathBuf),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextAttachment {
    pub label: String,
    pub kind: ContextAttachmentKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TranscriptBlock {
    UserBubble {
        id: String,
        text: String,
        checkpoint_id: Option<String>,
    },
    Thinking {
        block_id: String,
        text: String,
        collapsed: bool,
        is_complete: bool,
        duration_ms: Option<u64>,
    },
    AssistantMarkdown {
        message_id: String,
        text: String,
    },
    ToolCard {
        call_id: String,
        tool_name: String,
        title: String,
        target_path: Option<PathBuf>,
        completed: bool,
        is_error: bool,
        summary: String,
        full_output: String,
        expanded: bool,
        #[serde(default)]
        diff_hunks: Option<Vec<acp_client::ToolDiffHunk>>,
    },
    PermissionRequest {
        request_id: String,
        tool_name: String,
        command_or_path: String,
        reason: String,
        resolved: Option<bool>,
    },
    CompactDivider {
        before_tokens: u64,
        after_tokens: u64,
    },
    TodoProgress {
        items: Vec<acp_client::AgentTodoItem>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThreadAttentionState {
    WaitingForUser,
    Unread,
    Working,
    #[default]
    Read,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentThread {
    pub id: String,
    pub title: String,
    pub project_name: String,
    #[serde(default)]
    pub project_path: String,
    pub provider: AgentProviderKind,
    pub model_id: String,
    pub policy: AgentPermissionPolicy,
    pub effort_preset: String,
    pub meter: ContextMeterState,
    pub blocks: Vec<TranscriptBlock>,
    pub attachments: Vec<ContextAttachment>,
    pub draft_input: String,
    #[serde(default)]
    pub external_session_id: Option<String>,
    #[serde(default)]
    pub external_session_provider: Option<AgentProviderKind>,
    #[serde(default)]
    pub source_path: Option<PathBuf>,
    #[serde(default)]
    pub started_at_epoch_secs: u64,
    #[serde(default)]
    pub last_input_epoch_secs: u64,
    #[serde(default)]
    pub to_check: bool,
    #[serde(default)]
    pub attention: ThreadAttentionState,
    #[serde(default)]
    pub is_closed: bool,
    /// Immutable per-chat isolated workspace folder (`<Documents>/Nakroth Chats/YYYY-MM-DD <slug>/`),
    /// created lazily on the first message sent in Chat Mode.
    #[serde(default)]
    pub chat_workspace_dir: Option<PathBuf>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(skip)]
    pub thinking_started_at: Option<std::time::Instant>,
    /// Tracks whether a per-step live context occupancy event (`!is_cumulative_turn_total`)
    /// was already received during the active turn so turn-end cumulative billing totals
    /// (`result.usage`) NEVER inflate `meter.used_tokens`.
    #[serde(skip)]
    pub saw_step_usage_this_turn: bool,
    /// Number of tool calls started in the current turn (used to normalize cumulative
    /// turn-total usage for CLIs like Codex that only report usage on `turn.completed`).
    #[serde(skip)]
    pub turn_tool_calls: usize,
    #[serde(skip)]
    turn_failed: bool,
}

fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl AgentThread {
    pub fn new(id: &str, title: &str, project_name: &str) -> Self {
        let now = now_epoch_secs();
        Self {
            id: id.to_string(),
            title: title.to_string(),
            project_name: project_name.to_string(),
            project_path: String::new(),
            provider: AgentProviderKind::ClaudeCodeCli,
            model_id: "Default (recommended)".to_string(),
            policy: AgentPermissionPolicy::BypassPermissions,
            effort_preset: "Medium".to_string(),
            meter: ContextMeterState::default(),
            blocks: Vec::new(),
            attachments: Vec::new(),
            draft_input: String::new(),
            external_session_id: None,
            external_session_provider: None,
            source_path: None,
            started_at_epoch_secs: now,
            last_input_epoch_secs: now,
            to_check: false,
            attention: ThreadAttentionState::Read,
            is_closed: false,
            chat_workspace_dir: None,
            pinned: false,
            archived: false,
            thinking_started_at: None,
            saw_step_usage_this_turn: false,
            turn_tool_calls: 0,
            turn_failed: false,
        }
    }

    /// Searches both thread title AND full message transcript (user + assistant blocks).
    pub fn matches_fulltext(&self, query_lower: &str) -> bool {
        let q = query_lower.trim();
        if q.is_empty() {
            return true;
        }
        if self.title.to_ascii_lowercase().contains(q) {
            return true;
        }
        for blk in &self.blocks {
            match blk {
                TranscriptBlock::UserBubble { text, .. }
                | TranscriptBlock::AssistantMarkdown { text, .. } => {
                    if text.to_ascii_lowercase().contains(q) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Counts occurrences of `query_lower` across all user and assistant transcript blocks.
    pub fn count_transcript_matches(&self, query_lower: &str) -> usize {
        let q = query_lower.trim();
        if q.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        for blk in &self.blocks {
            match blk {
                TranscriptBlock::UserBubble { text, .. }
                | TranscriptBlock::AssistantMarkdown { text, .. } => {
                    count += text.to_ascii_lowercase().matches(q).count();
                }
                _ => {}
            }
        }
        count
    }

    /// Exports the conversation transcript to clean, portable Markdown.
    pub fn export_to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("# {}\n\n", self.title));
        out.push_str(&format!(
            "- **Provider**: `{:?}`\n- **Model**: `{}`\n\n---\n\n",
            self.provider, self.model_id
        ));
        for blk in &self.blocks {
            match blk {
                TranscriptBlock::UserBubble { text, .. } => {
                    out.push_str("## User\n\n");
                    out.push_str(text.trim());
                    out.push_str("\n\n");
                }
                TranscriptBlock::AssistantMarkdown { text, .. } => {
                    out.push_str("## Assistant\n\n");
                    out.push_str(text.trim());
                    out.push_str("\n\n");
                }
                _ => {}
            }
        }
        out
    }

    pub fn mark_working(&mut self) {
        self.attention = ThreadAttentionState::Working;
    }

    pub fn mark_waiting_for_user(&mut self) {
        self.attention = ThreadAttentionState::WaitingForUser;
        self.to_check = true;
    }

    pub fn mark_unread(&mut self) {
        self.attention = ThreadAttentionState::Unread;
        self.to_check = true;
    }

    pub fn mark_read(&mut self) {
        if matches!(
            self.attention,
            ThreadAttentionState::Unread | ThreadAttentionState::WaitingForUser
        ) {
            self.attention = ThreadAttentionState::Read;
        }
        self.to_check = false;
    }

    pub fn needs_attention(&self) -> bool {
        self.to_check
            || matches!(
                self.attention,
                ThreadAttentionState::WaitingForUser | ThreadAttentionState::Unread
            )
    }

    pub fn push_user_message(&mut self, text: impl Into<String>) {
        self.turn_failed = false;
        let content = text.into();
        if self.blocks.is_empty() && !content.trim().is_empty() {
            self.title = content.trim().chars().take(28).collect();
        }
        self.last_input_epoch_secs = now_epoch_secs();
        self.saw_step_usage_this_turn = false;
        self.turn_tool_calls = 0;
        let id = format!("u-{}", self.blocks.len() + 1);
        self.blocks.push(TranscriptBlock::UserBubble {
            id,
            text: content,
            checkpoint_id: None,
        });
    }

    pub fn attach_context(&mut self, attachment: ContextAttachment) {
        self.attachments.push(attachment);
    }

    /// Returns this thread's isolated live AI Todo items (from `TodoWrite` / `update_steps` / `update_plan`).
    pub fn latest_todos(&self) -> &[acp_client::AgentTodoItem] {
        self.blocks
            .iter()
            .rev()
            .find_map(|b| match b {
                TranscriptBlock::TodoProgress { items } if !items.is_empty() => Some(items.as_slice()),
                _ => None,
            })
            .unwrap_or(&[])
    }

    /// Switches the active provider on this thread and clears any `external_session_id`
    /// belonging to the previous provider so another CLI never receives a foreign `--resume` UUID.
    pub fn set_provider(&mut self, provider: AgentProviderKind) {
        if self.provider != provider {
            self.provider = provider;
            self.external_session_id = None;
            self.external_session_provider = None;
            self.meter.used_tokens = 0;
            self.meter.max_tokens = 0;
            self.saw_step_usage_this_turn = false;
        }
    }

    /// Returns the persisted CLI session ID only if it was recorded for `self.provider`.
    pub fn resume_session_id_for_current_provider(&self) -> Option<String> {
        if self.external_session_provider.as_ref() == Some(&self.provider) {
            self.external_session_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        } else {
            None
        }
    }

    /// A new provider cannot resume another CLI's private session. Supply the visible
    /// conversation in chronological order, bounded by total size instead of 12 short snippets.
    pub fn provider_handoff_context(&self) -> String {
        let mut recent = Vec::new();
        let mut remaining = 64_000usize;
        let mut skipped_current_user = false;
        for block in self.blocks.iter().rev() {
            let (role, text) = match block {
                TranscriptBlock::UserBubble { text, .. } if !skipped_current_user => {
                    skipped_current_user = true;
                    continue;
                }
                TranscriptBlock::UserBubble { text, .. } => ("User", text.as_str()),
                TranscriptBlock::AssistantMarkdown { message_id, text }
                    if !message_id.starts_with("compact-summary-") => ("Assistant", text.as_str()),
                _ => continue,
            };
            if remaining <= role.len() + 4 || recent.len() >= 100 { break; }
            let excerpt: String = text.chars().take(remaining.min(8_000) - role.len() - 2).collect();
            remaining -= role.len() + 2 + excerpt.chars().count();
            recent.push(format!("{role}: {excerpt}"));
        }
        recent.reverse();
        if let Some(TranscriptBlock::AssistantMarkdown { message_id, text }) = self.blocks.first() {
            if message_id.starts_with("compact-summary-") {
                recent.insert(0, format!("Earlier context: {}", text.chars().take(6_000).collect::<String>()));
            }
        }
        recent.join("\n\n")
    }

    pub fn current_turn_failed(&self) -> bool {
        self.turn_failed
    }

    /// Stateless reducer applying any `AcpStreamEvent` to the live transcript & mascot.
    pub fn apply_event(&mut self, event: AcpStreamEvent, animator: &mut MascotAnimator) {
        match event {
            AcpStreamEvent::SessionStarted {
                session_id,
                model,
                ..
            } => {
                if !session_id.is_empty() {
                    self.external_session_id = Some(session_id);
                    self.external_session_provider = Some(self.provider.clone());
                }
                if !model.trim().is_empty() {
                    let inferred = acp_client::sync::context_window_for_provider_model(&self.provider, &model);
                    if inferred > 0 {
                        self.meter.max_tokens = inferred;
                    }
                }
            }
            AcpStreamEvent::ActivityStateChanged(state) => animator.set_state(state),
            AcpStreamEvent::ThinkingDelta {
                block_id,
                text_delta,
                is_complete,
                duration_ms,
            } => {
                if !is_complete {
                    animator.set_state(AgentActivityState::Thinking);
                }
                if !is_complete && self.thinking_started_at.is_none() {
                    self.thinking_started_at = Some(std::time::Instant::now());
                }
                let final_dur = if is_complete {
                    duration_ms.or_else(|| {
                        self.thinking_started_at
                            .take()
                            .map(|st| (st.elapsed().as_millis() as u64).max(100))
                    })
                } else {
                    duration_ms
                };
                // Search backwards within the current turn for a matching Thinking block
                // (so a trailing `is_complete: true` close frame after `MessageDelta` updates
                // the existing card instead of spawning a second empty "Thought for Xs" card!)
                for b in self.blocks.iter_mut().rev() {
                    match b {
                        TranscriptBlock::UserBubble { .. } => break,
                        TranscriptBlock::Thinking {
                            block_id: existing_id,
                            text,
                            is_complete: done,
                            duration_ms: dur,
                            ..
                        } if *existing_id == block_id || (is_complete && text_delta.is_empty()) => {
                            if !(is_complete && !text.is_empty() && text.trim() == text_delta.trim()) {
                                text.push_str(&text_delta);
                            }
                            *done = is_complete;
                            if dur.is_none() && final_dur.is_some() {
                                *dur = final_dur;
                            }
                            return;
                        }
                        _ => {}
                    }
                }
                // Never push a brand-new empty Thinking card for close-only frames
                if is_complete && text_delta.trim().is_empty() {
                    return;
                }
                self.blocks.push(TranscriptBlock::Thinking {
                    block_id,
                    text: text_delta,
                    collapsed: true,
                    is_complete,
                    duration_ms: final_dur,
                });
            }
            AcpStreamEvent::MessageDelta {
                message_id,
                text_delta,
            } => {
                animator.set_state(AgentActivityState::Typing);
                // Mark any prior streaming thinking block complete, stamp its duration & neatly collapse it
                let elapsed_think = self
                    .thinking_started_at
                    .take()
                    .map(|st| (st.elapsed().as_millis() as u64).max(100));
                for b in self.blocks.iter_mut().rev() {
                    if let TranscriptBlock::Thinking {
                        is_complete,
                        duration_ms,
                        ..
                    } = b
                    {
                        if !*is_complete {
                            *is_complete = true;
                        }
                        if duration_ms.is_none() {
                            *duration_ms = elapsed_think;
                        }
                        break;
                    }
                }
                if let Some(TranscriptBlock::AssistantMarkdown { text, .. }) = self.blocks.last_mut()
                {
                    let trimmed_existing = text.trim();
                    let trimmed_delta = text_delta.trim();
                    // Only deduplicate full duplicate message snapshots (e.g. final assistant event echoing
                    // the entire streamed reply), never short repeated tokens like `` ` `` + `` ` `` or `#` + `#`.
                    if trimmed_existing.len() >= 16
                        && trimmed_delta.len() >= 16
                        && trimmed_existing == trimmed_delta
                    {
                        return;
                    }
                    text.push_str(&text_delta);
                    return;
                }
                self.blocks.push(TranscriptBlock::AssistantMarkdown {
                    message_id,
                    text: text_delta,
                });
            }
            AcpStreamEvent::ToolCallStarted {
                call_id,
                tool_name,
                title,
                raw_input,
                target_path,
            } => {
                let diff_hunks = diff_hunks_from_tool_args(&tool_name, &raw_input);
                self.turn_tool_calls = self.turn_tool_calls.saturating_add(1);
                animator.set_state(AgentActivityState::ExecutingTool);
                let elapsed_think = self
                    .thinking_started_at
                    .take()
                    .map(|st| (st.elapsed().as_millis() as u64).max(100));
                for b in self.blocks.iter_mut().rev() {
                    if let TranscriptBlock::Thinking {
                        is_complete,
                        duration_ms,
                        ..
                    } = b
                    {
                        if !*is_complete {
                            *is_complete = true;
                        }
                        if duration_ms.is_none() {
                            *duration_ms = elapsed_think;
                        }
                        break;
                    }
                }
                for b in self.blocks.iter_mut().rev() {
                    if matches!(b, TranscriptBlock::UserBubble { .. }) {
                        break;
                    }
                    if let TranscriptBlock::ToolCard {
                        call_id: existing_id,
                        title: existing_title,
                        target_path: existing_path,
                        completed,
                        ..
                    } = b
                    {
                        if *existing_id == call_id && !*completed {
                            if title.len() > existing_title.len() {
                                *existing_title = title;
                            }
                            if existing_path.is_none() && target_path.is_some() {
                                *existing_path = target_path;
                            }
                            return;
                        }
                    }
                }
                self.blocks.push(TranscriptBlock::ToolCard {
                    call_id,
                    tool_name,
                    title,
                    target_path,
                    completed: false,
                    is_error: false,
                    summary: "Running...".into(),
                    full_output: String::new(),
                    expanded: false,
                    diff_hunks,
                });
            }
            AcpStreamEvent::ToolCallCompleted {
                call_id,
                is_error,
                summary,
                full_output,
                diff_hunks,
            } => {
                let mut found = false;
                for b in self.blocks.iter_mut().rev() {
                    if matches!(b, TranscriptBlock::UserBubble { .. }) {
                        break;
                    }
                    if let TranscriptBlock::ToolCard {
                        call_id: cid,
                        completed,
                        is_error: err,
                        summary: sum,
                        full_output: out,
                        diff_hunks: card_diff,
                        ..
                    } = b
                    {
                        if *cid == call_id {
                            *completed = true;
                            *err = is_error;
                            *sum = summary.clone();
                            *out = full_output.clone();
                            if diff_hunks.is_some() {
                                *card_diff = diff_hunks.clone();
                            }
                            found = true;
                            break;
                        }
                    }
                }
                if !found {
                    self.blocks.push(TranscriptBlock::ToolCard {
                        call_id,
                        tool_name: "Tool".into(),
                        title: if summary.is_empty() { "Tool completed".into() } else { summary.clone() },
                        target_path: None,
                        completed: true,
                        is_error,
                        summary,
                        full_output,
                        expanded: false,
                        diff_hunks,
                    });
                }
            }
            AcpStreamEvent::PermissionRequested {
                request_id,
                tool_name,
                command_or_path,
                reason,
            } => {
                animator.set_state(AgentActivityState::WaitingApproval);
                self.blocks.push(TranscriptBlock::PermissionRequest {
                    request_id,
                    tool_name,
                    command_or_path,
                    reason,
                    resolved: None,
                });
            }
            AcpStreamEvent::TokenUsageUpdated {
                input_tokens,
                output_tokens,
                context_window_max,
                is_cumulative_turn_total,
                ..
            } => {
                if context_window_max > 0 {
                    self.meter.max_tokens = context_window_max;
                }
                if !is_cumulative_turn_total {
                    if input_tokens + output_tokens > 0 {
                        self.saw_step_usage_this_turn = true;
                        self.meter.used_tokens = input_tokens + output_tokens;
                    }
                } else if !self.saw_step_usage_this_turn && input_tokens + output_tokens > 0 {
                    // Only fallback to turn-end summary for CLIs that never emit per-step usage (e.g. Codex).
                    // Normalize multi-tool cumulative billing totals by estimated API roundtrips `(tool_calls + 1)`.
                    let est_calls = (self.turn_tool_calls as u64).saturating_add(1);
                    self.meter.used_tokens = (input_tokens / est_calls) + output_tokens;
                }
            }
            AcpStreamEvent::CompactionCompleted {
                before_tokens,
                after_tokens,
                ..
            } => {
                self.meter.used_tokens = after_tokens;
                self.meter.is_compacting = false;
                self.blocks.push(TranscriptBlock::CompactDivider {
                    before_tokens,
                    after_tokens,
                });
            }
            AcpStreamEvent::TodoListUpdated { items } => {
                if let Some(TranscriptBlock::TodoProgress { items: existing }) =
                    self.blocks.iter_mut().rev().find(|b| matches!(b, TranscriptBlock::TodoProgress { .. }))
                {
                    *existing = items;
                } else if !items.is_empty() {
                    self.blocks.push(TranscriptBlock::TodoProgress { items });
                }
            }
            AcpStreamEvent::TurnCompleted { stop_reason, .. } => {
                if self.attention == ThreadAttentionState::Working {
                    self.attention = ThreadAttentionState::Read;
                }
                let elapsed_think = self
                    .thinking_started_at
                    .take()
                    .map(|st| (st.elapsed().as_millis() as u64).max(100));
                let has_error = self.current_turn_failed();
                let is_err_stop = has_error || acp_client::turn_stop_failed(&stop_reason);
                self.turn_failed = is_err_stop;
                let mut interrupted = false;
                for b in self.blocks.iter_mut().rev() {
                    match b {
                        TranscriptBlock::UserBubble { .. } => break,
                        TranscriptBlock::Thinking {
                            is_complete,
                            duration_ms,
                            ..
                        } => {
                            if !*is_complete {
                                *is_complete = true;
                            }
                            if duration_ms.is_none() {
                                *duration_ms = elapsed_think;
                            }
                        }
                        TranscriptBlock::ToolCard {
                            completed,
                            is_error,
                            summary,
                            ..
                        } if !*completed => {
                            interrupted = true;
                            *completed = true;
                            *is_error = true;
                            if summary == "Running..." {
                                *summary = if is_err_stop {
                                    "Interrupted (turn failed)".into()
                                } else {
                                    "Incomplete (no tool result)".into()
                                };
                            }
                        }
                        _ => {}
                    }
                }
                if is_err_stop && !has_error && !interrupted {
                    self.apply_event(AcpStreamEvent::Error {
                        code: "turn".into(), message: format!("Agent stopped ({stop_reason})"),
                    }, animator);
                }
                if is_err_stop {
                    animator.set_state(AgentActivityState::ErrorWarning);
                } else {
                    animator.set_state(AgentActivityState::Celebrating);
                }
            }
            AcpStreamEvent::Error { code, message } => {
                self.turn_failed = true;
                if self.attention == ThreadAttentionState::Working {
                    self.attention = ThreadAttentionState::Read;
                }
                animator.set_state(AgentActivityState::ErrorWarning);
                self.blocks.push(TranscriptBlock::ToolCard {
                    call_id: format!("stream-error-{}", self.blocks.len()),
                    tool_name: "Error".into(),
                    title: "Agent error".into(),
                    target_path: None,
                    completed: true,
                    is_error: true,
                    summary: format!("{code}: {message}"),
                    full_output: message,
                    expanded: true,
                    diff_hunks: None,
                });
            }
            _ => {}
        }
    }
}

pub fn render_right_ai_panel(
    thread: &AgentThread,
    animator: &MascotAnimator,
    theme: &NakrothTheme,
    palette: ProjectColorPalette,
) -> Div {
    let mut transcript = v_flex().flex_1().w_full().p(px(10.0)).gap(px(8.0)).overflow_hidden();

    for block in &thread.blocks {
        match block {
            TranscriptBlock::UserBubble { text, .. } => {
                transcript = transcript.child(
                    div()
                        .w_full()
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(6.0))
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .text_size(px(13.0))
                        .text_color(theme.text_primary)
                        .child(text.clone()),
                );
            }
            TranscriptBlock::Thinking {
                is_complete,
                duration_ms,
                ..
            } => {
                let label = if *is_complete {
                    format!("Thought for {:.1}s", duration_ms.unwrap_or(1000) as f64 / 1000.0)
                } else {
                    "Thinking...".to_string()
                };
                transcript = transcript.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(if *is_complete {
                            theme.text_secondary
                        } else {
                            theme.accent_secondary
                        })
                        .child(label),
                );
            }
            TranscriptBlock::TodoProgress { items } => {
                let done = items
                    .iter()
                    .filter(|i| i.status.eq_ignore_ascii_case("completed") || i.status.eq_ignore_ascii_case("done"))
                    .count();
                let mut col = v_flex().gap(px(3.0)).child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_secondary)
                        .child(format!("Tasks ({done}/{})", items.len())),
                );
                for it in items.iter().take(12) {
                    let marker = match it.status.to_ascii_lowercase().as_str() {
                        "completed" | "done" => "[x]",
                        "in_progress" | "active" => "[~]",
                        _ => "[ ]",
                    };
                    col = col.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.text_primary)
                            .child(format!("{marker} {}", it.content)),
                    );
                }
                transcript = transcript.child(col);
            }
            TranscriptBlock::ToolCard {
                title,
                completed,
                is_error,
                summary,
                diff_hunks,
                ..
            } => {
                let dot_col = if !completed {
                    theme.accent_secondary
                } else if *is_error {
                    theme.accent_danger
                } else {
                    theme.accent_emerald
                };
                transcript = transcript.child(
                    v_flex()
                        .gap(px(2.0))
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .child(div().text_size(px(11.0)).text_color(dot_col).child("⏺"))
                                .child(div().text_size(px(12.0)).text_color(theme.text_primary).child(title.clone())),
                        )
                        .child(
                            div()
                                .pl(px(14.0))
                                .text_size(px(11.5))
                                .text_color(theme.text_secondary)
                                .child(format!("⎿  {summary}")),
                        ),
                );
                if let Some(hunks) = diff_hunks.as_ref() {
                    let mut diff_col = v_flex().gap(px(1.0)).pl(px(14.0));
                    let mut shown = 0usize;
                    for hunk in hunks {
                        for ln in hunk.unified_patch.lines() {
                            if shown >= 40 {
                                break;
                            }
                            shown += 1;
                            let col = if ln.starts_with('+') && !ln.starts_with("+++") {
                                theme.accent_emerald
                            } else if ln.starts_with('-') && !ln.starts_with("---") {
                                theme.accent_danger
                            } else if ln.starts_with("@@") {
                                theme.accent_secondary
                            } else {
                                theme.text_secondary
                            };
                            diff_col = diff_col.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(col)
                                    .child(ln.to_string()),
                            );
                        }
                    }
                    transcript = transcript.child(diff_col);
                }
            }
            TranscriptBlock::CompactDivider {
                before_tokens,
                after_tokens,
            } => {
                transcript = transcript.child(
                    h_flex()
                        .gap(px(6.0))
                        .child(div().text_size(px(12.0)).text_color(theme.accent_button).child("☑"))
                        .child(div().text_size(px(11.5)).text_color(theme.text_secondary).child(format!(
                            "Compact conversation ({} → {})",
                            format_compact_tokens(*before_tokens),
                            format_compact_tokens(*after_tokens)
                        ))),
                );
            }
            TranscriptBlock::AssistantMarkdown { text, .. } => {
                transcript = transcript.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_primary)
                        .child(text.clone()),
                );
            }
            TranscriptBlock::PermissionRequest {
                tool_name,
                command_or_path,
                ..
            } => {
                transcript = transcript.child(
                    v_flex()
                        .p(px(10.0))
                        .rounded(px(6.0))
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.accent_secondary)
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.accent_secondary)
                                .child(format!("⚠ Permission required: {tool_name} ({command_or_path})")),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .child(
                                    h_flex()
                                        .px(px(10.0))
                                        .h(px(22.0))
                                        .rounded(px(4.0))
                                        .bg(theme.accent_button)
                                        .text_size(px(11.0))
                                        .text_color(theme.text_on_accent)
                                        .child("Allow (Enter)"),
                                )
                                .child(
                                    h_flex()
                                        .px(px(10.0))
                                        .h(px(22.0))
                                        .rounded(px(4.0))
                                        .bg(theme.bg_popover)
                                        .text_size(px(11.0))
                                        .text_color(theme.text_secondary)
                                        .child("Deny (Esc)"),
                                ),
                        ),
                );
            }
        }
    }

    let policy_label = acp_client::sync::policy_label_for_provider(&thread.provider, thread.policy);

    // Composer Box (Zero-Blue Crimson Send Enter button)
    let composer = v_flex()
        .m(px(10.0))
        .p(px(10.0))
        .rounded(px(8.0))
        .bg(theme.bg_editor)
        .border_1()
        .border_color(theme.border_subtle)
        .gap(px(8.0))
        .child(
            h_flex()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_secondary)
                        .child(format!("● {}", thread.title)),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_muted)
                        .child(thread.project_name.clone()),
                ),
        )
        .child(
            h_flex().gap(px(6.0)).child(
                h_flex()
                    .h(px(20.0))
                    .px(px(8.0))
                    .rounded(px(4.0))
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .text_size(px(11.0))
                    .text_color(theme.text_secondary)
                    .child("+ context"),
            ),
        )
        .child(
            div()
                .min_h(px(36.0))
                .text_size(px(12.5))
                .text_color(if thread.draft_input.is_empty() {
                    theme.text_muted
                } else {
                    theme.text_primary
                })
                .child(if thread.draft_input.is_empty() {
                    "Ask Nakroth or type /compact, /review, /skill...".to_string()
                } else {
                    thread.draft_input.clone()
                }),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(theme.text_secondary)
                .child(format!(
                    "✳ Claude Code ▾  ·  {} ▾  ·  {} ▾  ·  {} ▾",
                    policy_label, thread.model_id, thread.effort_preset
                )),
        )
        .child(
            h_flex()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme.text_muted)
                        .child("Enter send / Shift+Enter newline"),
                )
                .child(
                    h_flex()
                        .h(px(24.0))
                        .px(px(12.0))
                        .rounded(px(5.0))
                        .bg(theme.accent_button)
                        .text_size(px(11.5))
                        .text_color(theme.text_on_accent)
                        .child("Send Enter"),
                ),
        );

    v_flex()
        .size_full()
        .bg(theme.bg_panel)
        .child(
            // Thread Tab Bar Header (30px)
            h_flex()
                .h(px(30.0))
                .w_full()
                .px(px(10.0))
                .justify_between()
                .bg(theme.bg_panel)
                .border_b_1()
                .border_color(theme.border_hairline)
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.text_secondary)
                                .child(format!("Σ {}", format_compact_tokens(thread.meter.used_tokens))),
                        )
                        .child(
                            h_flex()
                                .h(px(28.0))
                                .px(px(8.0))
                                .border_1()
                                .border_color(palette.primary)
                                .text_size(px(12.0))
                                .text_color(theme.text_primary)
                                .child(format!("● ✳ {}  ✕", thread.title)),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_secondary)
                        .child("↺  +  ≡  ↗"),
                ),
        )
        .child(render_companion_bar(animator, &thread.meter, theme))
        .child(transcript)
        .child(composer)
}

#[cfg(test)]
mod tests {
    use super::{AgentThread, TranscriptBlock};

    #[test]
    fn nk04_stream_error_survives_completion_until_next_turn() {
        use super::{AcpStreamEvent, AgentActivityState, MascotAnimator, ThreadAttentionState};
        let mut thread = AgentThread::new("nk04", "Agent", "Editor");
        let mut animator = MascotAnimator::default();
        thread.push_user_message("first");
        thread.mark_working();
        thread.apply_event(AcpStreamEvent::Error {
            code: "cli".into(), message: "invalid transport for mcp_servers.zephyr".into(),
        }, &mut animator);
        assert_ne!(thread.attention, ThreadAttentionState::Working);
        thread.apply_event(AcpStreamEvent::TurnCompleted {
            stop_reason: "end_turn".into(), total_duration_ms: 1,
        }, &mut animator);
        assert!(thread.current_turn_failed());
        assert_eq!(animator.state, AgentActivityState::ErrorWarning);
        assert!(matches!(thread.blocks.last(), Some(TranscriptBlock::ToolCard {
            expanded: true, full_output, ..
        }) if full_output.contains("mcp_servers.zephyr")));
        thread.push_user_message("retry");
        assert!(!thread.current_turn_failed());
        thread.apply_event(AcpStreamEvent::TurnCompleted {
            stop_reason: "failed".into(), total_duration_ms: 1,
        }, &mut animator);
        assert!(thread.current_turn_failed());
    }

    #[test]
    fn provider_handoff_preserves_earlier_instructions_and_long_messages() {
        let mut th = AgentThread::new("thread-1", "Work", "Nakroth");
        th.push_user_message(format!("{}REMEMBER-THIS", "x".repeat(1200)));
        for i in 0..13 {
            th.blocks.push(TranscriptBlock::AssistantMarkdown {
                message_id: format!("m-{i}"), text: format!("answer {i}"),
            });
            th.push_user_message(format!("next {i}"));
        }
        let handoff = th.provider_handoff_context();
        assert!(handoff.contains("REMEMBER-THIS"));
        assert!(handoff.contains("answer 12"));
        assert!(!handoff.contains("next 12"));
    }

    #[::core::prelude::v1::test]
    fn chat_thread_supports_fulltext_search_match_counting_and_markdown_export() {
        let mut th = AgentThread::new("chat-1", "Brainstorm", "Chat");
        th.push_user_message("Explain Rust ownership and borrowing clearly");
        th.blocks.push(TranscriptBlock::AssistantMarkdown {
            message_id: "m-1".into(),
            text: "Rust ownership prevents data races. Borrowing lets you reference data safely.".into(),
        });

        assert!(th.matches_fulltext("borrowing"));
        assert!(th.matches_fulltext("data races"));
        assert!(!th.matches_fulltext("nonexistent-token-xyz"));
        assert_eq!(th.count_transcript_matches("rust"), 2);
        assert_eq!(th.count_transcript_matches("borrowing"), 2);

        let md = th.export_to_markdown();
        assert!(md.contains("## User"));
        assert!(md.contains("## Assistant"));
        assert!(md.contains("Rust ownership prevents data races."));
    }
}

/// Builds displayable `ToolDiffHunk`s from an edit/write tool's raw input when the
/// provider (ACP/Claude/Codex/OpenCode) does not emit a structured diff of its own.
fn diff_hunks_from_tool_args(
    tool_name: &str,
    raw: &serde_json::Value,
) -> Option<Vec<acp_client::ToolDiffHunk>> {
    let lower = tool_name.to_ascii_lowercase();
    let is_edit = lower.contains("edit")
        || lower.contains("write")
        || lower.contains("patch")
        || lower.contains("replace")
        || lower.contains("multiedit");
    if !is_edit {
        return None;
    }
    let get = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| raw.get(*k))
            .and_then(|v| v.as_str())
    };
    let file = get(&["file_path", "path", "file", "filename", "target_file"])
        .unwrap_or("<file>")
        .to_string();
    if let Some(patch) = raw.get("patch").and_then(|v| v.as_str()) {
        if !patch.trim().is_empty() {
            let added = patch
                .lines()
                .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
                .count();
            let removed = patch
                .lines()
                .filter(|l| l.starts_with('-') && !l.starts_with("---"))
                .count();
            return Some(vec![acp_client::ToolDiffHunk {
                file: std::path::PathBuf::from(&file),
                added,
                removed,
                unified_patch: patch.to_string(),
            }]);
        }
    }
    let build = |old: Option<&str>, new: Option<&str>| -> Option<acp_client::ToolDiffHunk> {
        let new = new?;
        let old = old.unwrap_or("");
        let mut patch = String::new();
        for ln in old.lines() {
            patch.push('-');
            patch.push_str(ln);
            patch.push('\n');
        }
        for ln in new.lines() {
            patch.push('+');
            patch.push_str(ln);
            patch.push('\n');
        }
        if patch.is_empty() {
            return None;
        }
        Some(acp_client::ToolDiffHunk {
            file: std::path::PathBuf::from(&file),
            added: patch.lines().filter(|l| l.starts_with('+')).count(),
            removed: patch.lines().filter(|l| l.starts_with('-')).count(),
            unified_patch: patch,
        })
    };
    if let Some(hunk) = build(
        get(&["old_string", "old_str", "old_text", "original", "before"]),
        get(&[
            "new_string",
            "new_str",
            "new_text",
            "replacement",
            "content",
            "after",
        ]),
    ) {
        return Some(vec![hunk]);
    }
    if let Some(edits) = raw.get("edits").and_then(|v| v.as_array()) {
        let mut hunks = Vec::new();
        for ed in edits {
            let old = ed
                .get("old_string")
                .or_else(|| ed.get("old_str"))
                .and_then(|v| v.as_str());
            let new = ed
                .get("new_string")
                .or_else(|| ed.get("new_str"))
                .and_then(|v| v.as_str());
            if let Some(h) = build(old, new) {
                hunks.push(h);
            }
        }
        if !hunks.is_empty() {
            return Some(hunks);
        }
    }
    None
}
