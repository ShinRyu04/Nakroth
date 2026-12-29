pub mod chat;
pub mod companion_bar;
pub mod idle;
pub mod sound;

pub use companion_bar::{
    activity_label_and_color, format_compact_tokens, render_companion_bar, ContextMeterState,
};
pub use idle::{
    decode_animated_gif_frames, load_mascot_atlas_bytes, mascot_strip_asset_path,
    render_mascot_canvas, rgba_to_render_image, slice_horizontal_strip_bytes,
    slice_horizontal_strip_file, MascotAnimator, MascotRenderAtlas, MascotSkin,
};
pub use sound::{
    play_wav_async, preview_voice_asset, sound_asset_for, stop_wav, ChimeEvent, VoicePack,
    DIMENSION_BREAKER_THEME_OGG, NAKROTH_AOV_21_LINES, YUKI_KAJI_27_LINES,
};

#[cfg(test)]
mod tests {
    use super::*;
    use acp_client::AgentActivityState;

    #[test]
    fn gif_previews_stay_within_a_decoded_memory_budget() {
        let path = std::env::temp_dir().join(format!("nk-preview-{}.gif", std::process::id()));
        {
            let mut gif = image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
            for i in 0..36 {
                let frame = image::RgbaImage::from_pixel(512, 320, image::Rgba([i, 40, 80, 255]));
                gif.encode_frame(image::Frame::new(frame)).unwrap();
            }
        }
        let frames = decode_animated_gif_frames(&path, 60);
        let short = decode_animated_gif_frames(&path, 5);
        assert!(short.len() <= 5);
        let duration: u128=short.iter().map(|f|std::time::Duration::from(f.delay(0)).as_millis()).sum();
        assert_eq!(duration,3600);
        assert!(short.last().unwrap().as_bytes(0).unwrap()[2]>=30);
        let _ = std::fs::remove_file(path);
        let bytes: usize = frames.iter().map(|frame| frame.as_bytes(0).unwrap().len()).sum();
        assert!(frames.len() > 1 && bytes <= 12 * 1024 * 1024, "{bytes} bytes retained");
    }
    use std::path::Path;

    #[test]
    fn pre_slices_all_mascot_sprite_strips_into_equal_frames() {
        let mascot_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("assets")
            .join("mascot");

        for name in [
            "typing-strip.png",
            "think-strip.png",
            "celebrate-strip.png",
            "doze-strip.png",
            "worry-strip.png",
            "plead-strip.png",
            "db-typing-strip.png",
            "db-celebrate-strip.png",
            "nakroth-emblem-strip.png",
        ] {
            let p = mascot_dir.join(name);
            let expected = if name.contains("emblem") { 8 } else { 15 };
            let strip = slice_horizontal_strip_file(&p, Some(expected)).expect("strip should slice");
            assert_eq!(strip.frames.len(), expected as usize, "strip {name} frame count");
            assert!(strip.frame_width > 0 && strip.frame_height > 0);
        }

        // Verify pre-sliced Arc<gpui::RenderImage> atlas loads 15 frames for Default & DB and 8 for Emblem
        let atlas = MascotRenderAtlas::global();
        assert_eq!(
            atlas
                .frames_for(MascotSkin::NakrothDefaultExecutioner, AgentActivityState::Typing)
                .unwrap()
                .len(),
            15
        );
        assert_eq!(
            atlas
                .frames_for(MascotSkin::NakrothDimensionBreaker, AgentActivityState::Celebrating)
                .unwrap()
                .len(),
            15
        );
        assert_eq!(
            atlas
                .frames_for(MascotSkin::NakrothAbyssalEmblem, AgentActivityState::Idle)
                .unwrap()
                .len(),
            8
        );
        assert_eq!(NAKROTH_AOV_21_LINES.len(), 21);
        assert_eq!(YUKI_KAJI_27_LINES.len(), 27);
    }

    #[test]
    fn context_meter_formats_nakroth_ratios_and_animator_transitions() {
        let m0 = ContextMeterState::default();
        assert_eq!(m0.format_ratio_label(), "0/?");

        let m_known = ContextMeterState {
            used_tokens: 0,
            max_tokens: 200_000,
            ..Default::default()
        };
        assert_eq!(m_known.format_ratio_label(), "0/200k");

        let m1 = ContextMeterState {
            used_tokens: 5_900,
            max_tokens: 1_000_000,
            ..Default::default()
        };
        assert_eq!(m1.format_ratio_label(), "5.9k/1000k");

        let mut anim = MascotAnimator::default();
        assert!(!anim.tick_frame()); // Idle = 0% CPU
        anim.set_state(AgentActivityState::Thinking);
        assert!(anim.tick_frame());
        assert_eq!(anim.frame_index, 1);
        assert!(sound_asset_for(VoicePack::NakrothExecutioner, ChimeEvent::TurnDone).is_some());
    }

    #[test]
    fn completed_turn_clears_working_indicator() {
        let mut thread = chat::AgentThread::new("one", "Test", "Project");
        let mut anim = MascotAnimator::default();
        thread.mark_working();
        thread.apply_event(acp_client::AcpStreamEvent::TurnCompleted {
            stop_reason: "end_turn".into(),
            total_duration_ms: 10,
        }, &mut anim);
        assert_eq!(thread.attention, chat::ThreadAttentionState::Read);
    }

    #[test]
    fn provider_switch_clears_foreign_external_session_id() {
        use acp_client::{AcpStreamEvent, AgentProviderKind};
        let mut th = chat::AgentThread::new("th-iso", "Test", "Nakroth");
        let mut anim = MascotAnimator::default();
        th.provider = AgentProviderKind::ClaudeCodeCli;
        th.apply_event(
            AcpStreamEvent::SessionStarted {
                session_id: "08512f9b-b4a4-421f-8bbd-5673ecde8cfe".into(),
                model: "sonnet".into(),
                cwd: std::path::PathBuf::new(),
            },
            &mut anim,
        );
        assert_eq!(
            th.resume_session_id_for_current_provider().as_deref(),
            Some("08512f9b-b4a4-421f-8bbd-5673ecde8cfe")
        );
        // Switching to OMP must clear Claude's session UUID so OMP never receives `--resume <claude-uuid>`
        th.set_provider(AgentProviderKind::OmpCli);
        assert_eq!(th.resume_session_id_for_current_provider(), None);
        // Legacy serialized thread with session_id but missing provider metadata must also return None
        th.external_session_id = Some("legacy-uuid".into());
        th.external_session_provider = None;
        assert_eq!(th.resume_session_id_for_current_provider(), None);
    }

    #[test]
    fn transcript_reducer_handles_thinking_tools_compact_and_context_chips() {
        use acp_client::AcpStreamEvent;
        let mut thread = chat::AgentThread::new("th-1", "New chat", "Nakroth");
        let mut anim = MascotAnimator::default();
        thread.push_user_message("Sapaan awal");
        assert_eq!(thread.title, "Sapaan awal");

        thread.attach_context(chat::ContextAttachment {
            label: "chrome.rs:10-45".into(),
            kind: chat::ContextAttachmentKind::GitDiff,
        });
        assert_eq!(thread.attachments.len(), 1);

        thread.apply_event(
            AcpStreamEvent::ThinkingDelta {
                block_id: "t1".into(),
                text_delta: "checking files".into(),
                is_complete: true,
                duration_ms: Some(1200),
            },
            &mut anim,
        );
        thread.apply_event(
            AcpStreamEvent::ToolCallStarted {
                call_id: "c1".into(),
                tool_name: "Read".into(),
                title: "Read main.rs".into(),
                raw_input: serde_json::Value::Null,
                target_path: Some("src/main.rs".into()),
            },
            &mut anim,
        );
        thread.apply_event(
            AcpStreamEvent::ToolCallCompleted {
                call_id: "c1".into(),
                is_error: false,
                summary: "Read 90 lines".into(),
                full_output: "fn main() {}".into(),
                diff_hunks: None,
            },
            &mut anim,
        );
        thread.apply_event(
            AcpStreamEvent::CompactionCompleted {
                before_tokens: 45_000,
                after_tokens: 2_400,
                summary: "Compacted".into(),
            },
            &mut anim,
        );
        assert_eq!(thread.meter.used_tokens, 2_400);
        assert!(thread
            .blocks
            .iter()
            .any(|b| matches!(b, chat::TranscriptBlock::CompactDivider { after_tokens: 2_400, .. })));
    }

    #[test]
    fn cumulative_result_usage_never_inflates_context_meter_across_tool_loops() {
        use acp_client::AcpStreamEvent;
        let mut thread = chat::AgentThread::new("th-ctx", "Context Meter Test", "Nakroth");
        let mut anim = MascotAnimator::default();

        // Scenario A (Claude Code / Antigravity / OpenCode / OMP):
        // Per-step assistant usage reports real ~28k context; turn-end `result` reports 168k cumulative sum across 6 tool calls.
        thread.push_user_message("refactor workspace");
        thread.apply_event(
            AcpStreamEvent::TokenUsageUpdated {
                input_tokens: 27_500,
                output_tokens: 500,
                cache_read_tokens: 24_000,
                context_window_max: 0,
                is_cumulative_turn_total: false,
            },
            &mut anim,
        );
        thread.apply_event(
            AcpStreamEvent::TokenUsageUpdated {
                input_tokens: 165_000,
                output_tokens: 3_500,
                cache_read_tokens: 144_000,
                context_window_max: 369_200,
                is_cumulative_turn_total: true,
            },
            &mut anim,
        );
        // Must preserve exact 28k occupancy AND update real context window to 369.2k!
        assert_eq!(thread.meter.used_tokens, 28_000);
        assert_eq!(thread.meter.max_tokens, 369_200);

        // Scenario B (Codex `exec --json`): no per-step usage, 4 tool calls in 1 turn, cumulative `turn.completed` = 150k.
        thread.push_user_message("run cargo test");
        for i in 0..4 {
            thread.apply_event(
                AcpStreamEvent::ToolCallStarted {
                    call_id: format!("c-{i}"),
                    tool_name: "Bash".into(),
                    title: "cargo test".into(),
                    raw_input: serde_json::Value::Null,
                    target_path: None,
                },
                &mut anim,
            );
        }
        thread.apply_event(
            AcpStreamEvent::TokenUsageUpdated {
                input_tokens: 150_000,
                output_tokens: 1_000,
                cache_read_tokens: 120_000,
                context_window_max: 400_000,
                is_cumulative_turn_total: true,
            },
            &mut anim,
        );
        // Normalized by (4 tool calls + 1) = 5 calls -> 30k + 1k = 31k (NOT 151k!)
        assert_eq!(thread.meter.used_tokens, 31_000);
        assert_eq!(thread.meter.max_tokens, 400_000);
    }

    #[test]
    fn streaming_thinking_starts_collapsed_and_respects_manual_expansion() {
        use acp_client::AcpStreamEvent;
        let mut thread = chat::AgentThread::new("th-claude", "Test Claude", "Claude Code");
        let mut anim = MascotAnimator::default();
        thread.push_user_message("hello");
        thread.apply_event(
            AcpStreamEvent::ThinkingDelta {
                block_id: "think-0".into(),
                text_delta: "reasoning".into(),
                is_complete: false,
                duration_ms: None,
            },
            &mut anim,
        );
        let Some(chat::TranscriptBlock::Thinking { collapsed, is_complete, .. }) = thread.blocks.last_mut() else {
            panic!("streaming thinking block missing");
        };
        assert!(!*is_complete);
        assert!(*collapsed, "streaming thought should be collapsed by default");
        *collapsed = false; // Simulate the user opening the thought.
        thread.apply_event(
            AcpStreamEvent::MessageDelta {
                message_id: "reply-0".into(),
                text_delta: "Hi".into(),
            },
            &mut anim,
        );
        assert!(matches!(thread.blocks.get(1), Some(chat::TranscriptBlock::Thinking { collapsed: false, is_complete: true, .. })));
    }

    #[test]
    fn trailing_thinking_close_after_message_never_creates_duplicate_thought_card() {
        use acp_client::AcpStreamEvent;
        let mut thread = chat::AgentThread::new("th-byok", "Test BYOK", "Nakroth");
        let mut anim = MascotAnimator::default();
        thread.push_user_message("model kmu apa");
        thread.apply_event(
            AcpStreamEvent::ThinkingDelta {
                block_id: "byok-think-0".into(),
                text_delta: "User asks what model I am.".into(),
                is_complete: false,
                duration_ms: None,
            },
            &mut anim,
        );
        thread.apply_event(
            AcpStreamEvent::MessageDelta {
                message_id: "byok-reply-0".into(),
                text_delta: "Saya Nakroth AI.".into(),
            },
            &mut anim,
        );
        // Trailing empty close frame sent at end of SSE stream must NOT spawn a 2nd empty Thinking card
        thread.apply_event(
            AcpStreamEvent::ThinkingDelta {
                block_id: "byok-think-0".into(),
                text_delta: String::new(),
                is_complete: true,
                duration_ms: None,
            },
            &mut anim,
        );
        let think_count = thread
            .blocks
            .iter()
            .filter(|b| matches!(b, chat::TranscriptBlock::Thinking { .. }))
            .count();
        assert_eq!(think_count, 1, "must keep exactly one Thinking card per turn");
    }

    #[test]
    fn turn_completed_never_fabricates_success_and_scopes_tool_ids_per_turn() {
        use acp_client::{AcpStreamEvent, AgentActivityState};
        let mut thread = chat::AgentThread::new("th-codex", "Codex Turn", "Nakroth");
        let mut anim = MascotAnimator::default();

        thread.push_user_message("turn 1");
        thread.apply_event(
            AcpStreamEvent::ToolCallStarted {
                call_id: "item_0".into(),
                tool_name: "Bash".into(),
                title: "Bash · echo 1".into(),
                raw_input: serde_json::Value::Null,
                target_path: None,
            },
            &mut anim,
        );
        thread.apply_event(
            AcpStreamEvent::ToolCallCompleted {
                call_id: "item_0".into(),
                is_error: false,
                summary: "ok 1".into(),
                full_output: "1".into(),
                diff_hunks: None,
            },
            &mut anim,
        );
        thread.apply_event(
            AcpStreamEvent::TurnCompleted {
                stop_reason: "end_turn".into(),
                total_duration_ms: 10,
            },
            &mut anim,
        );

        thread.push_user_message("turn 2");
        thread.apply_event(
            AcpStreamEvent::ToolCallStarted {
                call_id: "item_0".into(),
                tool_name: "Bash".into(),
                title: "Bash · g++ main.cpp".into(),
                raw_input: serde_json::Value::Null,
                target_path: None,
            },
            &mut anim,
        );
        thread.apply_event(
            AcpStreamEvent::TurnCompleted {
                stop_reason: "error".into(),
                total_duration_ms: 20,
            },
            &mut anim,
        );

        let cards: Vec<_> = thread
            .blocks
            .iter()
            .filter_map(|b| match b {
                chat::TranscriptBlock::ToolCard { title, is_error, summary, .. } => {
                    Some((title.clone(), *is_error, summary.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(cards.len(), 2, "reused call_id across turns must not overwrite previous card");
        assert_eq!(cards[0], ("Bash · echo 1".into(), false, "ok 1".into()));
        assert!(cards[1].1, "unfinished tool card on TurnCompleted must be marked as error");
        assert_ne!(cards[1].2, "Completed");
        assert!(thread.current_turn_failed());
        assert_eq!(anim.state, AgentActivityState::ErrorWarning);
    }
}
