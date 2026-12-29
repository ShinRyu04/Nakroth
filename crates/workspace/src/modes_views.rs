use acp_client::sync::{
    format_relative_age, policy_label_for_provider, provider_capabilities,
};
use acp_client::AgentProviderKind;
use agent_panel::chat::{ContextAttachment, ContextAttachmentKind, TranscriptBlock};
use agent_panel::companion_bar::activity_label_and_color;
use agent_panel::sound::ChimeEvent;
use gpui::{
    div, prelude::*, px, svg, ClipboardItem, Context, Div, MouseButton, MouseDownEvent,
    MouseMoveEvent, Rgba,
};
use theme_core::{ProjectColorPalette, ProjectIdentityColor, WorkspaceMode};
use ui::{h_flex, kbd_badge, v_flex};

use crate::{ComposerPopupKind, InputTarget, NakrothRootWindow};

pub fn provider_short_label(p: &AgentProviderKind) -> &'static str {
    match p {
        AgentProviderKind::ClaudeCodeCli => "Claude Code",
        AgentProviderKind::AntigravityCli => "Google Antigravity",
        AgentProviderKind::CodexCli => "Codex CLI",
        AgentProviderKind::OpenCodeCli => "OpenCode",
        AgentProviderKind::GitHubCopilotCli => "Copilot CLI",
        AgentProviderKind::HermesCli => "Hermes Agent",
        AgentProviderKind::OmpCli => "Oh My Pi",
        AgentProviderKind::PiCli => "Pi Agent",
        AgentProviderKind::GeminiCli => "Gemini CLI",
        AgentProviderKind::QwenCodeCli => "Qwen Code",
        AgentProviderKind::KimiCli => "Kimi CLI",
        AgentProviderKind::GrokCli => "Grok CLI",
        AgentProviderKind::GooseCli => "Goose",
        AgentProviderKind::AiderCli => "Aider",
        AgentProviderKind::CursorAgentCli => "Cursor Agent",
        AgentProviderKind::DshTuiCli => "DSH TUI",
        AgentProviderKind::NativeAnthropic => "Anthropic API",
        AgentProviderKind::NativeOpenAi => "OpenAI API",
        AgentProviderKind::NativeGemini => "Gemini API",
        AgentProviderKind::NativeDeepSeek => "DeepSeek API",
        AgentProviderKind::NativeOllamaLocal => "Ollama Local",
        AgentProviderKind::CustomAcpCommand { .. } => "Custom ACP",
        AgentProviderKind::NativeCustomOpenAiCompatible { .. } => "Custom API",
    }
}

pub fn provider_brand_icon(p: &AgentProviderKind) -> &'static str {
    match p {
        AgentProviderKind::ClaudeCodeCli | AgentProviderKind::NativeAnthropic => {
            "fluxicon/brand-claude.svg"
        }
        AgentProviderKind::OpenCodeCli => "fluxicon/brand-opencode.svg",
        AgentProviderKind::GitHubCopilotCli => "fluxicon/brand-copilot.svg",
        AgentProviderKind::QwenCodeCli => "fluxicon/brand-qwen.svg",
        AgentProviderKind::KimiCli => "fluxicon/brand-kimi.svg",
        AgentProviderKind::CodexCli | AgentProviderKind::NativeOpenAi => "fluxicon/code.svg",
        _ => "fluxicon/sparkles.svg",
    }
}

pub fn render_companion_bar_interactive(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let meter = &ws.current_thread().meter;
    let run = ws.current_run();
    let state = run.companion_state(ws.mascot_animator.state);
    let mut companion = ws.mascot_animator.clone();
    companion.set_state(state);
    let (label, label_col) = activity_label_and_color(state, t);
    let ratio = meter.ratio();
    let fill_color = if ratio > 0.85 {
        t.accent_primary
    } else if ratio >= 0.60 {
        t.accent_secondary
    } else if meter.used_tokens > 0 {
        t.accent_emerald
    } else {
        t.border_subtle
    };
    let fill_w = (64.0 * ratio).clamp(if meter.used_tokens > 0 { 4.0 } else { 0.0 }, 64.0);
    // Live 15-frame GPU canvas paint_image (exact nakroth MascotView path — ZERO white flash / flicker!)
    let mascot_el = agent_panel::render_mascot_canvas(&companion, 60.0);
    let display_label: String = if run.mascot_agent_running && state == acp_client::AgentActivityState::Idle && !run.ai_active_tool_hint.is_empty() {
        if run.ai_active_tool_hint == "Finishing CLI..." { "Finishing…".into() } else { "Waiting…".into() }
    } else if ws.mascot_animator.skin == agent_panel::idle::MascotSkin::NakrothDimensionBreaker
        && state == acp_client::AgentActivityState::ErrorWarning
    {
        "💢 Rage".to_string()
    } else {
        match state {
            acp_client::AgentActivityState::Idle => i18n::t("status.idle"),
            acp_client::AgentActivityState::Thinking => i18n::t("status.thinking"),
            acp_client::AgentActivityState::Typing => i18n::t("status.typing"),
            acp_client::AgentActivityState::WaitingApproval => i18n::t("status.waiting"),
            acp_client::AgentActivityState::Celebrating => i18n::t("status.done"),
            _ => label.to_string(),
        }
    };

    // Exact Nakroth Companion Bar layout with official Chibi Hero Nakroth 15-frame RenderImage
    h_flex()
        .h(px(66.0))
        .w_full()
        .px(px(12.0))
        .gap(px(8.0))
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            div()
                .min_w(px(66.0))
                .text_size(px(11.5))
                .text_color(label_col)
                .child(display_label),
        )
        .child(div().flex_1())
        .child(
            div()
                .w(px(52.0))
                .h(px(60.0))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, _cx| {
                        this.play_mascot_chime(ChimeEvent::SessionStart);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.mascot_soundboard_open = !this.mascot_soundboard_open;
                        cx.notify();
                    }),
                )
                .child(mascot_el),
        )
        .child(
            h_flex()
                .size(px(22.0))
                .rounded(px(5.0))
                .border_1()
                .border_color(if ws.mascot_soundboard_open {
                    t.accent_primary
                } else {
                    t.border_subtle
                })
                .justify_center()
                .items_center()
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.mascot_soundboard_open = !this.mascot_soundboard_open;
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("fluxicon/volume-2.svg")
                        .size(px(12.0))
                        .text_color(if ws.mascot_soundboard_open {
                            t.accent_primary
                        } else {
                            t.text_muted
                        }),
                ),
        )
        .child(
            h_flex()
                .gap(px(7.0))
                .items_center()
                .child(
                    div()
                        .w(px(64.0))
                        .h(px(4.0))
                        .rounded(px(2.0))
                        .bg(t.bg_elevated)
                        .overflow_hidden()
                        .flex_shrink_0()
                        .child(
                            div()
                                .w(px(fill_w))
                                .h(px(4.0))
                                .rounded(px(2.0))
                                .bg(fill_color),
                        ),
                )
                .child(
                    div()
                        .font_family(crate::resolved_mono_font(&ws.settings.editor_font_family))
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .flex_shrink_0()
                        .child(meter.format_ratio_label()),
                )
                .child({
                    let ct = ws.current_thread();
                    let can_compact = !ct.blocks.is_empty()
                        || ct.external_session_id.is_some();
                    let compact_queued = ws.current_run().prompt_queue.iter().any(|p| p.text.trim() == "/compact" && p.thread_id == ws.current_thread().id && p.in_chat == ws.is_chat_pool_active() && p.project_path == ws.project_path);
                    div()
                        .h(px(20.0))
                        .px(px(7.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(if compact_queued {
                            t.accent_secondary
                        } else if ratio > 0.80 && can_compact {
                            t.accent_primary
                        } else {
                            t.border_hairline
                        })
                        .when(can_compact, |el| {
                            el.cursor_pointer()
                                .hover(|s| s.bg(t.bg_elevated).text_color(t.text_primary))
                        })
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .font_family(crate::resolved_mono_font(&ws.settings.editor_font_family))
                        .text_size(px(10.5))
                        .text_color(if compact_queued {
                            t.accent_secondary
                        } else if can_compact {
                            t.text_secondary
                        } else {
                            t.text_muted
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                if !can_compact {
                                    return;
                                }
                                if this.current_run().mascot_agent_running {
                                    if !this.current_run().prompt_queue.iter().any(|p| p.text.trim() == "/compact" && p.thread_id == this.current_thread().id && p.in_chat == this.is_chat_pool_active() && p.project_path == this.project_path) {
                                        this.enqueue_prompt(crate::QueuedPrompt {
                                            text: "/compact".into(),
                                            automatic: true,
                                            attachments: Vec::new(),
                                            in_chat: this.is_chat_pool_active(),
                                            thread_id: this.current_thread().id.clone(),
                                            project_path: this.project_path.clone(),
                                        });
                                        this.settings_status_toast =
                                            "Queued /compact (runs after current turn)".into();
                                    }
                                    cx.notify();
                                    return;
                                }
                                // Preserve user's draft input while dispatching `/compact` directly (Nakroth behavior)
                                let saved_draft = this.current_thread().draft_input.clone();
                                this.current_thread_mut().draft_input = "/compact".to_string();
                                this.send_ai_prompt(cx);
                                this.current_thread_mut().draft_input = saved_draft;
                                cx.notify();
                            }),
                        )
                        .child(if compact_queued { "/compact…" } else { "/compact" })
                }),
        )
}

/// Per-agent native GPUI Thinking animation (glyph fallback, active verb, authentic brand color).
pub fn agent_thinking_animation(
    provider: &AgentProviderKind,
    tick: usize,
    t: &theme_core::NakrothTheme,
) -> (&'static str, &'static str, Rgba) {
    match provider {
        AgentProviderKind::ClaudeCodeCli | AgentProviderKind::NativeAnthropic => {
            const VERBS: &[&str] = &["Thinking", "Reasoning", "Crafting", "Analyzing", "Percolating"];
            let verb = VERBS[(tick / 18) % VERBS.len()];
            ("*", verb, gpui::rgba(0xd97757ff))
        }
        AgentProviderKind::AntigravityCli => {
            const VERBS: &[&str] = &["Thinking", "Orchestrating", "Synthesizing", "Inspecting"];
            let verb = VERBS[(tick / 18) % VERBS.len()];
            ("::", verb, gpui::rgba(0xe0a458ff))
        }
        AgentProviderKind::OmpCli | AgentProviderKind::PiCli => {
            const VERBS: &[&str] = &["Thinking", "Streaming", "Reasoning", "Evaluating"];
            let verb = VERBS[(tick / 16) % VERBS.len()];
            ("..", verb, gpui::rgba(0xd4a373ff))
        }
        AgentProviderKind::CodexCli | AgentProviderKind::NativeOpenAi => {
            const VERBS: &[&str] = &["Working", "Reasoning", "Planning", "Checking"];
            ("o", VERBS[(tick / 20) % VERBS.len()], t.text_primary)
        }
        AgentProviderKind::GeminiCli | AgentProviderKind::NativeGemini => {
            const VERBS: &[&str] = &["Thinking", "Synthesizing", "Evaluating"];
            ("+", VERBS[(tick / 20) % VERBS.len()], t.accent_secondary)
        }
        AgentProviderKind::OpenCodeCli => {
            const VERBS: &[&str] = &["Processing", "Thinking", "Building"];
            ("=", VERBS[(tick / 18) % VERBS.len()], t.accent_emerald)
        }
        _ => {
            const VERBS: &[&str] = &["Thinking", "Reasoning", "Generating"];
            ("<>", VERBS[(tick / 20) % VERBS.len()], t.accent_primary)
        }
    }
}

/// Pure native GPUI vector Thinking animation (100% Rust canvas, authentic per-agent native styles,
/// zero Unicode emoji fallback on Windows!).
pub fn render_agent_thinking_vector(
    provider: &AgentProviderKind,
    tick: usize,
    is_complete: bool,
    color: Rgba,
) -> Div {
    let style_kind: u8 = match provider {
        AgentProviderKind::ClaudeCodeCli | AgentProviderKind::NativeAnthropic => 0,
        AgentProviderKind::CodexCli | AgentProviderKind::NativeOpenAi => 1,
        AgentProviderKind::GeminiCli | AgentProviderKind::NativeGemini => 2,
        AgentProviderKind::OpenCodeCli => 3,
        AgentProviderKind::AntigravityCli => 4,
        AgentProviderKind::OmpCli | AgentProviderKind::PiCli => 5,
        _ => 6,
    };
    let angle_base = if is_complete { 0.0 } else { (tick as f32) * 0.28 };
    div().size(px(14.0)).flex_shrink_0().child(
        gpui::canvas(
            move |_, _, _| (),
            move |bounds, _, window, _| {
                let cx_p: f32 = bounds.origin.x.into();
                let cy_p: f32 = bounds.origin.y.into();
                let bw: f32 = bounds.size.width.into();
                let bh: f32 = bounds.size.height.into();
                let mx = cx_p + bw * 0.5;
                let my = cy_p + bh * 0.5;
                let r = (bw.min(bh) * 0.42).max(3.5);
                match style_kind {
                    0 => {
                        // Claude Code: 8-ray rotating terracotta starburst
                        let rays = 8;
                        for i in 0..rays {
                            let a = angle_base + (i as f32) * std::f32::consts::TAU / (rays as f32);
                            let inner = if i % 2 == 0 { r * 0.22 } else { r * 0.32 };
                            let outer = if i % 2 == 0 { r } else { r * 0.78 };
                            let mut pb = gpui::PathBuilder::stroke(px(1.5));
                            pb.move_to(gpui::point(px(mx + a.cos() * inner), px(my + a.sin() * inner)));
                            pb.line_to(gpui::point(px(mx + a.cos() * outer), px(my + a.sin() * outer)));
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, color);
                            }
                        }
                    }
                    1 => {
                        // Codex CLI: orbiting 6-dot ring
                        for i in 0..6 {
                            let a = angle_base + (i as f32) * std::f32::consts::TAU / 6.0;
                            let alpha = if is_complete { 0.75 } else { 0.25 + 0.75 * ((i as f32) / 5.0) };
                            let dx = mx + a.cos() * (r * 0.78);
                            let dy = my + a.sin() * (r * 0.78);
                            let mut pb = gpui::PathBuilder::fill();
                            pb.move_to(gpui::point(px(dx - 1.3), px(dy - 1.3)));
                            pb.line_to(gpui::point(px(dx + 1.3), px(dy - 1.3)));
                            pb.line_to(gpui::point(px(dx + 1.3), px(dy + 1.3)));
                            pb.line_to(gpui::point(px(dx - 1.3), px(dy + 1.3)));
                            pb.close();
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, Rgba { a: alpha, ..color });
                            }
                        }
                    }
                    2 => {
                        // Gemini CLI / Native Gemini: pulsing 4-point diamond star
                        let pulse = if is_complete { 0.9 } else { 0.72 + 0.28 * angle_base.sin().abs() };
                        let ro = r * pulse;
                        let ri = r * 0.28 * pulse;
                        let mut pb = gpui::PathBuilder::fill();
                        pb.move_to(gpui::point(px(mx), px(my - ro)));
                        pb.line_to(gpui::point(px(mx + ri), px(my - ri)));
                        pb.line_to(gpui::point(px(mx + ro), px(my)));
                        pb.line_to(gpui::point(px(mx + ri), px(my + ri)));
                        pb.line_to(gpui::point(px(mx), px(my + ro)));
                        pb.line_to(gpui::point(px(mx - ri), px(my + ri)));
                        pb.line_to(gpui::point(px(mx - ro), px(my)));
                        pb.line_to(gpui::point(px(mx - ri), px(my - ri)));
                        pb.close();
                        if let Ok(path) = pb.build() {
                            window.paint_path(path, color);
                        }
                    }
                    3 => {
                        // OpenCode: 3-bar emerald equalizer sweep
                        for i in 0..3 {
                            let phase = if is_complete { 0.7 } else { ((angle_base + i as f32 * 1.1).sin() + 1.0) * 0.5 };
                            let h = 3.0 + phase * (bh - 5.0);
                            let x = cx_p + 2.0 + (i as f32) * 4.0;
                            let y = my - h * 0.5;
                            let mut pb = gpui::PathBuilder::fill();
                            pb.move_to(gpui::point(px(x), px(y)));
                            pb.line_to(gpui::point(px(x + 2.2), px(y)));
                            pb.line_to(gpui::point(px(x + 2.2), px(y + h)));
                            pb.line_to(gpui::point(px(x), px(y + h)));
                            pb.close();
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, color);
                            }
                        }
                    }
                    4 => {
                        // Antigravity (`agy`): 2x2 orbital matrix dot-pulse (clockwise lit chase)
                        let active_idx = if is_complete { 4usize } else { (tick / 3) % 4 };
                        let offsets = [(-2.6_f32, -2.6_f32), (2.6, -2.6), (2.6, 2.6), (-2.6, 2.6)];
                        for (i, (ox, oy)) in offsets.iter().enumerate() {
                            let alpha = if is_complete {
                                0.8
                            } else if i == active_idx {
                                1.0
                            } else if (i + 1) % 4 == active_idx {
                                0.55
                            } else {
                                0.22
                            };
                            let sz = if !is_complete && i == active_idx { 1.85 } else { 1.4 };
                            let dx = mx + *ox;
                            let dy = my + *oy;
                            let mut pb = gpui::PathBuilder::fill();
                            pb.move_to(gpui::point(px(dx - sz), px(dy - sz)));
                            pb.line_to(gpui::point(px(dx + sz), px(dy - sz)));
                            pb.line_to(gpui::point(px(dx + sz), px(dy + sz)));
                            pb.line_to(gpui::point(px(dx - sz), px(dy + sz)));
                            pb.close();
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, Rgba { a: alpha, ..color });
                            }
                        }
                    }
                    5 => {
                        // OMP / Pi: authentic 2x3 Braille dot-wave spinner
                        let active = (tick / 2) % 6;
                        let coords = [
                            (-2.3_f32, -3.5_f32),
                            (2.3, -3.5),
                            (2.3, 0.0),
                            (2.3, 3.5),
                            (-2.3, 3.5),
                            (-2.3, 0.0),
                        ];
                        for (i, (ox, oy)) in coords.iter().enumerate() {
                            let dist = (active + 6 - i) % 6;
                            let alpha = if is_complete {
                                0.78
                            } else {
                                match dist {
                                    0 => 1.0,
                                    1 => 0.68,
                                    2 => 0.40,
                                    _ => 0.18,
                                }
                            };
                            let dx = mx + *ox;
                            let dy = my + *oy;
                            let mut pb = gpui::PathBuilder::fill();
                            pb.move_to(gpui::point(px(dx - 1.2), px(dy - 1.2)));
                            pb.line_to(gpui::point(px(dx + 1.2), px(dy - 1.2)));
                            pb.line_to(gpui::point(px(dx + 1.2), px(dy + 1.2)));
                            pb.line_to(gpui::point(px(dx - 1.2), px(dy + 1.2)));
                            pb.close();
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, Rgba { a: alpha, ..color });
                            }
                        }
                    }
                    _ => {
                        // BYOK / Custom API: Abyssal Crimson hollow diamond pulse
                        let pulse = if is_complete { 0.85 } else { 0.68 + 0.32 * angle_base.sin().abs() };
                        let ro = r * pulse;
                        let mut pb = gpui::PathBuilder::stroke(px(1.6));
                        pb.move_to(gpui::point(px(mx), px(my - ro)));
                        pb.line_to(gpui::point(px(mx + ro), px(my)));
                        pb.line_to(gpui::point(px(mx), px(my + ro)));
                        pb.line_to(gpui::point(px(mx - ro), px(my)));
                        pb.close();
                        if let Ok(path) = pb.build() {
                            window.paint_path(path, color);
                        }
                        let mut inner = gpui::PathBuilder::fill();
                        let ri = (ro * 0.34).max(1.2);
                        inner.move_to(gpui::point(px(mx), px(my - ri)));
                        inner.line_to(gpui::point(px(mx + ri), px(my)));
                        inner.line_to(gpui::point(px(mx), px(my + ri)));
                        inner.line_to(gpui::point(px(mx - ri), px(my)));
                        inner.close();
                        if let Ok(path) = inner.build() {
                            window.paint_path(path, Rgba { a: 0.75, ..color });
                        }
                    }
                }
            },
        )
        .size_full(),
    )
}

/// Renders assistant replies with real Markdown formatting: headings, lists, blockquotes,
/// dividers, and syntax-highlighted fenced code blocks with 1-click Copy button.
fn render_ai_inline_text(
    id_seed: usize,
    raw: &str,
    font_size: f32,
    base_color: Rgba,
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> gpui::AnyElement {
    use crate::v114_features::InlineStyleKind;
    let t = &ws.theme;
    let palette = ws.project_palette();
    let parsed = crate::v114_features::parse_markdown_inline(raw);
    let text = if parsed.plain.is_empty() {
        " ".to_string()
    } else {
        parsed.plain
    };
    let len = text.len();

    let mut raw_spans: Vec<(std::ops::Range<usize>, InlineStyleKind)> = parsed
        .spans
        .into_iter()
        .filter(|(r, _)| {
            r.start < r.end
                && r.end <= len
                && text.is_char_boundary(r.start)
                && text.is_char_boundary(r.end)
        })
        .collect();
    raw_spans.sort_by(|a, b| a.0.start.cmp(&b.0.start).then(a.0.end.cmp(&b.0.end)));

    let mut highlights: Vec<(std::ops::Range<usize>, gpui::HighlightStyle)> =
        Vec::with_capacity(raw_spans.len());
    let mut last_end = 0usize;
    for (range, kind) in raw_spans {
        let start = range.start.max(last_end);
        if start >= range.end || !text.is_char_boundary(start) {
            continue;
        }
        let style = match kind {
            InlineStyleKind::Bold => gpui::HighlightStyle {
                color: Some(t.text_primary.into()),
                font_weight: Some(gpui::FontWeight::SEMIBOLD),
                ..Default::default()
            },
            InlineStyleKind::Italic => gpui::HighlightStyle {
                color: Some(t.text_secondary.into()),
                font_style: Some(gpui::FontStyle::Italic),
                ..Default::default()
            },
            InlineStyleKind::Code => gpui::HighlightStyle {
                color: Some(t.text_primary.into()),
                background_color: Some(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.09 }.into()),
                ..Default::default()
            },
            InlineStyleKind::Strikethrough => gpui::HighlightStyle {
                color: Some(t.text_muted.into()),
                strikethrough: Some(gpui::StrikethroughStyle {
                    thickness: px(1.0),
                    color: Some(t.text_muted.into()),
                }),
                ..Default::default()
            },
            InlineStyleKind::Link => gpui::HighlightStyle {
                color: Some(palette.primary.into()),
                underline: Some(gpui::UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(palette.primary.into()),
                    wavy: false,
                }),
                ..Default::default()
            },
        };
        last_end = range.end;
        highlights.push((start..range.end, style));
    }

    let valid_links: Vec<(std::ops::Range<usize>, String)> = parsed
        .links
        .into_iter()
        .filter(|(r, u)| {
            !u.trim().is_empty()
                && r.start < r.end
                && r.end <= len
                && text.is_char_boundary(r.start)
                && text.is_char_boundary(r.end)
        })
        .collect();

    let styled = if highlights.is_empty() {
        gpui::StyledText::new(text)
    } else {
        gpui::StyledText::new(text).with_highlights(highlights)
    };

    let container = div()
        .w_full()
        .min_w_0()
        .text_size(px(font_size))
        .line_height(px(font_size * 1.55))
        .text_color(base_color);

    if valid_links.is_empty() {
        container.child(styled).into_any_element()
    } else {
        let ranges: Vec<std::ops::Range<usize>> =
            valid_links.iter().map(|(r, _)| r.clone()).collect();
        let urls: Vec<String> = valid_links.into_iter().map(|(_, u)| u).collect();
        let entity = cx.entity();
        let interactive = gpui::InteractiveText::new(
            gpui::ElementId::Name(format!("ai-md-inline-{id_seed}").into()),
            styled,
        )
        .on_click(ranges, move |range_ix, _window, app| {
            if let Some(url) = urls.get(range_ix) {
                if let Some((path, line)) = crate::v114_features::parse_file_link_target(url) {
                    entity.update(app, |this, cx| {
                        this.mode = WorkspaceMode::Editor;
                        this.open_path_in_editor(path.clone(), line);
                        cx.notify();
                    });
                } else if url.starts_with("http://") || url.starts_with("https://") {
                    crate::v113_features::open_url_external(url);
                }
            }
        });
        container.child(interactive).into_any_element()
    }
}

fn parse_numbered_list_item(trimmed: &str) -> Option<(&str, &str)> {
    let dot_pos = trimmed.find(". ")?;
    if dot_pos == 0 || dot_pos > 4 {
        return None;
    }
    let num = &trimmed[..dot_pos];
    if num.bytes().all(|b| b.is_ascii_digit()) {
        Some((num, &trimmed[dot_pos + 2..]))
    } else {
        None
    }
}

fn flush_md_para(
    root: Div,
    buf: &mut Vec<String>,
    seed: &mut usize,
    ai_sz: f32,
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    if buf.is_empty() {
        return root;
    }
    let body = buf.join("\n");
    buf.clear();
    *seed = seed.wrapping_add(1);
    root.child(render_ai_inline_text(
        *seed,
        &body,
        ai_sz,
        ws.theme.text_secondary,
        ws,
        cx,
    ))
}

fn flush_md_table(
    root: Div,
    t_rows: &mut Vec<Vec<String>>,
    seed: &mut usize,
    ai_sz: f32,
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    if t_rows.is_empty() {
        return root;
    }
    let t = &ws.theme;
    let rows = std::mem::take(t_rows);
    let mut tbl = v_flex()
        .w_full()
        .min_w_0()
        .my(px(4.0))
        .rounded(px(6.0))
        .bg(t.bg_void)
        .border_1()
        .border_color(t.border_hairline)
        .overflow_hidden();
    for (r_idx, cols) in rows.into_iter().enumerate() {
        let is_hdr = r_idx == 0;
        let mut row_el = h_flex()
            .w_full()
            .min_w_0()
            .px(px(8.0))
            .py(px(5.0))
            .gap(px(8.0))
            .bg(if is_hdr {
                t.bg_elevated
            } else if r_idx % 2 == 0 {
                Rgba { a: 0.35, ..t.bg_panel }
            } else {
                t.bg_void
            })
            .border_b_1()
            .border_color(t.border_hairline);
        let cell_sz = if is_hdr {
            (ai_sz - 1.0).max(9.0)
        } else {
            (ai_sz - 0.5).max(9.0)
        };
        let cell_col = if is_hdr {
            t.text_primary
        } else {
            t.text_secondary
        };
        for cell in cols {
            *seed = seed.wrapping_add(1);
            let inline = render_ai_inline_text(*seed, cell.trim(), cell_sz, cell_col, ws, cx);
            row_el = row_el.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .when(is_hdr, |el| el.font_weight(gpui::FontWeight::SEMIBOLD))
                    .child(inline),
            );
        }
        tbl = tbl.child(row_el);
    }
    root.child(tbl)
}

fn render_md_code_block(
    code_lang: &str,
    code_lines: &[String],
    seed: &mut usize,
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let mono_font = crate::resolved_mono_font(&ws.settings.editor_font_family);
    let code_text = code_lines.join("\n");
    let copy_txt = code_text.clone();
    let apply_txt = code_text.clone();
    let run_txt = code_text;
    let lang_lc = code_lang.to_ascii_lowercase();
    let is_shell_block = matches!(
        lang_lc.as_str(),
        "sh" | "bash" | "zsh" | "shell" | "ps1" | "powershell" | "pwsh" | "cmd" | "bat"
    );
    let lang_lbl = if code_lang.is_empty() {
        "code".to_string()
    } else {
        code_lang.to_string()
    };
    let lang_for_apply = lang_lbl.clone();
    let lang_id = lang::LanguageId::from_ext(code_lang);
    let is_long = code_lines.len() > 24;
    *seed = seed.wrapping_add(1);
    let scroll_id = gpui::ElementId::Name(format!("ai-code-scroll-{}", *seed).into());

    let mut code_body = v_flex()
        .id(scroll_id)
        .w_full()
        .min_w_0()
        .p(px(10.0))
        .gap(px(1.5))
        .when(is_long, |el| el.max_h(px(340.0)).overflow_y_scroll())
        .when(!is_long, |el| el.overflow_hidden());

    for ln in code_lines.iter().take(240) {
        let spans = lang::highlight_line(ln, lang_id);
        if spans.is_empty() {
            code_body = code_body.child(
                div()
                    .font_family(mono_font.clone())
                    .text_size(px(11.5))
                    .text_color(t.text_primary)
                    .child(if ln.is_empty() { " ".to_string() } else { ln.clone() }),
            );
        } else {
            let mut row = h_flex().w_full().min_w_0().flex_wrap();
            let mut cursor = 0usize;
            for sp in spans {
                if sp.byte_range.start > cursor {
                    if let Some(plain) = ln.get(cursor..sp.byte_range.start) {
                        row = row.child(
                            div()
                                .font_family(mono_font.clone())
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .child(plain.to_string()),
                        );
                    }
                }
                if let Some(seg) = ln.get(sp.byte_range.clone()) {
                    row = row.child(
                        div()
                            .font_family(mono_font.clone())
                            .text_size(px(11.5))
                            .text_color(sp.capture.color(&t.syntax))
                            .child(seg.to_string()),
                    );
                }
                cursor = sp.byte_range.end;
            }
            if cursor < ln.len() {
                if let Some(tail) = ln.get(cursor..) {
                    row = row.child(
                        div()
                            .font_family(mono_font.clone())
                            .text_size(px(11.5))
                            .text_color(t.text_primary)
                            .child(tail.to_string()),
                    );
                }
            }
            code_body = code_body.child(row);
        }
    }

    v_flex()
        .w_full()
        .min_w_0()
        .rounded(px(7.0))
        .bg(t.bg_void)
        .border_1()
        .border_color(t.border_hairline)
        .overflow_hidden()
        .child(
            h_flex()
                .w_full()
                .h(px(26.0))
                .px(px(10.0))
                .bg(t.bg_panel)
                .border_b_1()
                .border_color(t.border_hairline)
                .justify_between()
                .items_center()
                .child(
                    div()
                        .font_family(mono_font)
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(lang_lbl),
                )
                .child(
                    h_flex()
                        .gap(px(5.0))
                        .items_center()
                        .when(is_shell_block, |el| {
                            el.child(
                                div()
                                    .px(px(7.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(t.accent_emerald)
                                    .cursor_pointer()
                                    .text_size(px(10.0))
                                    .text_color(t.bg_void)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            this.run_terminal_command_async(
                                                run_txt.clone(),
                                                cx,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("▶ Run")),
                            )
                        })
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .bg(palette.subtle_bg)
                                .border_1()
                                .border_color(palette.primary)
                                .cursor_pointer()
                                .text_size(px(10.0))
                                .text_color(palette.primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.apply_ai_code_block_to_editor(
                                            &apply_txt,
                                            &lang_for_apply,
                                        );
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Apply")),
                        )
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .bg(t.bg_elevated)
                                .cursor_pointer()
                                .hover(|s| s.text_color(palette.primary))
                                .text_size(px(10.0))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |_this, _ev, _win, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_txt.clone(),
                                        ));
                                    }),
                                )
                                .child(i18n::tr("Copy")),
                        ),
                ),
        )
        .child(code_body)
}

pub(crate) fn render_rich_assistant_markdown(
    text: &str,
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let ai_sz = ws.settings.chat_ai_font_size.clamp(9.0, 28.0);
    let mut seed: usize = {
        let mut h: usize = 0x811c_9dc5;
        for b in text.as_bytes().iter().take(256) {
            h = h.wrapping_mul(0x0100_0193) ^ (*b as usize);
        }
        (h & 0x00ff_ffff).wrapping_mul(1024)
    };

    let mut root = v_flex().w_full().min_w_0().px(px(4.0)).py(px(2.0)).gap(px(6.0));

    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_lines: Vec<String> = Vec::new();
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut para_buf: Vec<String> = Vec::new();

    for raw_line in text.lines() {
        let indent_spaces = raw_line.len().saturating_sub(raw_line.trim_start().len());
        let trimmed = raw_line.trim_start();
        if let Some(fence) = trimmed.strip_prefix("```") {
            if !in_code {
                root = flush_md_table(root, &mut table_rows, &mut seed, ai_sz, ws, cx);
                root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
                in_code = true;
                code_lang = fence.trim().to_string();
                code_lines.clear();
            } else {
                root = root.child(render_md_code_block(&code_lang, &code_lines, &mut seed, ws, cx));
                in_code = false;
                code_lang.clear();
                code_lines.clear();
            }
            continue;
        }
        if in_code {
            code_lines.push(raw_line.to_string());
            continue;
        }
        if trimmed.is_empty() {
            root = flush_md_table(root, &mut table_rows, &mut seed, ai_sz, ws, cx);
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            continue;
        }
        if let Some((alt, src)) = crate::workspace_ui_helpers::parse_chat_image_line(trimmed) {
            root = flush_md_table(root, &mut table_rows, &mut seed, ai_sz, ws, cx);
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            if let Some(local_path) =
                crate::workspace_ui_helpers::resolve_chat_image_path(&src, &ws.project_path)
            {
                let click_path = local_path.clone();
                let click_cap = if alt.is_empty() {
                    local_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("Image")
                        .to_string()
                } else {
                    alt.clone()
                };
                root = root.child(
                    v_flex()
                        .my(px(4.0))
                        .p(px(6.0))
                        .gap(px(4.0))
                        .rounded(px(6.0))
                        .bg(t.bg_void)
                        .border_1()
                        .border_color(t.border_hairline)
                        .cursor_pointer()
                        .hover(|s| s.border_color(t.border_subtle))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.open_media_lightbox(click_path.clone(), click_cap.clone(), 0);
                                cx.notify();
                            }),
                        )
                        .child(
                            gpui::img(local_path)
                                .max_w(px(420.0))
                                .max_h(px(280.0))
                                .rounded(px(4.0))
                                .object_fit(gpui::ObjectFit::Contain),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(if alt.is_empty() { src.clone() } else { alt }),
                                )
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(t.text_muted)
                                        .child("Click to zoom"),
                                ),
                        ),
                );
            } else if src.starts_with("http://") || src.starts_with("https://") {
                let url_open = src.clone();
                root = root.child(
                    h_flex()
                        .my(px(3.0))
                        .px(px(8.0))
                        .py(px(5.0))
                        .gap(px(6.0))
                        .rounded(px(5.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_hairline)
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |_this, _ev, _win, cx| {
                                cx.stop_propagation();
                                crate::v113_features::open_url_external(&url_open);
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/image.svg")
                                .size(px(12.0))
                                .text_color(palette.primary),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(format!(
                                    "{} ({})",
                                    if alt.is_empty() { "Open image" } else { &alt },
                                    src
                                )),
                        ),
                );
            } else {
                root = root.child(
                    h_flex()
                        .my(px(3.0))
                        .px(px(8.0))
                        .py(px(4.5))
                        .gap(px(6.0))
                        .rounded(px(5.0))
                        .bg(t.bg_void)
                        .border_1()
                        .border_color(t.border_hairline)
                        .items_center()
                        .child(
                            svg()
                                .path("fluxicon/image.svg")
                                .size(px(11.0))
                                .text_color(t.text_muted),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(format!(
                                    "Image unavailable: {} ({})",
                                    if alt.is_empty() { "image" } else { &alt },
                                    src
                                )),
                        ),
                );
            }
            continue;
        }
        if trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.len() >= 3 {
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            let cells: Vec<String> = trimmed
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim().to_string())
                .collect();
            let is_sep = cells
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' '));
            if !is_sep {
                table_rows.push(cells);
            }
            continue;
        }
        if !table_rows.is_empty() {
            root = flush_md_table(root, &mut table_rows, &mut seed, ai_sz, ws, cx);
        }
        if trimmed == "---" || trimmed == "***" {
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            root = root.child(div().my(px(4.0)).h(px(1.0)).w_full().bg(t.border_hairline));
            continue;
        }
        if let Some(h4) = trimmed.strip_prefix("#### ") {
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            seed = seed.wrapping_add(1);
            root = root.child(
                div()
                    .w_full()
                    .min_w_0()
                    .pt(px(4.0))
                    .pb(px(1.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(render_ai_inline_text(seed, h4, ai_sz, t.text_primary, ws, cx)),
            );
            continue;
        }
        if let Some(h3) = trimmed.strip_prefix("### ") {
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            seed = seed.wrapping_add(1);
            root = root.child(
                div()
                    .w_full()
                    .min_w_0()
                    .pt(px(5.0))
                    .pb(px(1.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(render_ai_inline_text(
                        seed,
                        h3,
                        ai_sz + 1.0,
                        t.text_primary,
                        ws,
                        cx,
                    )),
            );
            continue;
        }
        if let Some(h2) = trimmed.strip_prefix("## ") {
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            seed = seed.wrapping_add(1);
            root = root.child(
                div()
                    .w_full()
                    .min_w_0()
                    .pt(px(7.0))
                    .pb(px(1.5))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(render_ai_inline_text(
                        seed,
                        h2,
                        ai_sz + 2.0,
                        t.text_primary,
                        ws,
                        cx,
                    )),
            );
            continue;
        }
        if let Some(h1) = trimmed.strip_prefix("# ") {
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            seed = seed.wrapping_add(1);
            root = root.child(
                div()
                    .w_full()
                    .min_w_0()
                    .pt(px(8.0))
                    .pb(px(2.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(render_ai_inline_text(
                        seed,
                        h1,
                        ai_sz + 3.5,
                        palette.primary,
                        ws,
                        cx,
                    )),
            );
            continue;
        }
        if let Some(quote) = trimmed
            .strip_prefix("> ")
            .or_else(|| if trimmed == ">" { Some("") } else { None })
        {
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            seed = seed.wrapping_add(1);
            root = root.child(
                div()
                    .w_full()
                    .min_w_0()
                    .pl(px(10.0))
                    .py(px(3.0))
                    .border_l_2()
                    .border_color(palette.primary)
                    .child(render_ai_inline_text(
                        seed,
                        quote,
                        (ai_sz - 0.5).max(9.0),
                        t.text_secondary,
                        ws,
                        cx,
                    )),
            );
            continue;
        }
        let nest_lvl = (indent_spaces / 2).min(3);
        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            seed = seed.wrapping_add(1);
            let bullet_char = if nest_lvl == 0 { "•" } else { "◦" };
            root = root.child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .pl(px(6.0 + (nest_lvl as f32) * 14.0))
                    .gap(px(6.0))
                    .items_start()
                    .child(
                        div()
                            .text_size(px(ai_sz))
                            .line_height(px(ai_sz * 1.55))
                            .text_color(palette.primary)
                            .flex_shrink_0()
                            .child(bullet_char),
                    )
                    .child(
                        div().flex_1().min_w_0().child(render_ai_inline_text(
                            seed,
                            item,
                            ai_sz,
                            t.text_secondary,
                            ws,
                            cx,
                        )),
                    ),
            );
            continue;
        }
        if let Some((num_str, item)) = parse_numbered_list_item(trimmed) {
            root = flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx);
            seed = seed.wrapping_add(1);
            root = root.child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .pl(px(6.0 + (nest_lvl as f32) * 14.0))
                    .gap(px(6.0))
                    .items_start()
                    .child(
                        div()
                            .text_size(px(ai_sz))
                            .line_height(px(ai_sz * 1.55))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(palette.primary)
                            .flex_shrink_0()
                            .child(format!("{num_str}.")),
                    )
                    .child(
                        div().flex_1().min_w_0().child(render_ai_inline_text(
                            seed,
                            item,
                            ai_sz,
                            t.text_secondary,
                            ws,
                            cx,
                        )),
                    ),
            );
            continue;
        }
        para_buf.push(raw_line.to_string());
    }
    if !table_rows.is_empty() {
        root = flush_md_table(root, &mut table_rows, &mut seed, ai_sz, ws, cx);
    }
    if in_code && !code_lines.is_empty() {
        root = root.child(render_md_code_block(&code_lang, &code_lines, &mut seed, ws, cx));
    }
    flush_md_para(root, &mut para_buf, &mut seed, ai_sz, ws, cx)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolCategory {
    Read,
    Edit,
    Run,
    Search,
    List,
    Todo,
    Other,
}

struct ToolVisualMeta {
    category: ToolCategory,
    svg_path: &'static str,
    verb: &'static str,
    accent: Rgba,
    dot_color: Rgba,
    is_mono_target: bool,
}

fn tool_card_visuals(
    tool_name: &str,
    has_target_path: bool,
    completed: bool,
    is_error: bool,
    t: &theme_core::NakrothTheme,
    palette: &theme_core::ProjectColorPalette,
) -> ToolVisualMeta {
    let dot_color = if is_error {
        t.accent_danger
    } else if completed {
        t.accent_emerald
    } else {
        t.accent_secondary
    };
    let lower = tool_name.to_ascii_lowercase();
    let (category, svg_path, verb, accent, is_bash) = match lower.as_str() {
        "bash" | "shell" | "terminal" | "run_command" | "terminal_run" => (
            ToolCategory::Run,
            "fluxicon/square-terminal.svg",
            "Run",
            t.accent_secondary,
            true,
        ),
        "read" | "view_file" | "read_file" => (
            ToolCategory::Read,
            "fluxicon/file-text.svg",
            "Read",
            t.text_secondary,
            false,
        ),
        "list_dir" | "list_directory" => (
            ToolCategory::List,
            "fluxicon/folder-tree.svg",
            "List",
            t.text_secondary,
            false,
        ),
        "write" | "edit" | "multiedit" | "write_file" | "edit_file" | "apply_patch" | "apply_edits" | "file_change" => (
            ToolCategory::Edit,
            "fluxicon/code-xml.svg",
            "Edit",
            t.accent_emerald,
            false,
        ),
        "grep" | "glob" | "search" | "grep_search" | "websearch" | "webfetch" => (
            ToolCategory::Search,
            "fluxicon/search.svg",
            "Search",
            palette.primary,
            false,
        ),
        "todowrite" | "todo" => (
            ToolCategory::Todo,
            "fluxicon/square-check.svg",
            "Todo",
            palette.primary,
            false,
        ),
        _ => (
            ToolCategory::Other,
            "fluxicon/code-xml.svg",
            "Tool",
            dot_color,
            false,
        ),
    };
    ToolVisualMeta {
        category,
        svg_path,
        verb,
        accent,
        dot_color,
        is_mono_target: is_bash || has_target_path,
    }
}

fn format_tool_group_summary(blocks: &[TranscriptBlock]) -> String {
    let total = blocks.len();
    let (mut reads, mut searches, mut cmds, mut edits, mut lists) = (0usize, 0usize, 0usize, 0usize, 0usize);
    for blk in blocks {
        if let TranscriptBlock::ToolCard { tool_name, .. } = blk {
            match tool_name.to_ascii_lowercase().as_str() {
                "read" | "view_file" | "read_file" => reads += 1,
                "grep" | "glob" | "search" | "grep_search" | "websearch" | "webfetch" => {
                    searches += 1
                }
                "bash" | "shell" | "terminal" | "run_command" | "terminal_run" => cmds += 1,
                "write" | "edit" | "multiedit" | "write_file" | "edit_file" => edits += 1,
                "list_dir" | "list_directory" => lists += 1,
                _ => {}
            }
        }
    }
    let mut parts: Vec<String> = Vec::new();
    if reads > 0 {
        parts.push(if reads == 1 {
            "1 read".to_string()
        } else {
            format!("{reads} reads")
        });
    }
    if searches > 0 {
        parts.push(if searches == 1 {
            "1 search".to_string()
        } else {
            format!("{searches} searches")
        });
    }
    if cmds > 0 {
        parts.push(if cmds == 1 {
            "1 command".to_string()
        } else {
            format!("{cmds} commands")
        });
    }
    if edits > 0 {
        parts.push(if edits == 1 {
            "1 edit".to_string()
        } else {
            format!("{edits} edits")
        });
    }
    if lists > 0 {
        parts.push(if lists == 1 {
            "1 list".to_string()
        } else {
            format!("{lists} lists")
        });
    }
    if parts.is_empty() {
        format!("Worked · {total} steps")
    } else {
        format!("Worked · {} · {total} steps", parts.join(", "))
    }
}

#[allow(clippy::too_many_arguments)]
fn render_compact_tool_row(
    idx: usize,
    tool_name: &str,
    title: &str,
    target_path: Option<&std::path::PathBuf>,
    completed: bool,
    is_error: bool,
    summary: &str,
    full_output: &str,
    diff_hunks: Option<&[acp_client::ToolDiffHunk]>,
    expanded: bool,
    indented: bool,
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let meta = tool_card_visuals(tool_name, target_path.is_some(), completed, is_error, t, &palette);
    let mono_font = crate::resolved_mono_font(&ws.settings.editor_font_family);
    let diff_text: Option<String> = diff_hunks
        .filter(|_| meta.category == ToolCategory::Edit)
        .map(|hs| {
            hs.iter()
                .map(|h| h.unified_patch.as_str())
                .collect::<Vec<_>>()
                .join("")
        })
        .filter(|s| !s.trim().is_empty());
    let diff_source = diff_text.as_deref().unwrap_or("");
    let added_lines = diff_source
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .count();
    let removed_lines = diff_source
        .lines()
        .filter(|l| l.starts_with('-') && !l.starts_with("---"))
        .count();
    let display_title = if meta.category == ToolCategory::Run && !title.starts_with('$') {
        format!("$ {title}")
    } else {
        title.to_string()
    };
    let expandable = !diff_source.trim().is_empty() || (is_error && !summary.trim().is_empty());

    let screenshot_path = crate::workspace_ui_helpers::extract_computer_use_image_path(
        tool_name,
        summary,
        full_output,
        &ws.project_path,
    );

    let mut header_row = h_flex()
        .w_full()
        .min_w_0()
        .gap(px(5.5))
        .items_center()
        .child(div().size(px(5.5)).rounded(px(3.0)).flex_shrink_0().bg(meta.dot_color))
        .child(
            svg()
                .path(meta.svg_path)
                .size(px(11.0))
                .flex_shrink_0()
                .text_color(meta.accent),
        )
        .child(
            div()
                .text_size(px(10.5))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(meta.accent)
                .flex_shrink_0()
                .child(meta.verb),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .when(meta.is_mono_target, |el| el.font_family(mono_font.clone()))
                .text_size(px(10.5))
                .text_color(t.text_secondary)
                .child(display_title),
        );

    if added_lines > 0 || removed_lines > 0 {
        header_row = header_row.child(
            h_flex()
                .gap(px(4.0))
                .flex_shrink_0()
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(t.accent_emerald)
                        .child(format!("+{added_lines}")),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(t.accent_danger)
                        .child(format!("-{removed_lines}")),
                ),
        );
    }

    if let Some(tp) = target_path.cloned() {
        header_row = header_row.child(
            div()
                .px(px(4.0))
                .py(px(1.0))
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.text_color(palette.primary))
                .text_size(px(10.0))
                .text_color(t.text_muted)
                .flex_shrink_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.open_path_in_editor(tp.clone(), None);
                        cx.notify();
                    }),
                )
                .child(i18n::tr("Open")),
        );
    }

    if is_error || !completed {
        header_row = header_row.child(
            div()
                .text_size(px(10.0))
                .text_color(meta.dot_color)
                .flex_shrink_0()
                .child(if is_error { "Error" } else { "Running…" }),
        );
    }

    if expandable {
        header_row = header_row.child(
            div()
                .text_size(px(10.0))
                .text_color(t.text_muted)
                .flex_shrink_0()
                .child(if expanded { "▾" } else { "▸" }),
        );
    }

    // Compact tool row without stacked cards while running or done
    let mut row_wrap = v_flex()
        .w_full()
        .min_w_0()
        .px(px(6.0))
        .py(px(2.5))
        .gap(px(3.0))
        .rounded(px(4.0))
        .when(indented, |el| {
            el.pl(px(16.0))
                .border_l_1()
                .border_color(t.border_hairline)
        })
        .when(!indented && is_error, |el| {
            el.bg(Rgba { a: 0.08, ..t.accent_danger })
                .border_l_2()
                .border_color(t.accent_danger)
        })
        .when(expandable, |el| {
            el.cursor_pointer()
                .hover(|s| s.bg(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.04 }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        if let Some(TranscriptBlock::ToolCard { expanded, .. }) =
                            this.current_thread_mut().blocks.get_mut(idx)
                        {
                            *expanded = !*expanded;
                            cx.notify();
                        }
                    }),
                )
        })
        .child(header_row);

    if let Some(shot_path) = screenshot_path {
        let click_path = shot_path.clone();
        let shot_label = shot_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Screenshot")
            .to_string();
        let click_label = shot_label.clone();
        row_wrap = row_wrap.child(
            h_flex()
                .pl(px(14.0))
                .py(px(2.0))
                .gap(px(8.0))
                .items_center()
                .child(
                    div()
                        .rounded(px(5.0))
                        .overflow_hidden()
                        .border_1()
                        .border_color(t.border_hairline)
                        .bg(t.bg_void)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.open_media_lightbox(
                                    click_path.clone(),
                                    click_label.clone(),
                                    0,
                                );
                                cx.notify();
                            }),
                        )
                        .child(
                            gpui::img(shot_path)
                                .w(px(180.0))
                                .h(px(112.0))
                                .object_fit(gpui::ObjectFit::Contain),
                        ),
                )
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_secondary)
                                .child(shot_label),
                        )
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(t.text_muted)
                                .child("Click thumbnail to zoom"),
                        ),
                ),
        );
    }

    if is_error && !expanded && !summary.trim().is_empty() {
        row_wrap = row_wrap.child(
            div()
                .pl(px(14.0))
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(10.5))
                .text_color(t.accent_danger)
                .child(format!("⎿ {}", summary.trim())),
        );
    }

    if let Some(diff) = diff_text.as_deref().filter(|d| !expanded && !d.trim().is_empty()) {
        let mut preview = v_flex()
            .ml(px(12.0))
            .pl(px(6.0))
            .py(px(2.0))
            .w_full()
            .min_w_0()
            .rounded(px(4.0))
            .bg(t.bg_void)
            .border_l_2()
            .border_color(Rgba { a: 0.5, ..t.accent_emerald })
            .gap(px(0.5));
        let lines: Vec<&str> = diff.lines().collect();
        for ln in lines.iter().take(14) {
            let line_col = if ln.starts_with('+') && !ln.starts_with("+++") {
                t.accent_emerald
            } else if ln.starts_with('-') && !ln.starts_with("---") {
                t.accent_danger
            } else if ln.starts_with("@@") {
                t.accent_secondary
            } else {
                t.text_muted
            };
            preview = preview.child(
                div()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .font_family(mono_font.clone())
                    .text_size(px(10.0))
                    .line_height(px(13.5))
                    .text_color(line_col)
                    .child((*ln).to_string()),
            );
        }
        if lines.len() > 14 {
            preview = preview.child(
                div()
                    .text_size(px(9.5))
                    .text_color(t.text_muted)
                    .child(format!("… {} more lines (click to expand)", lines.len() - 14)),
            );
        }
        row_wrap = row_wrap.child(preview);
    }

    if expanded && !diff_source.trim().is_empty() {
        let copy_out = diff_source.to_string();
        let mut out_box = v_flex()
            .id(gpui::ElementId::Name(format!("tool-out-{idx}").into()))
            .mt(px(2.0))
            .ml(px(12.0))
            .p(px(7.0))
            .w_full()
            .min_w_0()
            .max_h(px(220.0))
            .overflow_y_scroll()
            .rounded(px(5.0))
            .bg(t.bg_void)
            .border_1()
            .border_color(t.border_hairline)
            .gap(px(1.5))
            .child(
                h_flex()
                    .w_full()
                    .justify_end()
                    .pb(px(2.0))
                    .child(
                        h_flex()
                            .px(px(6.0))
                            .py(px(1.5))
                            .gap(px(4.0))
                            .rounded(px(4.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .hover(|s| s.text_color(palette.primary))
                            .text_size(px(9.5))
                            .text_color(t.text_muted)
                            .items_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        copy_out.clone(),
                                    ));
                                    this.ai_done_toast = Some((
                                        "Copied tool output".to_string(),
                                        std::time::Instant::now(),
                                    ));
                                    cx.notify();
                                }),
                            )
                            .child(
                                svg()
                                    .path("fluxicon/copy.svg")
                                    .size(px(10.0))
                                    .text_color(t.text_muted),
                            )
                            .child(i18n::tr("Copy")),
                    ),
            );
        for ln in diff_source.lines().take(160) {
            let line_col = if ln.starts_with('+') && !ln.starts_with("+++") {
                t.accent_emerald
            } else if ln.starts_with('-') && !ln.starts_with("---") {
                t.accent_danger
            } else if ln.starts_with("@@") {
                t.accent_secondary
            } else {
                t.text_secondary
            };
            out_box = out_box.child(
                div()
                    .w_full()
                    .min_w_0()
                    .font_family(mono_font.clone())
                    .text_size(px(10.5))
                    .line_height(px(14.5))
                    .text_color(line_col)
                    .child(if ln.is_empty() { " ".to_string() } else { ln.to_string() }),
            );
        }
        row_wrap = row_wrap.child(out_box);
    }

    row_wrap
}

pub fn render_transcript_body(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    ws.chat_selection.begin_frame();
    let mut region_seq = 0usize;

    let mut feed = v_flex()
        .w_full()
        .p(px(12.0))
        .pb(px(40.0))
        .gap(px(9.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &gpui::MouseDownEvent, _win, cx| {
                if this.chat_selection.on_mouse_down(ev.position, ev.modifiers.shift) {
                    cx.notify();
                }
            }),
        )
        .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _win, cx| {
            if this.chat_selection.dragging {
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.chat_selection.on_mouse_up();
                    cx.notify();
                    return;
                }
                if this.chat_selection.on_mouse_move(ev.position) {
                    cx.notify();
                }
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                if this.chat_selection.on_mouse_up() {
                    cx.notify();
                }
            }),
        );

    if ws.chat_selection.has_selection() {
        feed = feed.child(
            h_flex()
                .w_full()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(5.0))
                .bg(Rgba { a: 0.14, ..palette.primary })
                .border_1()
                .border_color(Rgba { a: 0.45, ..palette.primary })
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .child("Chat text selected · Ctrl+C to copy · Esc to clear"),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .bg(palette.primary)
                                .cursor_pointer()
                                .text_size(px(10.0))
                                .text_color(t.bg_void)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        if let Some(txt) = this.chat_selection.selected_text() {
                                            cx.write_to_clipboard(ClipboardItem::new_string(txt));
                                            this.ai_done_toast = Some((
                                                "Copied chat selection".to_string(),
                                                std::time::Instant::now(),
                                            ));
                                        }
                                        this.chat_selection.clear();
                                        cx.notify();
                                    }),
                                )
                                .child("Copy"),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.5))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .hover(|s| s.text_color(t.text_primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.chat_selection.clear();
                                        cx.notify();
                                    }),
                                )
                                .child("Clear"),
                        ),
                ),
        );
    }

    let cur_thread = ws.current_thread();
    let live_thinking = if ws.current_run().mascot_agent_running && ws.current_run().ai_active_tool_hint != "Finishing CLI..." {
        cur_thread.blocks.iter().enumerate().rev()
            .take_while(|(_, b)| !matches!(b, TranscriptBlock::UserBubble { .. }))
            .find_map(|(i, b)| matches!(b, TranscriptBlock::Thinking { is_complete: false, .. }).then_some(i))
    } else { None };
    if cur_thread.blocks.is_empty() {
        if ws.mode == WorkspaceMode::Chat {
            feed = feed.child(
                v_flex()
                    .w_full()
                    .min_h(px(280.0))
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .pb(px(4.0))
                            .text_size(px(18.0))
                            .text_color(t.text_primary)
                            .child(i18n::tr("What would you like to talk about?")),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_muted)
                            .child(i18n::tr("— Questions and advice are answered in the conversation")),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_muted)
                            .child(i18n::tr("— Ask for something to see, and it is written as one file in Documents and shown on the right")),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_muted)
                            .child(i18n::tr("— Drop a file here to have it read and edited")),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_muted)
                            .child(i18n::tr("— To work on code, use Editor or Fleet in a project")),
                    ),
            );
        } else {
            feed = feed.child(
                v_flex()
                    .w_full()
                    .min_h(px(260.0))
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(t.text_secondary)
                            .child(format!(
                                "Ask {} about {}",
                                provider_short_label(&cur_thread.provider),
                                ws.project_name
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(i18n::tr("Try /status, /review, /run <cmd>, /todo <task>, or ask your connected AI agent")),
                    ),
            );
        }
    } else {
        let mut idx = 0usize;
        while idx < cur_thread.blocks.len() {
            match &cur_thread.blocks[idx] {
                TranscriptBlock::UserBubble { text, checkpoint_id, .. } => {
                    let cp_opt = checkpoint_id.clone();
                    let find_q = ws.chat_find_query.trim().to_ascii_lowercase();
                    let find_hit = ws.chat_find_open && !find_q.is_empty() && text.to_ascii_lowercase().contains(&find_q);
                    let user_sz = ws.settings.chat_user_font_size.clamp(9.0, 28.0);
                    let foldable = crate::workspace_ui_helpers::user_prompt_is_foldable(text);
                    let is_expanded = !foldable || ws.expanded_user_bubbles.contains(&idx);
                    let (shown_text, total_lines) = if is_expanded {
                        (text.clone(), text.lines().count().max(1))
                    } else {
                        crate::workspace_ui_helpers::user_prompt_preview(text)
                    };
                    let copy_user_txt = text.clone();
                    let reg_id = region_seq;
                    region_seq += 1;
                    let reg_bounds = ws.chat_selection.register_region(reg_id, text.clone());
                    ws.chat_selection
                        .register_user_prompt(idx, text.clone(), reg_bounds.clone());
                    let is_sel = ws.chat_selection.is_region_selected(reg_id);

                    let bubble_inner = h_flex()
                        .w_full()
                        .min_w_0()
                        .rounded(px(6.0))
                        .overflow_hidden()
                        .bg(if is_sel {
                            Rgba { a: 0.20, ..palette.primary }
                        } else {
                            t.bg_elevated
                        })
                        .border_1()
                        .border_color(if find_hit {
                            t.accent_secondary
                        } else if is_sel {
                            Rgba { a: 0.55, ..palette.primary }
                        } else {
                            t.border_hairline
                        })
                        .child(
                            div()
                                .w(px(2.5))
                                .flex_shrink_0()
                                .bg(Rgba { a: 0.65, ..palette.primary }),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .px(px(11.0))
                                .py(px(8.0))
                                .gap(px(5.0))
                                .when(find_hit, |el| {
                                    el.child(
                                        div()
                                            .text_size(px(9.5))
                                            .text_color(t.accent_secondary)
                                            .child(format!("★ Match: \"{}\"", ws.chat_find_query.trim())),
                                    )
                                })
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .cursor_text()
                                        .text_size(px(user_sz))
                                        .line_height(px(user_sz * 1.50))
                                        .text_color(t.text_primary)
                                        .child(shown_text),
                                )
                                .child(
                                    h_flex()
                                        .w_full()
                                        .justify_between()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(if foldable {
                                            div()
                                                .px(px(6.0))
                                                .py(px(1.5))
                                                .rounded(px(4.0))
                                                .cursor_pointer()
                                                .hover(|s| s.bg(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.05 }).text_color(t.text_primary))
                                                .text_size(px(10.0))
                                                .text_color(t.text_muted)
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _ev, _win, cx| {
                                                        cx.stop_propagation();
                                                        if !this.expanded_user_bubbles.remove(&idx) {
                                                            this.expanded_user_bubbles.insert(idx);
                                                        }
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(if is_expanded {
                                                    "Show less ▴".to_string()
                                                } else {
                                                    format!("Show all {total_lines} lines ▾")
                                                })
                                                .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        })
                                        .child(
                                            h_flex()
                                                .gap(px(5.0))
                                                .items_center()
                                                .when_some(cp_opt, |el, cp_id| {
                                                    el.child(
                                                        div()
                                                            .px(px(6.0))
                                                            .py(px(1.5))
                                                            .rounded(px(4.0))
                                                            .bg(t.bg_panel)
                                                            .border_1()
                                                            .border_color(t.border_hairline)
                                                            .cursor_pointer()
                                                            .hover(|s| s.border_color(palette.primary))
                                                            .text_size(px(9.5))
                                                            .text_color(t.text_secondary)
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(move |this, _ev, _win, cx| {
                                                                    cx.stop_propagation();
                                                                    this.rewind_to_checkpoint(&cp_id);
                                                                    cx.notify();
                                                                }),
                                                            )
                                                            .child("↺ Rewind"),
                                                    )
                                                })
                                                .child(
                                                    h_flex()
                                                        .px(px(6.0))
                                                        .py(px(1.5))
                                                        .gap(px(3.5))
                                                        .rounded(px(4.0))
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.06 }).text_color(t.text_primary))
                                                        .text_size(px(9.5))
                                                        .text_color(t.text_muted)
                                                        .items_center()
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(move |this, _ev, _win, cx| {
                                                                cx.stop_propagation();
                                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                                    copy_user_txt.clone(),
                                                                ));
                                                                this.ai_done_toast = Some((
                                                                    "Copied user message".to_string(),
                                                                    std::time::Instant::now(),
                                                                ));
                                                                cx.notify();
                                                            }),
                                                        )
                                                        .child(
                                                            svg()
                                                                .path("fluxicon/copy.svg")
                                                                .size(px(10.0))
                                                                .text_color(t.text_muted),
                                                        )
                                                        .child(i18n::tr("Copy")),
                                                ),
                                        ),
                                ),
                        );

                    feed = feed.child(crate::workspace_ui_helpers::RecordedBounds::new(
                        bubble_inner,
                        reg_bounds,
                    ));
                }
                TranscriptBlock::Thinking {
                    text,
                    collapsed,
                    is_complete,
                    duration_ms,
                    ..
                } => {
                    let (_, anim_verb, anim_col) =
                        agent_thinking_animation(&cur_thread.provider, ws.ai_thinking_tick, t);
                    let dur = duration_ms
                        .map(|ms| format!(" for {:.1}s", (ms as f64 / 1000.0).max(0.1)))
                        .unwrap_or_default();
                    let closed = *is_complete || live_thinking != Some(idx);
                    let is_complete = &closed;
                    let header = if *is_complete {
                        format!("Thought{dur}")
                    } else {
                        format!("{anim_verb}…")
                    };

                    if *collapsed {
                        feed = feed.child(
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .px(px(6.0))
                                .py(px(3.0))
                                .gap(px(6.0))
                                .items_center()
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.03 }))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        if let Some(TranscriptBlock::Thinking { collapsed, .. }) =
                                            this.current_thread_mut().blocks.get_mut(idx)
                                        {
                                            *collapsed = !*collapsed;
                                            cx.notify();
                                        }
                                    }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .flex_shrink_0()
                                        .child("▸"),
                                )
                                .child(render_agent_thinking_vector(
                                    &cur_thread.provider,
                                    ws.ai_thinking_tick,
                                    true,
                                    t.text_muted,
                                ))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(header),
                                ),
                        );
                    } else {
                        let copy_think = text.clone();
                        let mut inner = v_flex()
                            .flex_1()
                            .min_w_0()
                            .px(px(8.0))
                            .py(px(5.0))
                            .gap(px(4.0))
                            .child(
                                h_flex()
                                    .w_full()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        h_flex()
                                            .gap(px(6.0))
                                            .items_center()
                                            .child(render_agent_thinking_vector(
                                                &cur_thread.provider,
                                                ws.ai_thinking_tick,
                                                *is_complete,
                                                anim_col,
                                            ))
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(if *is_complete {
                                                        t.text_secondary
                                                    } else {
                                                        anim_col
                                                    })
                                                    .child(header),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(t.text_muted)
                                                    .child(if *collapsed { "▸" } else { "▾" }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .px(px(5.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(t.bg_popover))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |_this, _ev, _win, cx| {
                                                    cx.stop_propagation();
                                                    cx.write_to_clipboard(
                                                        gpui::ClipboardItem::new_string(
                                                            copy_think.clone(),
                                                        ),
                                                    );
                                                }),
                                            )
                                            .child(
                                                svg()
                                                    .path("fluxicon/copy.svg")
                                                    .size(px(11.5))
                                                    .text_color(t.text_muted),
                                            ),
                                    ),
                            );
                        if !*collapsed && !text.trim().is_empty() {
                            inner = inner.child(
                                div()
                                    .id(gpui::ElementId::Name(format!("think-body-{idx}").into()))
                                    .mt(px(2.0))
                                    .pt(px(4.0))
                                    .max_h(px(220.0))
                                    .overflow_y_scroll()
                                    .border_t_1()
                                    .border_color(t.border_hairline)
                                    .text_size(px(11.0))
                                    .line_height(px(16.5))
                                    .italic()
                                    .text_color(t.text_muted)
                                    .child(text.clone()),
                            );
                        }
                        feed = feed.child(
                            div()
                                .flex()
                                .flex_row()
                                .w_full()
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_hairline)
                                .overflow_hidden()
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        if let Some(TranscriptBlock::Thinking { collapsed, .. }) =
                                            this.current_thread_mut().blocks.get_mut(idx)
                                        {
                                            *collapsed = !*collapsed;
                                            cx.notify();
                                        }
                                    }),
                                )
                                .child(div().w(px(2.0)).flex_shrink_0().bg(anim_col))
                                .child(inner),
                        );
                    }
                }
                TranscriptBlock::TodoProgress { items } => {
                    let done = items
                        .iter()
                        .filter(|i| i.status.eq_ignore_ascii_case("completed") || i.status.eq_ignore_ascii_case("done"))
                        .count();
                    let total = items.len().max(1);
                    let pct = (done as f32 / total as f32).clamp(0.0, 1.0);
                    let mut list_col = v_flex()
                        .w_full()
                        .p(px(10.0))
                        .gap(px(5.0))
                        .rounded(px(8.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_hairline)
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text_primary)
                                        .child(format!("Agent Tasks ({done}/{})", items.len())),
                                )
                                .child(
                                    div()
                                        .w(px(72.0))
                                        .h(px(4.0))
                                        .rounded(px(2.0))
                                        .bg(t.bg_panel)
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(px(72.0 * pct))
                                                .bg(t.accent_emerald),
                                        ),
                                ),
                        );
                    for it in items.iter().take(16) {
                        let st = it.status.to_ascii_lowercase();
                        let (dot_col, txt_col) = if st == "completed" || st == "done" {
                            (t.accent_emerald, t.text_muted)
                        } else if st == "in_progress" || st == "active" || st == "running" {
                            (palette.primary, t.text_primary)
                        } else {
                            (t.border_subtle, t.text_secondary)
                        };
                        list_col = list_col.child(
                            h_flex()
                                .w_full()
                                .gap(px(7.0))
                                .items_center()
                                .child(div().size(px(7.0)).rounded(px(4.0)).flex_shrink_0().bg(dot_col))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(11.5))
                                        .text_color(txt_col)
                                        .child(it.content.clone()),
                                ),
                        );
                    }
                    feed = feed.child(list_col);
                }
                TranscriptBlock::AssistantMarkdown { text, .. } => {
                    let find_q = ws.chat_find_query.trim().to_ascii_lowercase();
                    let find_hit = ws.chat_find_open && !find_q.is_empty() && text.to_ascii_lowercase().contains(&find_q);
                    let copy_ai_txt = text.clone();
                    let reg_id = region_seq;
                    region_seq += 1;
                    let reg_bounds = ws.chat_selection.register_region(reg_id, text.clone());
                    ws.chat_selection
                        .register_user_prompt(idx, text.clone(), reg_bounds.clone());
                    let is_sel = ws.chat_selection.is_region_selected(reg_id);
                    let md = render_rich_assistant_markdown(text, ws, cx);

                    let ai_wrap = v_flex()
                        .w_full()
                        .min_w_0()
                        .rounded(px(6.0))
                        .cursor_text()
                        .when(is_sel, |el| {
                            el.bg(Rgba { a: 0.16, ..palette.primary })
                                .border_1()
                                .border_color(Rgba { a: 0.45, ..palette.primary })
                                .p(px(4.0))
                        })
                        .when(!is_sel && find_hit, |el| {
                            el.border_1()
                                .border_color(t.accent_secondary)
                                .p(px(4.0))
                        })
                        .gap(px(3.0))
                        .when(find_hit, |el| {
                            el.child(
                                div()
                                    .px(px(6.0))
                                    .text_size(px(9.5))
                                    .text_color(t.accent_secondary)
                                    .child(format!("★ Match: \"{}\"", ws.chat_find_query.trim())),
                            )
                        })
                        .child(md)
                        .when(!text.trim().is_empty(), |el| {
                            el.child(
                                h_flex()
                                    .w_full()
                                    .px(px(4.0))
                                    .pt(px(1.0))
                                    .justify_end()
                                    .child(
                                        h_flex()
                                            .px(px(6.0))
                                            .py(px(1.5))
                                            .gap(px(3.5))
                                            .rounded(px(4.0))
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.06 })
                                                    .text_color(t.text_primary)
                                            })
                                            .text_size(px(9.5))
                                            .text_color(t.text_muted)
                                            .items_center()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, _win, cx| {
                                                    cx.stop_propagation();
                                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                                        copy_ai_txt.clone(),
                                                    ));
                                                    this.ai_done_toast = Some((
                                                        "Copied AI response".to_string(),
                                                        std::time::Instant::now(),
                                                    ));
                                                    cx.notify();
                                                }),
                                            )
                                            .child(
                                                svg()
                                                    .path("fluxicon/copy.svg")
                                                    .size(px(10.0))
                                                    .text_color(t.text_muted),
                                            )
                                            .child(i18n::tr("Copy")),
                                    ),
                            )
                        });
                    feed = feed.child(crate::workspace_ui_helpers::RecordedBounds::new(
                        ai_wrap,
                        reg_bounds,
                    ));
                }
                TranscriptBlock::ToolCard { .. } => {
                    let run_start = idx;
                    let mut run_end = idx + 1;
                    while run_end < cur_thread.blocks.len()
                        && matches!(cur_thread.blocks[run_end], TranscriptBlock::ToolCard { .. })
                    {
                        run_end += 1;
                    }
                    let run_len = run_end - run_start;
                    let all_ok = cur_thread.blocks[run_start..run_end].iter().all(|b| {
                        match b {
                            TranscriptBlock::ToolCard { tool_name, completed: true, is_error: false, diff_hunks, .. } => {
                                let name = tool_name.to_ascii_lowercase();
                                !matches!(name.as_str(), "edit" | "write" | "multiedit" | "edit_file" | "write_file" | "apply_patch" | "apply_edits" | "file_change")
                                    && diff_hunks.is_none()
                            }
                            _ => false,
                        }
                    });

                    if run_len >= 2 && all_ok {
                        let group_key = match &cur_thread.blocks[run_start] {
                            TranscriptBlock::ToolCard { call_id, .. }
                                if !call_id.trim().is_empty() =>
                            {
                                call_id.clone()
                            }
                            _ => format!("tg-{run_start}"),
                        };
                        let is_group_expanded = ws.expanded_tool_groups.contains(&group_key);
                        let summary_label =
                            format_tool_group_summary(&cur_thread.blocks[run_start..run_end]);
                        let toggle_key = group_key;
                        let mut group_card = v_flex()
                            .w_full()
                            .min_w_0()
                            .gap(px(1.5))
                            .child(
                                h_flex()
                                    .w_full()
                                    .min_w_0()
                                    .px(px(6.0))
                                    .py(px(2.5))
                                    .gap(px(5.5))
                                    .rounded(px(4.0))
                                    .items_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.04 }))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            if !this.expanded_tool_groups.remove(&toggle_key) {
                                                this.expanded_tool_groups
                                                    .insert(toggle_key.clone());
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .size(px(5.5))
                                            .rounded(px(3.0))
                                            .flex_shrink_0()
                                            .bg(t.accent_emerald),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .child(summary_label),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(t.text_muted)
                                            .flex_shrink_0()
                                            .child(if is_group_expanded { "▾" } else { "▸" }),
                                    ),
                            );
                        if is_group_expanded {
                            for sub_idx in run_start..run_end {
                                if let TranscriptBlock::ToolCard {
                                    tool_name,
                                    title,
                                    target_path,
                                    completed,
                                    is_error,
                                    summary,
                                    full_output,
                                    diff_hunks,
                                    expanded,
                                    ..
                                } = &cur_thread.blocks[sub_idx]
                                {
                                    group_card = group_card.child(render_compact_tool_row(
                                        sub_idx,
                                        tool_name,
                                        title,
                                        target_path.as_ref(),
                                        *completed,
                                        *is_error,
                                        summary,
                                        full_output,
                                        diff_hunks.as_deref(),
                                        *expanded,
                                        true,
                                        ws,
                                        cx,
                                    ));
                                }
                            }
                        }
                        feed = feed.child(group_card);
                    } else {
                        for sub_idx in run_start..run_end {
                            if let TranscriptBlock::ToolCard {
                                tool_name,
                                title,
                                target_path,
                                completed,
                                is_error,
                                summary,
                                full_output,
                                diff_hunks,
                                expanded,
                                ..
                            } = &cur_thread.blocks[sub_idx]
                            {
                                feed = feed.child(render_compact_tool_row(
                                    sub_idx,
                                    tool_name,
                                    title,
                                    target_path.as_ref(),
                                    *completed,
                                    *is_error,
                                    summary,
                                    full_output,
                                    diff_hunks.as_deref(),
                                    *expanded,
                                    false,
                                    ws,
                                    cx,
                                ));
                            }
                        }
                    }
                    idx = run_end;
                    continue;
                }
                TranscriptBlock::PermissionRequest {
                    tool_name,
                    command_or_path,
                    resolved,
                    ..
                } => {
                    feed = feed.child(
                        v_flex()
                            .w_full()
                            .p(px(10.0))
                            .rounded(px(6.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.accent_secondary)
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(t.accent_secondary)
                                    .child(format!("Permission Required: {tool_name}")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_primary)
                                    .child(command_or_path.clone()),
                            )
                            .child(match resolved {
                                Some(true) => div()
                                    .text_size(px(11.5))
                                    .text_color(t.accent_emerald)
                                    .child(i18n::tr("Approved")),
                                Some(false) => div()
                                    .text_size(px(11.5))
                                    .text_color(t.accent_danger)
                                    .child(i18n::tr("Denied")),
                                None => h_flex()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .h(px(28.0))
                                            .px(px(12.0))
                                            .rounded(px(5.0))
                                            .bg(t.accent_emerald)
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.5))
                                            .text_color(t.bg_void)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, _win, cx| {
                                                    if let Some(TranscriptBlock::PermissionRequest {
                                                        resolved,
                                                        ..
                                                    }) = this.current_thread_mut().blocks.get_mut(idx)
                                                    {
                                                        *resolved = Some(true);
                                                        cx.notify();
                                                    }
                                                }),
                                            )
                                            .child(i18n::tr("Approve")),
                                    )
                                    .child(
                                        div()
                                            .h(px(28.0))
                                            .px(px(12.0))
                                            .rounded(px(5.0))
                                            .bg(t.accent_danger)
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.5))
                                            .text_color(t.text_on_accent)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _ev, _win, cx| {
                                                    if let Some(TranscriptBlock::PermissionRequest {
                                                        resolved,
                                                        ..
                                                    }) = this.current_thread_mut().blocks.get_mut(idx)
                                                    {
                                                        *resolved = Some(false);
                                                        cx.notify();
                                                    }
                                                }),
                                            )
                                            .child(i18n::tr("Deny")),
                                    ),
                            }),
                    );
                }
                TranscriptBlock::CompactDivider {
                    before_tokens,
                    after_tokens,
                } => {
                    feed = feed.child(
                        h_flex()
                            .w_full()
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .bg(palette.subtle_bg)
                            .border_1()
                            .border_color(palette.primary)
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(palette.primary)
                                    .child(i18n::tr("Context Compacted")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child(format!("{before_tokens} -> {after_tokens} tok")),
                            ),
                    );
                }
            }
            idx += 1;
        }
    }

    if ws.current_run().mascot_agent_running && live_thinking.is_none() {
        let (_, anim_verb, anim_col) =
            agent_thinking_animation(&cur_thread.provider, ws.ai_thinking_tick, t);
        let elapsed_s = ws.current_run()
            .ai_turn_started_at
            .map(|st| st.elapsed().as_secs_f32())
            .unwrap_or(0.0);
        let prov_name = provider_short_label(&cur_thread.provider);
        let phase_label = if ws.current_run().ai_active_tool_hint.trim().is_empty() {
            format!("{prov_name} · {anim_verb}…")
        } else {
            format!("{prov_name} · {}", ws.current_run().ai_active_tool_hint.trim())
        };
        feed = feed.child(
            div()
                .flex()
                .flex_row()
                .w_full()
                .rounded(px(7.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_hairline)
                .overflow_hidden()
                .child(div().w(px(2.5)).flex_shrink_0().bg(anim_col))
                .child(
                    h_flex()
                        .flex_1()
                        .px(px(10.0))
                        .py(px(8.0))
                        .justify_between()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(render_agent_thinking_vector(
                                    &cur_thread.provider,
                                    ws.ai_thinking_tick,
                                    false,
                                    anim_col,
                                ))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(t.text_primary)
                                        .child(phase_label),
                                ),
                        )
                        .child(
                            div()
                                .font_family(crate::resolved_mono_font(&ws.settings.editor_font_family))
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(format!("{elapsed_s:.1}s")),
                        ),
                ),
        );
    }

    let auto_follow_paused = !ws.transcript_auto_follow;
    let pinned_prompt = if ws.settings.pin_prompt_enabled {
        ws.chat_selection.pinned_prompt_above_fold()
    } else {
        None
    };
    let scroll_vp_bounds = ws.chat_selection.scroll_container_bounds.clone();
    let mut container = v_flex()
        .relative()
        .flex_1()
        .w_full()
        .min_h_0()
        .overflow_hidden();
    if let Some((_, pin_txt)) = pinned_prompt {
        let single: String = pin_txt
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(120)
            .collect();
        container = container.child(
            h_flex()
                .w_full()
                .px(px(12.0))
                .py(px(5.0))
                .gap(px(6.0))
                .items_center()
                .bg(t.bg_elevated)
                .border_b_1()
                .border_color(t.border_hairline)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_popover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.transcript_auto_follow = false;
                        this.transcript_scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(palette.primary)
                        .child("📌"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .child(single),
                ),
        );
    }
    container
        .child(
            crate::workspace_ui_helpers::RecordedBounds::new(
                div()
                    .id("ai-transcript-scroll")
                    .size_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&ws.transcript_scroll_handle)
                    .on_scroll_wheel(cx.listener(|this, ev: &gpui::ScrollWheelEvent, _win, cx| {
                        let dy: f32 = match ev.delta {
                            gpui::ScrollDelta::Lines(p) => p.y,
                            gpui::ScrollDelta::Pixels(p) => p.y.into(),
                        };
                        if dy > 0.05 {
                            // User scrolled upward to read earlier messages: pause sticky auto-follow!
                            if this.transcript_auto_follow {
                                this.transcript_auto_follow = false;
                                cx.notify();
                            }
                        } else if dy < -0.05 {
                            // Check if user scrolled back down near the bottom to re-engage sticky follow
                            let max_y: f32 = this.transcript_scroll_handle.max_offset().height.into();
                            let cur_y: f32 = this.transcript_scroll_handle.offset().y.into();
                            if max_y <= 1.0 || (-cur_y) + 48.0 >= max_y {
                                if !this.transcript_auto_follow {
                                    this.transcript_auto_follow = true;
                                    cx.notify();
                                }
                            }
                        }
                    }))
                    .child(
                        v_flex()
                            .w_full()
                            .when(ws.can_undo_checkpoint_rewind || !ws.checkpoint_toast.is_empty(), |el| {
                            el.child(
                                h_flex()
                                    .w_full()
                                    .mb(px(6.0))
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .justify_between()
                                    .items_center()
                                    .rounded(px(6.0))
                                    .bg(t.bg_panel)
                                    .border_1()
                                    .border_color(t.accent_secondary)
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.accent_secondary)
                                            .child(ws.checkpoint_toast.clone()),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(px(5.0))
                                            .when(ws.can_undo_checkpoint_rewind, |el2| {
                                                el2.child(
                                                    div()
                                                        .px(px(7.0))
                                                        .py(px(2.0))
                                                        .rounded(px(4.0))
                                                        .bg(t.accent_secondary)
                                                        .cursor_pointer()
                                                        .text_size(px(10.0))
                                                        .text_color(t.bg_void)
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(|this, _ev, _win, cx| {
                                                                this.undo_last_checkpoint_rewind();
                                                                cx.notify();
                                                            }),
                                                        )
                                                        .child("↷ Undo Rewind"),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .px(px(5.0))
                                                    .cursor_pointer()
                                                    .text_size(px(10.5))
                                                    .text_color(t.text_muted)
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|this, _ev, _win, cx| {
                                                            this.checkpoint_toast.clear();
                                                            cx.notify();
                                                        }),
                                                    )
                                                    .child("×"),
                                            ),
                                    ),
                            )
                        })
                            .child(feed),
                    ),
                scroll_vp_bounds,
            ),
        )
        .child(
            h_flex()
                .absolute()
                .right(px(10.0))
                .bottom(px(10.0))
                .gap(px(4.0))
                .occlude()
                .child(
                    div()
                        .h(px(24.0))
                        .px(px(if auto_follow_paused && ws.current_run().mascot_agent_running { 8.0 } else { 0.0 }))
                        .min_w(px(24.0))
                        .rounded(px(12.0))
                        .bg(if auto_follow_paused && ws.current_run().mascot_agent_running {
                            palette.primary
                        } else {
                            t.bg_popover
                        })
                        .border_1()
                        .border_color(if auto_follow_paused {
                            palette.primary
                        } else {
                            t.border_subtle
                        })
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(4.0))
                        .text_size(px(10.5))
                        .text_color(if auto_follow_paused && ws.current_run().mascot_agent_running {
                            t.text_on_accent
                        } else {
                            t.text_secondary
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.transcript_auto_follow = true;
                                this.transcript_scroll_handle.scroll_to_bottom();
                                cx.notify();
                            }),
                        )
                        .child(if auto_follow_paused && ws.current_run().mascot_agent_running {
                            "↓ Follow"
                        } else {
                            "↓"
                        }),
                )
                .child(
                    div()
                        .size(px(24.0))
                        .rounded(px(12.0))
                        .bg(t.bg_popover)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.transcript_auto_follow = false;
                                this.transcript_scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
                                cx.notify();
                            }),
                        )
                        .child("↑"),
                ),
        )
}

pub fn render_composer_box(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let focused = ws.input_target == InputTarget::AiComposer;

    let mut chips = h_flex().w_full().gap(px(5.0)).items_center().flex_wrap();
    chips = chips
        .child(
            div()
                .h(px(26.0))
                .px(px(8.0))
                .rounded(px(5.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_popover))
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_secondary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        if let Some(p) = this.active_open_path().cloned() {
                            let lbl = p
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("file")
                                .to_string();
                            this.current_thread_mut().attach_context(ContextAttachment {
                                label: lbl,
                                kind: ContextAttachmentKind::File(p, None),
                            });
                        } else {
                            this.current_thread_mut().attach_context(ContextAttachment {
                                label: "git-diff".to_string(),
                                kind: ContextAttachmentKind::GitDiff,
                            });
                        }
                        cx.notify();
                    }),
                )
                .child(i18n::tr("+ context")),
        )
        .child(
            // Quick [@] Mention trigger button
            div()
                .h(px(26.0))
                .px(px(7.0))
                .rounded(px(5.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_popover).text_color(t.text_primary))
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_secondary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::AiComposer;
                        let draft = &mut this.current_thread_mut().draft_input;
                        if !draft.ends_with('@') {
                            if !draft.is_empty() && !draft.ends_with(' ') {
                                draft.push(' ');
                            }
                            draft.push('@');
                        }
                        cx.notify();
                    }),
                )
                .child("@"),
        )
        .child(
            // Quick [/] Slash Command trigger button (synced per active AI agent!)
            div()
                .h(px(26.0))
                .px(px(7.0))
                .rounded(px(5.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_popover).text_color(t.text_primary))
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(t.text_secondary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::AiComposer;
                        let draft = &mut this.current_thread_mut().draft_input;
                        if draft.trim().is_empty() || !draft.starts_with('/') {
                            *draft = "/".to_string();
                        }
                        cx.notify();
                    }),
                )
                .child("/"),
        )
        .child(
            // Quick [+ Image] trigger button (also supports Ctrl+V clipboard image paste!)
            div()
                .h(px(26.0))
                .px(px(8.0))
                .rounded(px(5.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_popover).text_color(t.text_primary))
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(11.5))
                .text_color(t.text_secondary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.attach_image_dialog_to_ai(cx);
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("fluxicon/image.svg")
                        .size(px(12.0))
                        .text_color(t.text_muted),
                )
                .child(i18n::tr("Image")),
        );

    let cur_thread = ws.current_thread();
    for (i, att) in cur_thread.attachments.iter().enumerate().take(6) {
        let is_img = matches!(att.kind, ContextAttachmentKind::Image(_));
        let chip_txt = if is_img {
            format!("IMG · {} ×", att.label)
        } else {
            format!("@{} ×", att.label)
        };
        chips = chips.child(
            div()
                .h(px(26.0))
                .px(px(8.0))
                .rounded(px(5.0))
                .bg(palette.subtle_bg)
                .border_1()
                .border_color(if is_img { t.accent_emerald } else { palette.primary })
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(5.0))
                .text_size(px(11.0))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        let th = this.current_thread_mut();
                        if i < th.attachments.len() {
                            th.attachments.remove(i);
                            cx.notify();
                        }
                    }),
                )
                .child(chip_txt),
        );
    }

    let voice_label = match ws.voice_pack {
        agent_panel::sound::VoicePack::Muted => "Muted",
        agent_panel::sound::VoicePack::NakrothExecutioner => "Voice: EN",
        agent_panel::sound::VoicePack::NakrothDimensionBreakerJp => "Voice: JP",
    };

    let right_ctx_label = if ws.mode == WorkspaceMode::Chat {
        "Chat".to_string()
    } else {
        format!("{}  ⎇ {}", ws.project_name, ws.git_branch)
    };

    // Detect active `/` slash command or `@` context mention in composer draft!
    let draft_now = cur_thread.draft_input.clone();
    let slash_query: Option<String> = if draft_now.starts_with('/') && !draft_now.contains(' ') {
        Some(draft_now[1..].to_ascii_lowercase())
    } else {
        None
    };
    let mention_query: Option<String> = if slash_query.is_none() {
        let last_tok = draft_now.rsplit(|c: char| c.is_whitespace()).next().unwrap_or("");
        if let Some(rest) = last_tok.strip_prefix('@') {
            Some(rest.to_ascii_lowercase())
        } else {
            None
        }
    } else {
        None
    };

    let mut inline_suggestions: Option<Div> = None;

    if let Some(sq) = slash_query {
        let all_cmds = ws.collect_slash_commands_for_active();
        let filtered: Vec<_> = all_cmds
            .into_iter()
            .filter(|(cmd, desc, _)| {
                sq.is_empty()
                    || cmd.to_ascii_lowercase().contains(&sq)
                    || desc.to_ascii_lowercase().contains(&sq)
            })
            .take(60)
            .collect();
        let total_cmds = filtered.len();

        if !filtered.is_empty() {
            let sel_idx = ws.composer_suggest_selected.min(filtered.len() - 1);
            let list_h = ((total_cmds as f32) * 32.0 + 10.0).min(230.0);
            let mut scroll_list = v_flex()
                .id("composer-slash-popup")
                .w_full()
                .h(px(list_h))
                .min_h_0()
                .p(px(5.0))
                .gap(px(2.0))
                .overflow_y_scroll()
                .track_scroll(&ws.composer_suggest_scroll_handle);
            for (r_idx, (cmd, desc, auto_send)) in filtered.into_iter().enumerate() {
                let cmd_c = cmd.clone();
                let is_sel = r_idx == sel_idx;
                scroll_list = scroll_list.child(
                    h_flex()
                        .w_full()
                        .h(px(30.0))
                        .flex_shrink_0()
                        .px(px(8.0))
                        .gap(px(10.0))
                        .rounded(px(5.0))
                        .bg(if is_sel { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_popover } })
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.current_thread_mut().draft_input = cmd_c.clone();
                                this.composer_suggest_selected = 0;
                                this.composer_suggest_scroll_handle.scroll_to_item(0);
                                this.input_target = InputTarget::AiComposer;
                                if auto_send {
                                    this.send_ai_prompt(cx);
                                }
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(if is_sel { palette.primary } else { t.text_primary })
                                .whitespace_nowrap()
                                .child(cmd),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(desc),
                        ),
                );
            }
            let box_el = v_flex()
                .w_full()
                .mb(px(6.0))
                .rounded(px(8.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(t.border_subtle)
                .overflow_hidden()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_ev, _win, cx| cx.stop_propagation())
                .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                .child(scroll_list)
                .child(
                    h_flex()
                        .w_full()
                        .h(px(26.0))
                        .px(px(10.0))
                        .items_center()
                        .border_t_1()
                        .border_color(t.border_hairline)
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(format!(
                            "{total_cmds} commands · Scroll / ↑ ↓ to choose · Enter / Tab to insert · esc"
                        )),
                );
            inline_suggestions = Some(div().w_full().child(box_el));
        }
    } else if let Some(mq) = mention_query {
        let filtered = ws.collect_mention_items_for_active(&mq);
        let total_mentions = filtered.len();

        if !filtered.is_empty() {
            let sel_idx = ws.composer_suggest_selected.min(filtered.len() - 1);
            let list_h = ((total_mentions as f32) * 32.0 + 10.0).min(230.0);
            let mut scroll_list = v_flex()
                .id("composer-mention-popup")
                .w_full()
                .h(px(list_h))
                .min_h_0()
                .p(px(5.0))
                .gap(px(2.0))
                .overflow_y_scroll()
                .track_scroll(&ws.composer_suggest_scroll_handle);
            for (r_idx, (lbl, sub, kind)) in filtered.into_iter().enumerate() {
                let lbl_c = lbl.clone();
                let kind_c = kind.clone();
                let is_sel = r_idx == sel_idx;
                scroll_list = scroll_list.child(
                    h_flex()
                        .w_full()
                        .h(px(30.0))
                        .flex_shrink_0()
                        .px(px(8.0))
                        .gap(px(10.0))
                        .rounded(px(5.0))
                        .bg(if is_sel { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_popover } })
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                let th = this.current_thread_mut();
                                if let Some(at_pos) = th.draft_input.rfind('@') {
                                    th.draft_input.truncate(at_pos);
                                }
                                th.draft_input.push_str(&format!("@{lbl_c} "));
                                th.attach_context(ContextAttachment {
                                    label: lbl_c.clone(),
                                    kind: kind_c.clone(),
                                });
                                this.composer_suggest_selected = 0;
                                this.composer_suggest_scroll_handle.scroll_to_item(0);
                                this.input_target = InputTarget::AiComposer;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(if is_sel { palette.primary } else { t.text_primary })
                                .whitespace_nowrap()
                                .child(lbl),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(sub),
                        ),
                );
            }
            let box_el = v_flex()
                .w_full()
                .mb(px(6.0))
                .rounded(px(8.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(t.border_subtle)
                .overflow_hidden()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_ev, _win, cx| cx.stop_propagation())
                .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                .child(scroll_list)
                .child(
                    h_flex()
                        .w_full()
                        .h(px(26.0))
                        .px(px(10.0))
                        .items_center()
                        .border_t_1()
                        .border_color(t.border_hairline)
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(format!(
                            "{total_mentions} items · Scroll / ↑ ↓ to choose · Enter / Tab to insert · esc"
                        )),
                );
            inline_suggestions = Some(div().w_full().child(box_el));
        }
    }

    // 1:1 Nakroth Rounded Composer Card with Prompt Queue, Permission Bar & inline @ / suggestion popover cleanly above it!
    let mut wrapper = v_flex().w_full().p(px(10.0));
    let visible_queue_count = ws.current_run().prompt_queue.iter().filter(|p| p.project_path == ws.project_path).count();
    if visible_queue_count > 0 {
        let mut q_box = v_flex()
            .w_full()
            .mb(px(8.0))
            .p(px(8.0))
            .gap(px(4.0))
            .rounded(px(8.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_subtle)
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(palette.primary)
                            .child(format!("Queued Prompts ({}) — select Run Now to send", visible_queue_count)),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    let root = this.project_path.clone();
                                    this.current_run_mut().prompt_queue.retain(|p| p.project_path != root);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Clear")),
                    ),
            );
        for (qi, qtxt) in ws.current_run().prompt_queue.iter().enumerate() {
            if qtxt.project_path != ws.project_path { continue; }
            let preview: String = format!("{} · {}", if qtxt.in_chat { "Chat" } else { "Editor" }, qtxt.text).chars().take(72).collect();
            q_box = q_box.child(
                h_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(4.0))
                    .gap(px(6.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .items_center()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child(format!("#{}", qi + 1)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .child(preview),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(3.0))
                            .bg(palette.primary)
                            .cursor_pointer()
                            .text_size(px(10.0))
                            .text_color(t.text_on_accent)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.steer_queued_prompt_now(qi, cx);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Run Now")),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(3.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    if qi < this.current_run().prompt_queue.len() {
                                        this.current_run_mut().prompt_queue.remove(qi);
                                    }
                                    cx.notify();
                                }),
                            )
                            .child("✕"),
                    ),
            );
        }
        wrapper = wrapper.child(q_box);
    }
    if ws.current_thread().provider == acp_client::AgentProviderKind::OmpCli {
        if let Some(omp_warn) = ws.omp_junction_banner.clone() {
            wrapper = wrapper.child(
                h_flex()
                    .w_full()
                    .mb(px(6.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .gap(px(8.0))
                    .rounded(px(7.0))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(t.accent_secondary)
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.0))
                            .text_color(t.accent_secondary)
                            .child(omp_warn),
                    )
                    .child(
                        div()
                            .px(px(9.0))
                            .py(px(3.5))
                            .rounded(px(5.0))
                            .bg(palette.primary)
                            .cursor_pointer()
                            .hover(|s| s.bg(t.accent_button_hover))
                            .text_size(px(11.0))
                            .text_color(t.text_on_accent)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    match crate::v113_features::repair_omp_ntfs_junctions() {
                                        Ok(msg) => {
                                            this.omp_junction_banner = None;
                                            this.omp_repair_status = Some(msg.clone());
                                            this.ai_done_toast = Some((msg.clone(), std::time::Instant::now()));
                                            this.settings_status_toast = msg;
                                            if !this.current_run().mascot_agent_running { this.current_run_mut().persistent_protocol_worker = None; }
                                        }
                                        Err(e) => {
                                            this.omp_repair_status = Some(e.clone());
                                            this.ai_done_toast = Some((e.clone(), std::time::Instant::now()));
                                            this.settings_status_toast = e;
                                        }
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Repair OMP Now")),
                    ),
            );
        }
    }
    if let Some(perm) = ws.current_run().pending_permissions.first() {
        let req_id_allow = ws.current_run().approval_id(&perm.request_id);
        let req_id_deny = ws.current_run().approval_id(&perm.request_id);
        let tool_detail: String = perm.tool_input.chars().take(120).collect();
        wrapper = wrapper.child(
            v_flex()
                .w_full()
                .mb(px(8.0))
                .p(px(10.0))
                .gap(px(6.0))
                .rounded(px(8.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(palette.primary)
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(palette.primary)
                                .child(format!("Permission Required · {}", perm.tool_name)),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(format!("{} pending", ws.current_run().pending_permissions.len())),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_family(crate::resolved_mono_font("JetBrains Mono"))
                        .text_color(t.text_secondary)
                        .child(tool_detail),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(12.0))
                                .rounded(px(5.0))
                                .bg(palette.primary)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_on_accent)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.respond_pending_permission(&req_id_allow, true);
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("✓ Allow")),
                        )
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(12.0))
                                .rounded(px(5.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(11.5))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        this.respond_pending_permission(&req_id_deny, false);
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("✕ Deny")),
                        ),
                ),
        );
    }
    if let Some(sug) = inline_suggestions {
        wrapper = wrapper.child(sug);
    }
    // Per-Agent Isolated Sticky Collapsible Live Todo Card (Editor AI & Chat Mode each show their own!)
    let thread_todos = cur_thread.latest_todos();
    if !thread_todos.is_empty() {
        let done_cnt = thread_todos
            .iter()
            .filter(|it| matches!(it.status.to_ascii_lowercase().as_str(), "completed" | "done"))
            .count();
        let active_step = thread_todos
            .iter()
            .find(|it| matches!(it.status.to_ascii_lowercase().as_str(), "in_progress" | "working"))
            .map(|it| it.content.clone())
            .unwrap_or_else(|| format!("{done_cnt}/{} completed", thread_todos.len()));
        let expanded = ws.composer_todos_expanded;
        let mut todo_card = v_flex()
            .w_full()
            .rounded(px(8.0))
            .bg(Rgba { a: 1.0, ..t.bg_panel })
            .border_1()
            .border_color(t.border_subtle)
            .overflow_hidden()
            .child(
                h_flex()
                    .w_full()
                    .h(px(28.0))
                    .px(px(10.0))
                    .justify_between()
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            this.composer_todos_expanded = !this.composer_todos_expanded;
                            cx.notify();
                        }),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(6.0))
                            .items_center()
                            .child(
                                svg()
                                    .path("fluxicon/square-check.svg")
                                    .size(px(12.0))
                                    .text_color(t.accent_emerald),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(10.5))
                                    .text_color(t.text_primary)
                                    .child(format!("Todos ({done_cnt}/{})", thread_todos.len())),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(10.0))
                                    .text_color(t.text_muted)
                                    .child(active_step),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child(if expanded { "▾" } else { "▸" }),
                    ),
            );
        if expanded {
            let mut list = v_flex()
                .w_full()
                .px(px(10.0))
                .pb(px(7.0))
                .pt(px(3.0))
                .gap(px(3.0))
                .border_t_1()
                .border_color(t.border_hairline);
            for it in thread_todos.iter().take(12) {
                let st = it.status.to_ascii_lowercase();
                let (glyph, col) = match st.as_str() {
                    "completed" | "done" => ("✓", t.accent_emerald),
                    "in_progress" | "working" => ("◉", t.accent_secondary),
                    "failed" | "blocked" => ("!", t.accent_danger),
                    _ => ("○", t.text_muted),
                };
                list = list.child(
                    h_flex()
                        .w_full()
                        .gap(px(6.0))
                        .items_center()
                        .child(div().w(px(12.0)).text_size(px(10.5)).text_color(col).child(glyph))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(10.5))
                                .text_color(if matches!(st.as_str(), "completed" | "done") {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .child(it.content.clone()),
                        ),
                );
            }
            todo_card = todo_card.child(list);
        }
        wrapper = wrapper.child(todo_card);
    }
    wrapper.child(
        v_flex()
            .w_full()
            .rounded(px(10.0))
            .bg(ws.surface_bg_for(
                crate::v112_features::GlassSurfaceKind::Composer,
                t.bg_editor,
            ))
            .border_1()
            .border_color(if focused {
                palette.primary
            } else {
                t.border_subtle
            })
            .px(px(12.0))
            .pt(px(6.0))
            .pb(px(10.0))
            .gap(px(6.0))
            .child(
                // Subtle centered top drag grip handle
                h_flex()
                    .w_full()
                    .justify_center()
                    .child(div().w(px(28.0)).h(px(2.0)).rounded(px(1.0)).bg(t.border_subtle)),
            )
            .child(
                // Row 1: ● Thread title | Quick Export .md + Token/Cost + Context
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .items_center()
                            .min_w_0()
                            .child(div().w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(palette.primary))
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child(cur_thread.title.clone()),
                            ),
                    )
                    .child({
                        let br = crate::v114_features::compute_token_cost_breakdown(
                            cur_thread,
                            ws.settings.auto_compact_enabled,
                            ws.settings.auto_compact_threshold_pct,
                        );
                        h_flex()
                            .gap(px(6.0))
                            .items_center()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .border_1()
                                    .border_color(if br.should_auto_compact { palette.primary } else { t.border_hairline })
                                    .cursor_pointer()
                                    .text_size(px(10.0))
                                    .text_color(if br.should_auto_compact { palette.primary } else { t.text_muted })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.v114.token_popover_open = !this.v114.token_popover_open;
                                            cx.notify();
                                        }),
                                    )
                                    .child(format!("{}% · ${:.3}", br.usage_pct, br.est_cost_usd)),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .border_1()
                                    .border_color(t.border_hairline)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(palette.primary))
                                    .text_size(px(10.0))
                                    .text_color(t.text_secondary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            let root = std::path::PathBuf::from(&this.project_path);
                                            let mods: Vec<String> = this.open_tabs.iter().filter(|t| t.is_dirty).map(|t| t.path.display().to_string()).collect();
                                            let th = this.current_thread().clone();
                                            match crate::v114_features::save_thread_markdown_export(&root, &th, &mods) {
                                                Ok(p) => {
                                                    let md = crate::v114_features::export_thread_to_markdown(&th, &mods);
                                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(md));
                                                    let msg = format!("Exported thread to {} (+ copied)", p.display());
                                                    this.ai_done_toast = Some((msg.clone(), std::time::Instant::now()));
                                                    this.settings_status_toast = msg;
                                                }
                                                Err(e) => {
                                                    let msg = format!("Export failed: {e}");
                                                    this.ai_done_toast = Some((msg.clone(), std::time::Instant::now()));
                                                    this.settings_status_toast = msg;
                                                }
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .child(i18n::tr("Export .md")),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(right_ctx_label),
                            )
                    }),
            )
            .child(if ws.v114.token_popover_open {
                let br = crate::v114_features::compute_token_cost_breakdown(
                    cur_thread,
                    ws.settings.auto_compact_enabled,
                    ws.settings.auto_compact_threshold_pct,
                );
                h_flex()
                    .w_full()
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(5.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(t.border_hairline)
                    .justify_between()
                    .items_center()
                    .text_size(px(10.0))
                    .text_color(t.text_secondary)
                    .child(format!(
                        "In: {} · Out: {} · Cached: {} · Est: ${:.4}",
                        br.input_tokens, br.output_tokens, br.cached_tokens, br.est_cost_usd
                    ))
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(if ws.settings.auto_compact_enabled { gpui::rgba(0x11241dff) } else { t.bg_elevated })
                            .cursor_pointer()
                            .text_color(if ws.settings.auto_compact_enabled { t.accent_emerald } else { t.text_muted })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.settings.auto_compact_enabled = !this.settings.auto_compact_enabled;
                                    let _ = this.settings.save_to(&paths::settings_file());
                                    cx.notify();
                                }),
                            )
                            .child(format!(
                                "Auto /compact {}% {}",
                                ws.settings.auto_compact_threshold_pct,
                                if ws.settings.auto_compact_enabled { "ON" } else { "OFF" }
                            )),
                    )
            } else {
                h_flex()
            })
            .child(chips)
            .child(
                // Row 3: Scrollable, wrapping multiline input area with real blinking caret, Ctrl+A highlight & auto-scroll
                div()
                    .id("ai-composer-input-scroll")
                    .w_full()
                    .min_h(px(68.0))
                    .max_h(px(168.0))
                    .py(px(6.0))
                    .px(px(4.0))
                    .rounded(px(5.0))
                    .overflow_y_scroll()
                    .track_scroll(&ws.composer_input_scroll_handle)
                    .whitespace_normal()
                    .bg(if focused && ws.input_all_selected {
                        Rgba { a: 0.22, ..palette.primary }
                    } else {
                        Rgba { a: 0.0, ..t.bg_editor }
                    })
                    .cursor_text()
                    .text_size(px(12.5))
                    .line_height(px(18.5))
                    .text_color(if cur_thread.draft_input.is_empty() && !focused {
                        t.text_muted
                    } else {
                        t.text_primary
                    })
                    .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.composer_popup = None;
                            this.input_target = InputTarget::AiComposer;
                            this.input_all_selected = false;
                            let len = this.current_thread().draft_input.len();
                            if this.v114.composer_cursor > len {
                                this.v114.composer_cursor = len;
                            }
                            this.v114.touch_caret();
                            cx.notify();
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            if let Some(drag_path) = this.drag_explorer_path.take() {
                                let lbl = drag_path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("file")
                                    .to_string();
                                this.current_thread_mut().attach_context(ContextAttachment {
                                    label: lbl.clone(),
                                    kind: ContextAttachmentKind::File(drag_path, None),
                                });
                                this.input_target = InputTarget::AiComposer;
                                this.v114.touch_caret();
                                let msg = format!("Attached @{lbl} to AI composer");
                                this.ai_done_toast = Some((msg.clone(), std::time::Instant::now()));
                                this.settings_status_toast = msg;
                                cx.notify();
                            }
                        }),
                    )
                    .child(
                        div()
                            .w_full()
                            .rounded(px(4.0))
                            .when(focused && ws.input_all_selected && !cur_thread.draft_input.is_empty(), |el| {
                                el.px(px(4.0)).py(px(1.0)).bg(gpui::rgba(0xdc262655))
                            })
                            .child(crate::v114_features::format_text_with_caret(
                                &cur_thread.draft_input,
                                ws.v114.composer_cursor,
                                focused,
                                ws.v114.caret_visible,
                                "Ask AI · ←→ move cursor · Shift+Enter newline · @ files · / commands…",
                            )),
                    ),
            )
            .child({
                // Row 4: Clean Unified Controls — Permission Mode + ONE Unified Agent/BYOK/Model/Effort Pill + Mic + Voice
                let caps = provider_capabilities(&cur_thread.provider);
                let perm_lbl = policy_label_for_provider(
                    &cur_thread.provider,
                    cur_thread.policy,
                );
                let perm_open = matches!(ws.composer_popup, Some((ComposerPopupKind::Permission, _, _)));
                let model_open = matches!(ws.composer_popup, Some((ComposerPopupKind::Model, _, _)));
                let cur_eff = if ws.effort_level.is_empty() {
                    caps.default_effort.clone()
                } else {
                    ws.effort_level.clone()
                };
                let unified_label = if caps.effort_levels.is_empty() || cur_eff == "Default" || cur_eff.is_empty() {
                    format!("{} ▾", cur_thread.model_id)
                } else {
                    format!("{} · {} ▾", cur_thread.model_id, cur_eff)
                };

                let controls = h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        // 1. Permission Mode Popover (dynamic per chosen agent)
                        div()
                            .h(px(24.0))
                            .px(px(7.0))
                            .rounded(px(5.0))
                            .bg(if perm_open { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_editor } })
                            .border_1()
                            .border_color(if perm_open { palette.primary } else { Rgba { a: 0.0, ..t.bg_editor } })
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .text_color(if perm_open { palette.primary } else { t.text_secondary })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _win, cx| {
                                    let x: f32 = ev.position.x.into();
                                    let y: f32 = ev.position.y.into();
                                    if matches!(this.composer_popup, Some((ComposerPopupKind::Permission, _, _))) {
                                        this.composer_popup = None;
                                    } else {
                                        this.composer_popup = Some((ComposerPopupKind::Permission, x, y));
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(format!("{perm_lbl} ▾")),
                    )
                    .child(
                        // 2. ONE Unified Agent + BYOK + Model + Effort Matrix Pill (replaces old duplicate dropdowns!)
                        h_flex()
                            .h(px(24.0))
                            .px(px(8.0))
                            .gap(px(6.0))
                            .max_w(px(340.0))
                            .overflow_hidden()
                            .rounded(px(5.0))
                            .bg(if model_open { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_editor } })
                            .border_1()
                            .border_color(if model_open { palette.primary } else { t.border_hairline })
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated).border_color(palette.primary))
                            .items_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _win, cx| {
                                    let x: f32 = ev.position.x.into();
                                    let y: f32 = ev.position.y.into();
                                    if matches!(this.composer_popup, Some((ComposerPopupKind::Model, _, _))) {
                                        this.composer_popup = None;
                                    } else {
                                        if this.synced_providers.is_empty() {
                                            this.synced_providers = acp_client::sync::discover_synced_providers();
                                        }
                                        let active_prov = this.current_thread().provider.clone();
                                        let models = match &active_prov {
                                            AgentProviderKind::NativeCustomOpenAiCompatible { base_url: cid } => {
                                                this.settings
                                                    .saved_connections
                                                    .iter()
                                                    .find(|c| &c.id == cid)
                                                    .map(|conn| {
                                                        conn.fetched_models
                                                            .iter()
                                                            .map(|mid| acp_client::sync::SyncedModelOption {
                                                                id: mid.clone(),
                                                                label: mid.clone(),
                                                                description: Some(conn.name.clone()),
                                                                provider: active_prov.clone(),
                                                            })
                                                            .collect::<Vec<_>>()
                                                    })
                                                    .unwrap_or_default()
                                            }
                                            _ => {
                                                let mut m_list = acp_client::sync::sync_models_for_provider(
                                                    &active_prov,
                                                );
                                                let linked_conn_id = match active_prov {
                                                    AgentProviderKind::ClaudeCodeCli => {
                                                        &this.settings.claude_connection_id
                                                    }
                                                    AgentProviderKind::OpenCodeCli => {
                                                        &this.settings.opencode_connection_id
                                                    }
                                                    _ => "",
                                                };
                                                if !linked_conn_id.is_empty() {
                                                    if let Some(conn) = this
                                                        .settings
                                                        .saved_connections
                                                        .iter()
                                                        .find(|c| c.id == linked_conn_id)
                                                    {
                                                        for mid in &conn.fetched_models {
                                                            if !m_list.iter().any(|m| m.id == *mid) {
                                                                m_list.push(acp_client::sync::SyncedModelOption {
                                                                    id: mid.clone(),
                                                                    label: format!("{mid} · {}", conn.name),
                                                                    description: Some(conn.name.clone()),
                                                                    provider: active_prov.clone(),
                                                                });
                                                            }
                                                        }
                                                    }
                                                }
                                                m_list
                                            }
                                        };
                                        this.synced_models = models;
                                        this.composer_model_scroll = 0;
                                        this.model_picker_search.clear();
                                        this.composer_popup = Some((ComposerPopupKind::Model, x, y));
                                        this.input_target = InputTarget::ModelPickerSearch;
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(match &cur_thread.provider {
                                AgentProviderKind::NativeCustomOpenAiCompatible { base_url: cid } => {
                                    let tpl_id = ws
                                        .settings
                                        .saved_connections
                                        .iter()
                                        .find(|c| &c.id == cid)
                                        .map(|c| c.template_id.as_str())
                                        .unwrap_or("custom");
                                    crate::settings_agents::render_connection_template_logo(
                                        tpl_id,
                                        16.0,
                                    )
                                }
                                other => crate::settings_agents::render_colored_agent_logo(other, 16.0),
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(11.5))
                                    .text_color(if model_open { palette.primary } else { t.text_primary })
                                    .child(unified_label),
                            ),
                    );

                controls
                    .child(
                        div()
                            .h(px(24.0))
                            .px(px(7.0))
                            .rounded(px(4.0))
                            .bg(if ws.voice_waveform.listening {
                                palette.primary
                            } else {
                                Rgba { a: 0.0, ..t.bg_panel }
                            })
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .flex()
                            .items_center()
                            .text_size(px(10.5))
                            .text_color(if ws.voice_waveform.listening {
                                t.text_on_accent
                            } else {
                                t.text_muted
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.toggle_live_voice_dictation(cx);
                                    cx.notify();
                                }),
                            )
                            .child(if ws.voice_waveform.listening {
                                "● Listening..."
                            } else {
                                "Mic"
                            }),
                    )
                    .child(
                    div()
                        .h(px(24.0))
                        .px(px(6.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .flex()
                        .items_center()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.voice_pack = match this.voice_pack {
                                    agent_panel::sound::VoicePack::NakrothExecutioner => {
                                        agent_panel::sound::VoicePack::NakrothDimensionBreakerJp
                                    }
                                    agent_panel::sound::VoicePack::NakrothDimensionBreakerJp => {
                                        agent_panel::sound::VoicePack::Muted
                                    }
                                    agent_panel::sound::VoicePack::Muted => {
                                        agent_panel::sound::VoicePack::NakrothExecutioner
                                    }
                                };
                                cx.notify();
                            }),
                        )
                        .child(voice_label),
                )
            })
            .child({
                let elapsed_lbl = ws.current_run()
                    .ai_turn_started_at
                    .map(|st| {
                        let s = st.elapsed().as_secs();
                        if s >= 60 {
                            format!("{}m {}s", s / 60, s % 60)
                        } else {
                            format!("{s}s")
                        }
                    })
                    .unwrap_or_default();
                let (_, anim_verb, anim_col) =
                    agent_thinking_animation(&cur_thread.provider, ws.ai_thinking_tick, t);
                let left_hint = if ws.current_run().mascot_agent_running {
                    if ws.current_run().ai_active_tool_hint.is_empty() {
                        format!("{elapsed_lbl} {anim_verb} · esc to interrupt")
                    } else {
                        format!("{elapsed_lbl} · {} · esc to interrupt", ws.current_run().ai_active_tool_hint)
                    }
                } else {
                    "Enter send · Shift+Enter newline · Ctrl+V img".to_string()
                };
                let left_status = if ws.current_run().mascot_agent_running {
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.0))
                        .items_center()
                        .overflow_hidden()
                        .child(render_agent_thinking_vector(
                            &cur_thread.provider,
                            ws.ai_thinking_tick,
                            false,
                            anim_col,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(10.5))
                                .text_color(t.text_secondary)
                                .child(left_hint),
                        )
                } else {
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(left_hint),
                        )
                };
                h_flex()
                    .w_full()
                    .pt(px(2.0))
                    .justify_between()
                    .items_center()
                    .gap(px(8.0))
                    .child(left_status)
                    .child(if ws.current_run().mascot_agent_running {
                        div()
                            .h(px(26.0))
                            .px(px(11.0))
                            .rounded(px(6.0))
                            .bg(t.bg_elevated)
                            .border_1()
                            .border_color(t.accent_danger)
                            .cursor_pointer()
                            .hover(|s| s.bg(t.accent_danger).text_color(t.text_on_accent))
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(11.5))
                            .text_color(t.accent_danger)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.stop_active_ai_turn();
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Stop"))
                            .child(div().text_size(px(10.0)).text_color(t.text_muted).child("esc"))
                    } else {
                        div()
                            .h(px(26.0))
                            .px(px(11.0))
                            .rounded(px(6.0))
                            .bg(palette.primary)
                            .cursor_pointer()
                            .hover(|s| s.bg(t.accent_button_hover))
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(11.5))
                            .text_color(t.text_on_accent)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.send_ai_prompt(cx);
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Send"))
                            .child(div().text_size(px(10.5)).text_color(t.text_on_accent).child("Enter"))
                    })
            }),
    )
}

pub fn render_right_ai_panel_interactive(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let total_tok: u64 = ws
        .ai_threads
        .iter()
        .map(|th| th.meter.used_tokens)
        .sum::<u64>()
        .max(ws.active_thread.meter.used_tokens);
    let mut thread_tabs = h_flex()
        .flex_1()
        .gap(px(5.0))
        .items_center()
        .overflow_hidden()
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .whitespace_nowrap()
                .child(format!("Σ {}", agent_panel::format_compact_tokens(total_tok))),
        );

    if !ws.ai_panel_list_view {
        for (ti, th) in ws.ai_threads.iter().enumerate().take(4) {
            let active_th = ti == ws.active_thread_idx;
            let copy_sid = th
                .external_session_id
                .clone()
                .unwrap_or_else(|| th.id.clone());
            let mut pill = h_flex()
                .h(px(24.0))
                .px(px(7.0))
                .gap(px(5.0))
                .rounded(px(5.0))
                .bg(if active_th { t.bg_elevated } else { t.bg_panel })
                .border_1()
                .border_color(if active_th { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .items_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.switch_ai_thread(ti);
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_sid.clone()));
                        let msg = format!("Copied session ID: {copy_sid}");
                        this.ai_done_toast = Some((msg.clone(), std::time::Instant::now()));
                        this.settings_status_toast = msg;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(px(3.0))
                        .bg(if active_th { t.accent_emerald } else { t.text_muted }),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(if active_th { t.text_primary } else { t.text_secondary })
                        .whitespace_nowrap()
                        .child(th.title.clone()),
                );
            pill = pill.child(
                div()
                    .px(px(2.0))
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .hover(|s| s.text_color(t.accent_primary))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.delete_or_close_thread(ti);
                            cx.notify();
                        }),
                    )
                    .child("×"),
            );
            thread_tabs = thread_tabs.child(pill);
        }
    }

    // Exact 4 Nakroth AI Header Icon Controls (Screenshots 6, 7, 8, 9):
    // [Clock: Thread history] [+: New thread] [List: List view] [Expand: AI full screen Ctrl+Shift+Enter]
    let header_actions = h_flex()
        .gap(px(4.0))
        .items_center()
        .child(
            h_flex()
                .size(px(26.0))
                .justify_center()
                .items_center()
                .rounded(px(5.0))
                .bg(if ws.thread_history_open { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _win, cx| {
                    let x: f32 = ev.position.x.into();
                    let y: f32 = ev.position.y.into();
                    if this.hovered_ai_btn_tooltip.map(|(l, _, _)| l) != Some("Thread history") {
                        this.hovered_ai_btn_tooltip = Some(("Thread history", x, y));
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.hovered_ai_btn_tooltip = None;
                        this.refresh_synced_sessions();
                        this.open_thread_history();
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("fluxicon/clock.svg")
                        .size(px(14.0))
                        .text_color(if ws.thread_history_open {
                            palette.primary
                        } else {
                            t.text_secondary
                        }),
                ),
        )
        .child(
            h_flex()
                .size(px(26.0))
                .justify_center()
                .items_center()
                .rounded(px(5.0))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _win, cx| {
                    let x: f32 = ev.position.x.into();
                    let y: f32 = ev.position.y.into();
                    if this.hovered_ai_btn_tooltip.map(|(l, _, _)| l) != Some("New thread") {
                        this.hovered_ai_btn_tooltip = Some(("New thread", x, y));
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.hovered_ai_btn_tooltip = None;
                        this.create_new_ai_thread(None);
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("fluxicon/plus.svg")
                        .size(px(14.0))
                        .text_color(t.text_secondary),
                ),
        )
        .child(
            h_flex()
                .size(px(26.0))
                .justify_center()
                .items_center()
                .rounded(px(5.0))
                .bg(if ws.ai_panel_list_view { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _win, cx| {
                    let x: f32 = ev.position.x.into();
                    let y: f32 = ev.position.y.into();
                    if this.hovered_ai_btn_tooltip.map(|(l, _, _)| l) != Some("List view") {
                        this.hovered_ai_btn_tooltip = Some(("List view", x, y));
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.hovered_ai_btn_tooltip = None;
                        this.ai_panel_list_view = !this.ai_panel_list_view;
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path(if ws.ai_panel_list_view {
                            "fluxicon/columns-2.svg"
                        } else {
                            "fluxicon/list.svg"
                        })
                        .size(px(14.0))
                        .text_color(if ws.ai_panel_list_view {
                            palette.primary
                        } else {
                            t.text_secondary
                        }),
                ),
        )
        .child(
            h_flex()
                .size(px(26.0))
                .justify_center()
                .items_center()
                .rounded(px(5.0))
                .bg(if ws.ai_panel_fullscreen { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _win, cx| {
                    let x: f32 = ev.position.x.into();
                    let y: f32 = ev.position.y.into();
                    let lbl = "AI full screen (hide the editor)  Ctrl+Shift+Enter";
                    if this.hovered_ai_btn_tooltip.map(|(l, _, _)| l) != Some(lbl) {
                        this.hovered_ai_btn_tooltip = Some((lbl, x, y));
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.hovered_ai_btn_tooltip = None;
                        this.ai_panel_fullscreen = !this.ai_panel_fullscreen;
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path(if ws.ai_panel_fullscreen {
                            "fluxicon/minimize.svg"
                        } else {
                            "fluxicon/maximize.svg"
                        })
                        .size(px(14.0))
                        .text_color(if ws.ai_panel_fullscreen {
                            palette.primary
                        } else {
                            t.text_secondary
                        }),
                ),
        );

    let mut panel = if ws.ai_panel_fullscreen {
        v_flex()
            .flex_1()
            .h_full()
            .min_h_0()
            .overflow_hidden()
            .bg(t.bg_panel)
    } else {
        v_flex()
            .w(px(ws.docks.right_width * ws.right_slide.progress)).min_w_0().overflow_hidden()
            .h_full()
            .min_h_0()
            .overflow_hidden()
            .bg(t.bg_panel)
            .border_l_1()
            .border_color(t.border_hairline)
    };

    panel = panel.child(
        h_flex()
            .h(px(36.0))
            .w_full()
            .px(px(8.0))
            .justify_between()
            .items_center()
            .border_b_1()
            .border_color(t.border_hairline)
            .child(thread_tabs)
            .child(header_actions),
    );

    // Screenshot 8: Stacked Thread List View when toggled on!
    if ws.ai_panel_list_view {
        let mut list_box = v_flex()
            .w_full()
            .bg(t.bg_void)
            .border_b_1()
            .border_color(t.border_hairline);
        for (ti, th) in ws.ai_threads.iter().enumerate() {
            let active_th = ti == ws.active_thread_idx;
            let tok_str = agent_panel::format_compact_tokens(th.meter.used_tokens);
            list_box = list_box.child(
                h_flex()
                    .h(px(32.0))
                    .w_full()
                    .px(px(12.0))
                    .gap(px(8.0))
                    .items_center()
                    .bg(if active_th { t.bg_elevated } else { t.bg_panel })
                    .border_1()
                    .border_color(if active_th { palette.primary } else { t.bg_panel })
                    .hover(|s| s.bg(t.bg_elevated))
                    .child(
                        h_flex()
                            .flex_1()
                            .h_full()
                            .gap(px(8.0))
                            .items_center()
                            .cursor_pointer()
                            .overflow_hidden()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.switch_ai_thread(ti);
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded(px(3.0))
                                    .bg(if active_th { palette.primary } else { t.text_muted }),
                            )
                            .child(crate::settings_agents::render_colored_agent_logo(
                                &th.provider,
                                16.0,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(12.0))
                                    .text_color(if active_th {
                                        t.text_primary
                                    } else {
                                        t.text_secondary
                                    })
                                    .child(th.title.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child(tok_str),
                    )
                    .child(
                        div()
                            .px(px(4.0))
                            .cursor_pointer()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .hover(|s| s.text_color(t.accent_primary))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.delete_or_close_thread(ti);
                                    cx.notify();
                                }),
                            )
                            .child("×"),
                    ),
            );
        }
        panel = panel.child(list_box);
    }

    panel
        .child(render_companion_bar_interactive(ws, cx))
        .child(render_transcript_body(ws, cx))
        .child(render_composer_box(ws, cx))
}

fn chat_bucket_label(epoch_secs: u64, now_secs: u64) -> &'static str {
    let age = now_secs.saturating_sub(epoch_secs);
    if age < 86_400 {
        "Today"
    } else if age < 172_800 {
        "Yesterday"
    } else if age < 604_800 {
        "Previous 7 Days"
    } else {
        "Earlier"
    }
}

pub fn render_chat_mode(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();

    let search_focused = ws.input_target == InputTarget::ChatSearch;
    let q = ws.chat_search_query.trim().to_ascii_lowercase();
    let separated = ws.settings.separate_chat_and_editor_threads;
    let chat_pool = if separated {
        &ws.chat_threads
    } else {
        &ws.ai_threads
    };
    let active_chat_idx = if separated {
        ws.active_chat_thread_idx
    } else {
        ws.active_thread_idx
    };
    let archived_count = chat_pool.iter().filter(|th| th.archived).count();
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    // =========================================================================
    // 1. LEFT CHAT SIDEBAR (New Chat, Full-Text Search, Active/Archived, Date Buckets, Editor Threads)
    // =========================================================================
    let mut sidebar = v_flex()
        .w(px(286.0))
        .h_full()
        .min_h_0()
        .bg(t.bg_panel)
        .border_r_1()
        .border_color(t.border_hairline)
        .p(px(10.0))
        .gap(px(7.0))
        .overflow_hidden()
        .child(
            h_flex()
                .w_full()
                .h(px(32.0))
                .px(px(10.0))
                .justify_between()
                .items_center()
                .rounded(px(6.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.chat_delete_confirm_idx = None;
                        this.chat_mode.document_split = None;
                        if this.settings.separate_chat_and_editor_threads {
                            this.create_new_chat_thread(None);
                        } else {
                            this.create_new_ai_thread(None);
                        }
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_primary)
                        .child(i18n::tr("+ New chat")),
                )
                .child(kbd_badge("Ctrl+N", t)),
        )
        .child(
            h_flex()
                .w_full()
                .h(px(30.0))
                .px(px(8.0))
                .gap(px(6.0))
                .items_center()
                .rounded(px(6.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(if search_focused { palette.primary } else { t.border_subtle })
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.input_target = InputTarget::ChatSearch;
                        cx.notify();
                    }),
                )
                .child(svg().path("fluxicon/search.svg").size(px(13.0)).text_color(t.text_muted))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(11.5))
                        .text_color(if ws.chat_search_query.is_empty() {
                            t.text_muted
                        } else {
                            t.text_primary
                        })
                        .child(if ws.chat_search_query.is_empty() {
                            if search_focused {
                                "│ Search titles & transcripts...".to_string()
                            } else {
                                "Search titles & transcripts".to_string()
                            }
                        } else if search_focused {
                            format!("{}│", ws.chat_search_query)
                        } else {
                            ws.chat_search_query.clone()
                        }),
                )
                .when(!ws.chat_search_query.is_empty(), |el| {
                    el.child(
                        div()
                            .px(px(4.0))
                            .cursor_pointer()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.chat_search_query.clear();
                                    cx.notify();
                                }),
                            )
                            .child("×"),
                    )
                }),
        )
        .child(
            // Active / Archived filter pill bar
            h_flex()
                .w_full()
                .gap(px(5.0))
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(if !ws.chat_show_archived { palette.subtle_bg } else { t.bg_editor })
                        .border_1()
                        .border_color(if !ws.chat_show_archived { t.border_subtle } else { t.border_hairline })
                        .cursor_pointer()
                        .flex()
                        .justify_center()
                        .text_size(px(10.5))
                        .text_color(if !ws.chat_show_archived { t.text_primary } else { t.text_muted })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.chat_show_archived = false;
                                cx.notify();
                            }),
                        )
                        .child(format!("Chats ({})", chat_pool.len().saturating_sub(archived_count))),
                )
                .child(
                    div()
                        .flex_1()
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(if ws.chat_show_archived { palette.subtle_bg } else { t.bg_editor })
                        .border_1()
                        .border_color(if ws.chat_show_archived { t.border_subtle } else { t.border_hairline })
                        .cursor_pointer()
                        .flex()
                        .justify_center()
                        .text_size(px(10.5))
                        .text_color(if ws.chat_show_archived { t.text_primary } else { t.text_muted })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.chat_show_archived = true;
                                cx.notify();
                            }),
                        )
                        .child(format!("Archived ({archived_count})")),
                ),
        );

    // Non-destructive Delete confirmation bar (defaults to keeping chat files on disk!)
    if let Some(del_idx) = ws.chat_delete_confirm_idx {
        let del_title = chat_pool
            .get(del_idx)
            .map(|th| th.title.clone())
            .unwrap_or_else(|| "this chat".to_string());
        sidebar = sidebar.child(
            v_flex()
                .w_full()
                .p(px(8.0))
                .gap(px(5.0))
                .rounded(px(6.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.accent_danger)
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .child(format!("Delete `{del_title}`?")),
                )
                .child(
                    h_flex()
                        .gap(px(5.0))
                        .flex_wrap()
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(2.5))
                                .rounded(px(4.0))
                                .bg(palette.primary)
                                .cursor_pointer()
                                .text_size(px(10.0))
                                .text_color(t.bg_void)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        if this.settings.separate_chat_and_editor_threads {
                                            this.delete_chat_thread_with_files(del_idx, false);
                                        } else {
                                            this.chat_delete_confirm_idx = None;
                                            this.delete_or_close_thread(del_idx);
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child("Keep Files"),
                        )
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(2.5))
                                .rounded(px(4.0))
                                .bg(t.accent_danger)
                                .cursor_pointer()
                                .text_size(px(10.0))
                                .text_color(t.bg_void)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        if this.settings.separate_chat_and_editor_threads {
                                            this.delete_chat_thread_with_files(del_idx, true);
                                        } else {
                                            this.chat_delete_confirm_idx = None;
                                            this.delete_or_close_thread(del_idx);
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child("Delete + Files"),
                        )
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(2.5))
                                .rounded(px(4.0))
                                .bg(t.bg_elevated)
                                .cursor_pointer()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.chat_delete_confirm_idx = None;
                                        cx.notify();
                                    }),
                                )
                                .child("Cancel"),
                        ),
                ),
        );
    }

    // Group matching chats into Pinned -> Today -> Yesterday -> Previous 7 Days -> Earlier
    let mut chat_list_body = v_flex().w_full().gap(px(4.0));
    let bucket_order = ["Pinned", "Today", "Yesterday", "Previous 7 Days", "Earlier"];
    let mut any_shown = false;

    for bucket in bucket_order {
        let mut bucket_rows: Vec<(usize, &agent_panel::chat::AgentThread)> = Vec::new();
        for (ti, th) in chat_pool.iter().enumerate() {
            if th.archived != ws.chat_show_archived {
                continue;
            }
            if !q.is_empty() && !th.matches_fulltext(&q) {
                continue;
            }
            let b = if th.pinned {
                "Pinned"
            } else {
                chat_bucket_label(th.last_input_epoch_secs, now_secs)
            };
            if b == bucket {
                bucket_rows.push((ti, th));
            }
        }
        if bucket_rows.is_empty() {
            continue;
        }
        any_shown = true;
        chat_list_body = chat_list_body.child(
            div()
                .pt(px(4.0))
                .px(px(4.0))
                .text_size(px(10.0))
                .text_color(if bucket == "Pinned" {
                    t.accent_secondary
                } else {
                    t.text_muted
                })
                .child(bucket),
        );
        for (ti, th) in bucket_rows {
            let active = ti == active_chat_idx;
            let working = ws.thread_running(&ws.project_path, separated, &th.id);
            let hit_count = if q.is_empty() {
                0
            } else {
                th.count_transcript_matches(&q)
            };
            let is_pinned = th.pinned;
            let is_archived = th.archived;

            let row_el = h_flex()
                .w_full()
                .min_h(px(30.0))
                .px(px(8.0))
                .py(px(4.0))
                .gap(px(4.0))
                .justify_between()
                .items_center()
                .rounded(px(6.0))
                .bg(if active { palette.subtle_bg } else { t.bg_panel })
                .border_1()
                .border_color(if active { t.border_subtle } else { t.bg_panel })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.chat_delete_confirm_idx = None;
                        if this.settings.separate_chat_and_editor_threads {
                            this.switch_chat_thread(ti);
                        } else {
                            this.switch_ai_thread(ti);
                        }
                        this.input_target = InputTarget::AiComposer;
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .gap(px(4.0))
                        .items_center()
                        .overflow_hidden()
                        .when(is_pinned, |el| {
                            el.child(div().text_size(px(10.0)).text_color(t.accent_secondary).child("★"))
                        })
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.5))
                                .text_color(if working { t.accent_emerald } else { t.text_primary })
                                .child(th.title.clone()),
                        )
                        .when(hit_count > 0, |el| {
                            el.child(
                                div()
                                    .px(px(4.0))
                                    .rounded(px(3.0))
                                    .bg(palette.primary)
                                    .text_size(px(9.0))
                                    .text_color(t.bg_void)
                                    .child(format!("{hit_count}")),
                            )
                        }),
                )
                .child(
                    h_flex()
                        .gap(px(2.0))
                        .items_center()
                        .child(
                            div()
                                .px(px(3.0))
                                .text_size(px(10.5))
                                .text_color(if is_pinned { t.accent_secondary } else { t.text_muted })
                                .hover(|s| s.text_color(t.accent_secondary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.toggle_pin_chat_thread(ti);
                                        cx.notify();
                                    }),
                                )
                                .child("★"),
                        )
                        .child(
                            div()
                                .px(px(3.0))
                                .text_size(px(10.0))
                                .text_color(if is_archived { palette.primary } else { t.text_muted })
                                .hover(|s| s.text_color(palette.primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.toggle_archive_chat_thread(ti);
                                        cx.notify();
                                    }),
                                )
                                .child("▣"),
                        )
                        .child(
                            div()
                                .px(px(3.0))
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .hover(|s| s.text_color(t.accent_emerald))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        let _ = this.export_chat_thread_markdown(ti);
                                        cx.notify();
                                    }),
                                )
                                .child("↓"),
                        )
                        .child(
                            div()
                                .px(px(3.0))
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .hover(|s| s.text_color(t.accent_danger))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.chat_delete_confirm_idx = Some(ti);
                                        cx.notify();
                                    }),
                                )
                                .child("×"),
                        ),
                );
            chat_list_body = chat_list_body.child(row_el);
        }
    }

    if !any_shown {
        chat_list_body = chat_list_body.child(
            div()
                .p(px(8.0))
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(if !q.is_empty() {
                    "No chats match your search."
                } else if ws.chat_show_archived {
                    "No archived chats."
                } else {
                    "Start a new project-free chat."
                }),
        );
    }

    sidebar = sidebar.child(
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("chat-mode-sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(chat_list_body),
            ),
    );

    // Bottom Cross-Mode `Editor threads` drawer across ALL projects (Waiting -> Working -> Unread -> Read)
    let all_groups = ws.grouped_project_threads();
    let mut flat_editor_threads: Vec<(String, String, usize, &agent_panel::chat::AgentThread)> =
        Vec::new();
    for (p_path, p_name, _, ths, _, _) in &all_groups {
        for (ti, th) in ths.iter().enumerate() {
            flat_editor_threads.push((p_path.clone(), p_name.clone(), ti, th));
        }
    }
    flat_editor_threads.sort_by_key(|(_, _, _, th)| match th.attention {
        agent_panel::chat::ThreadAttentionState::WaitingForUser => 0u8,
        agent_panel::chat::ThreadAttentionState::Working => 1u8,
        agent_panel::chat::ThreadAttentionState::Unread => 2u8,
        agent_panel::chat::ThreadAttentionState::Read => 3u8,
    });
    let total_ed_threads = flat_editor_threads.len();
    let running_n = flat_editor_threads.iter()
            .filter(|(path, _, _, th)| ws.thread_running(path, false, &th.id)).count();
    let mut editor_drawer = v_flex()
        .w_full()
        .pt(px(8.0))
        .border_t_1()
        .border_color(t.border_hairline)
        .gap(px(4.0))
        .child(
            div()
                .px(px(4.0))
                .cursor_pointer()
                .hover(|s| s.text_color(t.text_primary))
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.chat_editor_threads_collapsed = !this.chat_editor_threads_collapsed;
                        cx.notify();
                    }),
                )
                .child(format!(
                    "{} Editor threads  {total_ed_threads} · Running {running_n}",
                    if ws.chat_editor_threads_collapsed { "▸" } else { "▾" }
                )),
        );

    let drawer_iter_limit = if ws.chat_editor_threads_collapsed { 0 } else { 4 };
    for (p_path, p_name, ti, th) in flat_editor_threads.iter().take(drawer_iter_limit) {
        let p_path_click = p_path.clone();
        let thread_idx = *ti;
        let is_open_right = ws
            .chat_inspected_editor_thread
            .as_ref()
            .is_some_and(|(pp, idx)| pp == p_path && *idx == thread_idx);
        let dot_col = match th.attention {
            agent_panel::chat::ThreadAttentionState::WaitingForUser => t.accent_secondary,
            agent_panel::chat::ThreadAttentionState::Working => t.accent_emerald,
            agent_panel::chat::ThreadAttentionState::Unread => palette.primary,
            agent_panel::chat::ThreadAttentionState::Read => t.text_muted,
        };
        editor_drawer = editor_drawer.child(
            v_flex()
                .w_full()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(5.0))
                .bg(if is_open_right {
                    t.bg_elevated
                } else {
                    Rgba { a: 0.0, ..t.bg_panel }
                })
                .border_1()
                .border_color(if is_open_right {
                    palette.primary
                } else {
                    Rgba { a: 0.0, ..t.bg_panel }
                })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.chat_mode.document_split = None;
                        this.chat_inspected_editor_thread =
                            Some((p_path_click.clone(), thread_idx));
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(div().w(px(5.0)).h(px(5.0)).rounded(px(3.0)).bg(dot_col))
                        .child(crate::settings_agents::render_colored_agent_logo(&th.provider, 13.0))
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.0))
                                .text_color(if is_open_right || th.needs_attention() {
                                    t.text_primary
                                } else {
                                    t.text_secondary
                                })
                                .child(th.title.clone()),
                        ),
                )
                .child(
                    div()
                        .pl(px(11.0))
                        .text_size(px(9.5))
                        .text_color(t.text_muted)
                        .child(p_name.clone()),
                ),
        );
    }
    sidebar = sidebar.child(editor_drawer);

    // =========================================================================
    // 2. CENTER CHAT COLUMN: Project-Free Workspace Header + Ctrl+F Bar + Transcript + Composer
    // =========================================================================
    let active_chat_folder = ws.active_chat_thread.chat_workspace_dir.clone();
    let folder_chip_label = active_chat_folder
        .as_ref()
        .and_then(|p| p.file_name().and_then(|n| n.to_str()))
        .map(|n| format!("📁 {n}"))
        .unwrap_or_else(|| "📁 Project-Free (folder created on first send)".to_string());
    let folder_open_target = active_chat_folder
        .clone()
        .unwrap_or_else(|| ws.effective_chat_dir());
    let chat_artifacts = ws.list_active_chat_artifacts();

    let chat_header_strip = h_flex()
        .w_full()
        .h(px(34.0))
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .overflow_hidden()
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(1.5))
                        .rounded(px(4.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(t.accent_emerald)
                        .text_size(px(9.5))
                        .text_color(t.accent_emerald)
                        .child("PROJECT-FREE"),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, _cx| {
                                this.open_path_in_os_explorer(&folder_open_target);
                            }),
                        )
                        .child(folder_chip_label),
                ),
        )
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.5))
                        .rounded(px(4.0))
                        .bg(if ws.chat_find_open { palette.subtle_bg } else { t.bg_editor })
                        .border_1()
                        .border_color(if ws.chat_find_open { palette.primary } else { t.border_hairline })
                        .cursor_pointer()
                        .text_size(px(10.0))
                        .text_color(if ws.chat_find_open { palette.primary } else { t.text_secondary })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.chat_find_open = !this.chat_find_open;
                                if this.chat_find_open {
                                    this.input_target = InputTarget::ChatTranscriptFind;
                                }
                                cx.notify();
                            }),
                        )
                        .child("Find Ctrl+F"),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.5))
                        .rounded(px(4.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(t.border_hairline)
                        .cursor_pointer()
                        .hover(|s| s.border_color(t.accent_emerald))
                        .text_size(px(10.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                let _ = this.export_chat_thread_markdown(active_chat_idx);
                                cx.notify();
                            }),
                        )
                        .child("Export .md"),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.5))
                        .rounded(px(4.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(t.border_hairline)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .text_size(px(10.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.open_settings_tab(crate::crash::SettingsTab::General);
                                cx.notify();
                            }),
                        )
                        .child("Instructions"),
                ),
        );

    let mut center_inner = v_flex()
        .w_full()
        .max_w(px(780.0))
        .flex_1()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .child(render_companion_bar_interactive(ws, cx));

    // In-transcript Ctrl+F Search Bar
    if ws.chat_find_open {
        let fq = ws.chat_find_query.trim().to_ascii_lowercase();
        let cur_th = ws.current_thread();
        let match_count = cur_th.count_transcript_matches(&fq);
        let find_focused = ws.input_target == InputTarget::ChatTranscriptFind;

        let mut matching_snippets: Vec<(String, String)> = Vec::new();
        if !fq.is_empty() {
            for blk in &cur_th.blocks {
                match blk {
                    TranscriptBlock::UserBubble { text, .. } if text.to_ascii_lowercase().contains(&fq) => {
                        matching_snippets.push(("You".into(), text.chars().take(110).collect()));
                    }
                    TranscriptBlock::AssistantMarkdown { text, .. } if text.to_ascii_lowercase().contains(&fq) => {
                        matching_snippets.push(("AI".into(), text.chars().take(110).collect()));
                    }
                    _ => {}
                }
            }
        }

        let mut find_bar = v_flex()
            .w_full()
            .px(px(12.0))
            .py(px(6.0))
            .gap(px(5.0))
            .bg(t.bg_panel)
            .border_b_1()
            .border_color(palette.primary)
            .child(
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .h(px(26.0))
                            .px(px(8.0))
                            .flex()
                            .items_center()
                            .rounded(px(4.0))
                            .bg(t.bg_editor)
                            .border_1()
                            .border_color(if find_focused { palette.primary } else { t.border_subtle })
                            .cursor_text()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.input_target = InputTarget::ChatTranscriptFind;
                                    cx.notify();
                                }),
                            )
                            .text_size(px(11.0))
                            .text_color(if ws.chat_find_query.is_empty() {
                                t.text_muted
                            } else {
                                t.text_primary
                            })
                            .child(if ws.chat_find_query.is_empty() {
                                if find_focused { "│ Find in conversation..." } else { "Find in conversation..." }.to_string()
                            } else if find_focused {
                                format!("{}│", ws.chat_find_query)
                            } else {
                                ws.chat_find_query.clone()
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(if match_count > 0 { t.accent_emerald } else { t.text_muted })
                            .child(format!("{match_count} match(es)")),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(2.0))
                            .rounded(px(3.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    this.chat_find_open = false;
                                    this.input_target = InputTarget::AiComposer;
                                    cx.notify();
                                }),
                            )
                            .child("Esc ×"),
                    ),
            );
        if !matching_snippets.is_empty() {
            let active_hit = ws.chat_find_match_idx % matching_snippets.len();
            let mut hits_box = v_flex().w_full().gap(px(2.0));
            for (hi, (who, snip)) in matching_snippets.iter().take(4).enumerate() {
                hits_box = hits_box.child(
                    h_flex()
                        .gap(px(6.0))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(3.0))
                        .bg(if hi == active_hit { palette.subtle_bg } else { t.bg_editor })
                        .child(div().text_size(px(9.5)).text_color(palette.primary).child(who.clone()))
                        .child(div().text_size(px(10.0)).text_color(t.text_secondary).child(snip.clone())),
                );
            }
            find_bar = find_bar.child(hits_box);
        }
        center_inner = center_inner.child(find_bar);
    }

    if !ws.chat_export_toast.is_empty() {
        center_inner = center_inner.child(
            h_flex()
                .w_full()
                .px(px(12.0))
                .py(px(5.0))
                .justify_between()
                .items_center()
                .bg(t.bg_panel)
                .border_b_1()
                .border_color(t.accent_emerald)
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.accent_emerald)
                        .child(ws.chat_export_toast.clone()),
                )
                .child(
                    div()
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.chat_export_toast.clear();
                                cx.notify();
                            }),
                        )
                        .child("×"),
                ),
        );
    }

    center_inner = center_inner
        .child(render_transcript_body(ws, cx))
        .child(render_composer_box(ws, cx));

    let mut row = div()
        .flex()
        .flex_row()
        .flex_1()
        .size_full()
        .min_h_0()
        .bg(t.bg_editor)
        .overflow_hidden()
        .child(sidebar)
        .child(
            v_flex()
                .flex_1()
                .h_full()
                .min_h_0()
                .bg(t.bg_editor)
                .overflow_hidden()
                .child(chat_header_strip)
                .child(
                    v_flex()
                        .flex_1()
                        .w_full()
                        .min_h_0()
                        .items_center()
                        .overflow_hidden()
                        .child(center_inner),
                ),
        );

    // =========================================================================
    // 3. RIGHT SIDE PANE: Artifact Preview Pane | Editor Thread Peek | Chat Artifacts List
    // =========================================================================
    if let Some(doc) = ws.chat_mode.document_split.clone() {
        let open_dir = doc
            .path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| ws.effective_chat_dir());
        let art_pane = v_flex()
            .w(px(360.0))
            .h_full()
            .min_h_0()
            .bg(t.bg_panel)
            .border_l_1()
            .border_color(t.border_hairline)
            .overflow_hidden()
            .child(
                h_flex()
                    .h(px(36.0))
                    .w_full()
                    .px(px(10.0))
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(t.border_hairline)
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.5))
                            .text_color(t.text_primary)
                            .child(format!("📄 {}", doc.title)),
                    )
                    .child(
                        h_flex()
                            .gap(px(5.0))
                            .items_center()
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .cursor_pointer()
                                    .text_size(px(10.0))
                                    .text_color(palette.primary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.chat_artifact_preview_source =
                                                !this.chat_artifact_preview_source;
                                            cx.notify();
                                        }),
                                    )
                                    .child(if ws.chat_artifact_preview_source {
                                        "Preview"
                                    } else {
                                        "Source"
                                    }),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(t.bg_elevated)
                                    .cursor_pointer()
                                    .text_size(px(10.0))
                                    .text_color(t.text_secondary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, _win, _cx| {
                                            this.open_path_in_os_explorer(&open_dir);
                                        }),
                                    )
                                    .child("Folder"),
                            )
                            .child(
                                div()
                                    .px(px(5.0))
                                    .cursor_pointer()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            this.chat_mode.document_split = None;
                                            cx.notify();
                                        }),
                                    )
                                    .child("×"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("chat-artifact-doc-scroll")
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .overflow_y_scroll()
                            .p(px(12.0))
                            .bg(t.bg_editor)
                            .child(if ws.chat_artifact_preview_source {
                                div()
                                    .font_family(ws.settings.terminal_font_family.clone())
                                    .text_size(px(11.5))
                                    .line_height(px(17.0))
                                    .text_color(t.text_primary)
                                    .child(doc.content)
                            } else {
                                render_rich_assistant_markdown(&doc.content, ws, cx)
                            }),
                    ),
            );
        row = row.child(art_pane);
    } else if let Some((insp_path, insp_idx)) = ws.chat_inspected_editor_thread.clone() {
        let matched = all_groups
            .iter()
            .find(|(pp, _, _, _, _, _)| pp == &insp_path)
            .and_then(|(_, pname, _, ths, _, _)| {
                ths.get(insp_idx).map(|th| (pname.clone(), th.clone()))
            });
        if let Some((pname, th)) = matched {
            let open_path = insp_path.clone();
            let mut right_pane = v_flex()
                .w(px(360.0))
                .h_full()
                .bg(t.bg_panel)
                .border_l_1()
                .border_color(t.border_hairline)
                .overflow_hidden()
                .child(
                    h_flex()
                        .h(px(36.0))
                        .w_full()
                        .px(px(10.0))
                        .justify_between()
                        .items_center()
                        .border_b_1()
                        .border_color(t.border_hairline)
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .overflow_hidden()
                                .child(crate::settings_agents::render_colored_agent_logo(&th.provider, 16.0))
                                .child(
                                    v_flex()
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(t.text_primary)
                                                .whitespace_nowrap()
                                                .child(th.title.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(9.5))
                                                .text_color(t.text_muted)
                                                .child(pname),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(5.0))
                                .items_center()
                                .child(
                                    div()
                                        .px(px(7.0))
                                        .py(px(3.0))
                                        .rounded(px(4.0))
                                        .bg(palette.subtle_bg)
                                        .border_1()
                                        .border_color(palette.primary)
                                        .cursor_pointer()
                                        .text_size(px(10.5))
                                        .text_color(palette.primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.switch_to_project_thread(&open_path, insp_idx);
                                                this.mode = WorkspaceMode::Editor;
                                                this.docks.right_visible = true;
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Open in Editor")),
                                )
                                .child(
                                    div()
                                        .px(px(5.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(t.bg_elevated))
                                        .text_size(px(12.0))
                                        .text_color(t.text_muted)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.chat_inspected_editor_thread = None;
                                                cx.notify();
                                            }),
                                        )
                                        .child("×"),
                                ),
                        ),
                );

            let mut feed = v_flex()
                .id("chat-editor-peek-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .p(px(10.0))
                .gap(px(7.0))
                .overflow_y_scroll();
            if th.blocks.is_empty() {
                feed = feed.child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child(i18n::tr("No messages yet in this Editor thread.")),
                );
            } else {
                for blk in th.blocks.iter().rev().take(10).rev() {
                    match blk {
                        TranscriptBlock::UserBubble { text, .. } => {
                            feed = feed.child(
                                div()
                                    .w_full()
                                    .p(px(8.0))
                                    .rounded(px(6.0))
                                    .bg(t.bg_elevated)
                                    .border_1()
                                    .border_color(palette.primary)
                                    .text_size(px(ws.settings.chat_user_font_size.clamp(10.0, 24.0)))
                                    .text_color(t.text_primary)
                                    .child(text.clone()),
                            );
                        }
                        TranscriptBlock::AssistantMarkdown { text, .. } => {
                            feed = feed.child(render_rich_assistant_markdown(text, ws, cx));
                        }
                        TranscriptBlock::ToolCard {
                            tool_name,
                            title,
                            target_path,
                            completed,
                            is_error,
                            ..
                        } => {
                            let meta = tool_card_visuals(
                                tool_name,
                                target_path.is_some(),
                                *completed,
                                *is_error,
                                t,
                                &palette,
                            );
                            let mono_font =
                                crate::resolved_mono_font(&ws.settings.editor_font_family);
                            let display_title =
                                if meta.category == ToolCategory::Run && !title.starts_with('$') {
                                    format!("$ {title}")
                                } else {
                                    title.clone()
                                };
                            let mut row = h_flex()
                                .w_full()
                                .min_w_0()
                                .px(px(8.0))
                                .py(px(3.5))
                                .gap(px(6.0))
                                .items_center()
                                .rounded(px(5.0))
                                .bg(t.bg_editor)
                                .border_1()
                                .border_color(if *is_error {
                                    t.accent_danger
                                } else {
                                    t.border_hairline
                                })
                                .child(
                                    div()
                                        .size(px(6.0))
                                        .rounded(px(3.0))
                                        .flex_shrink_0()
                                        .bg(meta.dot_color),
                                )
                                .child(
                                    svg()
                                        .path(meta.svg_path)
                                        .size(px(12.0))
                                        .flex_shrink_0()
                                        .text_color(meta.accent),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(meta.accent)
                                        .flex_shrink_0()
                                        .child(meta.verb),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .when(meta.is_mono_target, |el| el.font_family(mono_font))
                                        .text_size(px(10.5))
                                        .text_color(t.text_primary)
                                        .child(display_title),
                                );
                            if *is_error || !*completed {
                                row = row.child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(meta.dot_color)
                                        .flex_shrink_0()
                                        .child(if *is_error { "Error" } else { "Running…" }),
                                );
                            }
                            feed = feed.child(row);
                        }
                        _ => {}
                    }
                }
            }
            if let Some(perm) = ws.current_run().pending_permissions.first() {
                let req_allow = ws.current_run().approval_id(&perm.request_id);
                let req_deny = ws.current_run().approval_id(&perm.request_id);
                feed = feed.child(
                    v_flex()
                        .w_full()
                        .p(px(8.0))
                        .rounded(px(6.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.accent_secondary)
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.accent_secondary)
                                .child(format!("Approval: {}", perm.tool_name)),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .px(px(9.0))
                                        .py(px(3.0))
                                        .rounded(px(4.0))
                                        .bg(t.accent_emerald)
                                        .cursor_pointer()
                                        .text_size(px(11.0))
                                        .text_color(t.bg_void)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.respond_pending_permission(&req_allow, true);
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Allow")),
                                )
                                .child(
                                    div()
                                        .px(px(9.0))
                                        .py(px(3.0))
                                        .rounded(px(4.0))
                                        .bg(t.bg_panel)
                                        .border_1()
                                        .border_color(t.border_subtle)
                                        .cursor_pointer()
                                        .text_size(px(11.0))
                                        .text_color(t.text_secondary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                this.respond_pending_permission(&req_deny, false);
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Deny")),
                                ),
                        ),
                );
            }
            right_pane = right_pane.child(feed);
            row = row.child(right_pane);
        }
    } else if !chat_artifacts.is_empty() {
        let mut arts_pane = v_flex()
            .w(px(240.0))
            .h_full()
            .bg(t.bg_panel)
            .border_l_1()
            .border_color(t.border_hairline)
            .p(px(10.0))
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_secondary)
                    .child(format!("CHAT ARTIFACTS ({})", chat_artifacts.len())),
            );
        for (name, p) in chat_artifacts.into_iter().take(16) {
            arts_pane = arts_pane.child(
                div()
                    .w_full()
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(5.0))
                    .bg(t.bg_elevated)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_popover))
                    .text_size(px(11.5))
                    .text_color(t.text_primary)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.open_chat_artifact_in_pane(p.clone());
                            cx.notify();
                        }),
                    )
                    .child(format!("📄 {name}")),
            );
        }
        row = row.child(arts_pane);
    }

    row
}

pub fn render_command_palette_overlay(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let items = ws.palette.compute_items(&ws.keymap);
    let q_now = ws.palette.raw_query.as_str();
    let active_mode = if q_now.starts_with('>') {
        0u8
    } else if q_now.starts_with('@') {
        2u8
    } else if q_now.starts_with(':') {
        3u8
    } else {
        1u8
    };

    let mut mode_chips = h_flex()
        .w_full()
        .px(px(12.0))
        .py(px(6.0))
        .gap(px(6.0))
        .border_b_1()
        .border_color(t.border_hairline)
        .items_center();
    for (idx, lbl, pref) in [
        (0u8, "> Commands", ">"),
        (1u8, "Files", ""),
        (2u8, "@ Symbols", "@"),
        (3u8, ": Go to Line", ":"),
    ] {
        let on = active_mode == idx;
        mode_chips = mode_chips.child(
            div()
                .h(px(22.0))
                .px(px(8.0))
                .rounded(px(4.0))
                .bg(if on { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if on { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(11.0))
                .text_color(if on { palette.primary } else { t.text_secondary })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.open_command_palette(pref);
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let visible_count = items.len().min(80);
    let palette_list_h = ((visible_count as f32) * 34.0 + 4.0).clamp(68.0, 380.0);
    let mut list = v_flex()
        .id("command-palette-scroll")
        .w_full()
        .h(px(palette_list_h))
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&ws.palette_scroll_handle);
    for (idx, item) in items.iter().take(80).enumerate() {
        let selected = idx == ws.palette.selected_index;
        let item_c = item.clone();
        list = list.child(
            h_flex()
                .w_full()
                .h(px(34.0))
                .flex_shrink_0()
                .px(px(12.0))
                .justify_between()
                .items_center()
                .bg(if selected { palette.subtle_bg } else { t.bg_panel })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.execute_palette_item(&item_c, cx);
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .min_w_0()
                        .flex_1()
                        .overflow_hidden()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .whitespace_nowrap()
                                .child(item.title.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(item.subtitle.clone()),
                        ),
                )
                .when_some(item.shortcut.clone(), |row, sc| row.child(kbd_badge(&sc, t))),
        );
    }

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
            cx.stop_propagation();
        }))
        .flex()
        .items_start()
        .justify_center()
        .pt(px(56.0))
        .bg(gpui::rgba(0x050507AA))
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.palette.open = false;
                this.input_target = InputTarget::None;
                cx.notify();
            }),
        )
        .child(
            v_flex()
                .w(px(660.0))
                .rounded(px(10.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(palette.primary)
                .overflow_hidden()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                    cx.stop_propagation();
                })
                .child(
                    h_flex()
                        .h(px(44.0))
                        .w_full()
                        .px(px(14.0))
                        .gap(px(10.0))
                        .items_center()
                        .border_b_1()
                        .border_color(t.border_hairline)
                        .child(
                            svg()
                                .path("fluxicon/search.svg")
                                .size(px(16.0))
                                .text_color(palette.primary),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(13.5))
                                .text_color(t.text_primary)
                                .child(if ws.palette.raw_query.is_empty() {
                                    "│ Type a file name, > command, @ symbol, or : line...".to_string()
                                } else {
                                    format!("{}│", ws.palette.raw_query)
                                }),
                        )
                        .child(kbd_badge("Esc", t)),
                )
                .child(mode_chips)
                .child(list),
        )
}

/// Upward Floating Composer Dropdown Popover (anchored cleanly right ABOVE the clicked pill!):
/// Dynamically adapts Provider list, Permission modes, Synced Models, and Effort levels per agent!
pub fn render_composer_popup_overlay(
    ws: &NakrothRootWindow,
    viewport_w: f32,
    viewport_h: f32,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let Some((kind, anchor_x, anchor_y)) = ws.composer_popup else {
        return div();
    };

    let menu_w = match kind {
        ComposerPopupKind::Provider => 270.0_f32,
        ComposerPopupKind::Permission => 220.0_f32,
        ComposerPopupKind::Model => 420.0_f32,
        ComposerPopupKind::Effort => 168.0_f32,
    };
    let vw = viewport_w.max(640.0);
    let vh = viewport_h.max(480.0);
    let left_pos = (anchor_x - 16.0).max(52.0).min((vw - menu_w - 14.0).max(52.0));
    let bottom_pos = (vh - anchor_y + 18.0).clamp(58.0, (vh - 120.0).max(60.0));

    let palette = ws.project_palette();
    let mut rows_col = v_flex().w_full().p(px(6.0)).gap(px(3.0));
    let popup_header: Option<(String, String)> = None;

    match kind {
        ComposerPopupKind::Provider => {
            let cur_prov = &ws.current_thread().provider;
            let mut has_any = false;
            for entry in ws.synced_providers.iter().filter(|p| {
                let key = acp_client::sync::agent_key_for_provider(&p.kind);
                p.installed && !ws.settings.disabled_agents.iter().any(|d| d == key)
            }) {
                has_any = true;
                let selected = &entry.kind == cur_prov;
                let target_kind = entry.kind.clone();
                rows_col = rows_col.child(
                    h_flex()
                        .h(px(34.0))
                        .flex_shrink_0()
                        .w_full()
                        .px(px(10.0))
                        .gap(px(9.0))
                        .rounded(px(6.0))
                        .bg(if selected { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_popover } })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .items_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.sync_provider_environment(target_kind.clone());
                                cx.notify();
                            }),
                        )
                        .child(crate::settings_agents::render_colored_agent_logo(&entry.kind, 20.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(12.5))
                                .text_color(if selected { t.text_primary } else { t.text_secondary })
                                .child(entry.display_name.clone()),
                        )
                        .child(
                            div()
                                .w(px(14.0))
                                .text_size(px(11.5))
                                .text_color(palette.primary)
                                .child(if selected { "✓" } else { "" }),
                        ),
                );
            }
            if !ws.settings.saved_connections.is_empty() {
                has_any = true;
                rows_col = rows_col.child(
                    div()
                        .flex_shrink_0()
                        .px(px(10.0))
                        .pt(px(8.0))
                        .pb(px(3.0))
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("BYOK CONNECTIONS")),
                );
                for conn in &ws.settings.saved_connections {
                    let cid = conn.id.clone();
                    let target_kind = AgentProviderKind::NativeCustomOpenAiCompatible {
                        base_url: cid.clone(),
                    };
                    let selected = cur_prov == &target_kind;
                    let first_model = conn
                        .fetched_models
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "Default".to_string());
                    let all_models = conn.fetched_models.clone();
                    let cname = conn.name.clone();
                    rows_col = rows_col.child(
                        h_flex()
                            .h(px(34.0))
                            .flex_shrink_0()
                            .w_full()
                            .px(px(10.0))
                            .gap(px(9.0))
                            .rounded(px(6.0))
                            .bg(if selected { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_popover } })
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .items_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.sync_provider_environment(target_kind.clone());
                                    this.current_thread_mut().model_id = first_model.clone();
                                    this.synced_models = all_models
                                        .iter()
                                        .map(|m| acp_client::sync::SyncedModelOption {
                                            id: m.clone(),
                                            label: m.clone(),
                                            description: Some(cname.clone()),
                                            provider: target_kind.clone(),
                                        })
                                        .collect();
                                    this.composer_model_scroll = 0;
                                    this.sync_current_thread_to_pool();
                                    cx.notify();
                                }),
                            )
                            .child(crate::settings_agents::render_connection_template_logo(
                                &conn.template_id,
                                18.0,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(12.5))
                                    .text_color(if selected { t.text_primary } else { t.text_secondary })
                                    .child(conn.name.clone()),
                            )
                            .child(
                                div()
                                    .w(px(14.0))
                                    .text_size(px(11.5))
                                    .text_color(palette.primary)
                                    .child(if selected { "✓" } else { "" }),
                            ),
                    );
                }
            }
            if !has_any {
                rows_col = rows_col.child(
                    div()
                        .flex_shrink_0()
                        .px(px(10.0))
                        .py(px(8.0))
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child(i18n::tr("Enable an agent in Settings -> AI Agents or add a BYOK key in Connections.")),
                );
            }
        }
        ComposerPopupKind::Permission => {
            let cur_th = ws.current_thread();
            let caps = provider_capabilities(&cur_th.provider);
            for opt in caps.permissions {
                let selected = opt.policy == cur_th.policy;
                let pol = opt.policy;
                rows_col = rows_col.child(
                    h_flex()
                        .h(px(32.0))
                        .flex_shrink_0()
                        .w_full()
                        .px(px(10.0))
                        .rounded(px(6.0))
                        .bg(if selected { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_popover } })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .items_center()
                        .justify_between()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.current_thread_mut().policy = pol;
                                this.composer_popup = None;
                                this.sync_current_thread_to_pool();
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(if selected { t.text_primary } else { t.text_secondary })
                                .child(opt.label),
                        )
                        .child(
                            div()
                                .w(px(14.0))
                                .text_size(px(11.5))
                                .text_color(palette.primary)
                                .child(if selected { "✓" } else { "" }),
                        ),
                );
            }
        }
        ComposerPopupKind::Model => {
            let cur_provider = ws.current_thread().provider.clone();
            let cur_model = ws.current_thread().model_id.clone();
            let q = ws.model_picker_search.trim().to_ascii_lowercase();
            let caps = provider_capabilities(&cur_provider);

            // Build filtered per-provider model groups (Favorites first if pinned)
            let mut groups: Vec<(String, Vec<&acp_client::sync::SyncedModelOption>)> = Vec::new();
            let favs: Vec<&acp_client::sync::SyncedModelOption> = ws
                .synced_models
                .iter()
                .filter(|m| {
                    let key = if m.id.is_empty() { &m.label } else { &m.id };
                    ws.favorite_models.iter().any(|f| f == key)
                })
                .filter(|m| {
                    q.is_empty()
                        || m.label.to_ascii_lowercase().contains(&q)
                        || m.id.to_ascii_lowercase().contains(&q)
                        || m.description.as_deref().unwrap_or("").to_ascii_lowercase().contains(&q)
                })
                .collect();
            if !favs.is_empty() {
                groups.push(("★ Favorites".to_string(), favs));
            }
            for m in &ws.synced_models {
                let grp_name = m
                    .description
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Models")
                    .to_string();
                if !q.is_empty()
                    && !m.label.to_ascii_lowercase().contains(&q)
                    && !m.id.to_ascii_lowercase().contains(&q)
                    && !grp_name.to_ascii_lowercase().contains(&q)
                {
                    continue;
                }
                if let Some((_, list)) = groups.iter_mut().find(|(g, _)| g == &grp_name) {
                    list.push(m);
                } else {
                    groups.push((grp_name, vec![m]));
                }
            }

            // Agent Lock: once a task has started (!blocks.is_empty()), lock CLI Agent switching to protect session state;
            // model switching within the active Agent remains 100% free!
            let agent_locked = !ws.current_thread().blocks.is_empty();

            // Left slim rail: Nakroth Agent + BYOK Connections Switcher (zero-blue, obsidian + crimson blade)
            let mut left_rail = v_flex()
                .id("composer-model-matrix-agents")
                .w(px(164.0))
                .h_full()
                .flex_shrink_0()
                .overflow_y_scroll()
                .p(px(6.0))
                .gap(px(2.0))
                .border_r_1()
                .border_color(t.border_hairline)
                .bg(t.bg_panel)
                .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
                    cx.stop_propagation();
                }));
            if agent_locked {
                left_rail = left_rail.child(
                    v_flex()
                        .w_full()
                        .mb(px(4.0))
                        .p(px(6.0))
                        .gap(px(4.0))
                        .rounded(px(5.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_hairline)
                        .child(
                            div()
                                .text_size(px(9.0))
                                .text_color(t.accent_secondary)
                                .child(i18n::tr("Agent locked to task")),
                        )
                        .child(
                            div()
                                .text_size(px(8.5))
                                .text_color(t.text_muted)
                                .child(i18n::tr("Model switch is free. Start New Task to switch Agent.")),
                        ),
                );
            }
            for prov in &ws.synced_providers {
                if !prov.installed && prov.kind != cur_provider {
                    continue;
                }
                let key = acp_client::sync::agent_key_for_provider(&prov.kind);
                if ws.settings.disabled_agents.iter().any(|d| d == key) && prov.kind != cur_provider {
                    continue;
                }
                let is_active = prov.kind == cur_provider;
                let blocked_by_lock = agent_locked && !is_active;
                let pk = prov.kind.clone();
                let orig_x = anchor_x;
                let orig_y = anchor_y;
                left_rail = left_rail.child(
                    h_flex()
                        .h(px(30.0))
                        .flex_shrink_0()
                        .w_full()
                        .px(px(8.0))
                        .gap(px(7.0))
                        .rounded(px(6.0))
                        .bg(if is_active { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                        .border_1()
                        .border_color(if is_active { palette.primary } else { Rgba { a: 0.0, ..t.bg_panel } })
                        .when(blocked_by_lock, |el| el.opacity(0.45))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .items_center()
                        .overflow_hidden()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                if blocked_by_lock {
                                    let msg = "Agent terkunci di task aktif — klik New Task untuk ganti Agent AI".to_string();
                                    this.ai_done_toast = Some((msg.clone(), std::time::Instant::now()));
                                    this.settings_status_toast = msg;
                                    cx.notify();
                                    return;
                                }
                                this.sync_provider_environment(pk.clone());
                                this.composer_popup = Some((ComposerPopupKind::Model, orig_x, orig_y));
                                this.composer_model_scroll = 0;
                                this.model_picker_search.clear();
                                this.input_target = InputTarget::ModelPickerSearch;
                                cx.notify();
                            }),
                        )
                        .child(crate::settings_agents::render_colored_agent_logo(&prov.kind, 15.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.5))
                                .text_color(if is_active { t.text_primary } else { t.text_secondary })
                                .child(prov.display_name.clone()),
                        ),
                );
            }
            if !ws.settings.saved_connections.is_empty() {
                left_rail = left_rail.child(
                    div()
                        .flex_shrink_0()
                        .px(px(8.0))
                        .pt(px(8.0))
                        .pb(px(3.0))
                        .text_size(px(9.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.text_muted)
                        .child(i18n::tr("BYOK CONNECTIONS")),
                );
                let is_byok_active = matches!(
                    cur_provider,
                    AgentProviderKind::NativeCustomOpenAiCompatible { .. }
                );
                for conn in &ws.settings.saved_connections {
                    let target_kind = AgentProviderKind::NativeCustomOpenAiCompatible {
                        base_url: conn.id.clone(),
                    };
                    let is_active = cur_provider == target_kind;
                    // BYOK connections are stateless HTTP/SSE: allow switching freely between any BYOK connections mid-thread!
                    let blocked_by_lock = agent_locked && !is_active && !is_byok_active;
                    let first_model = conn
                        .fetched_models
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "Default".to_string());
                    let all_models = conn.fetched_models.clone();
                    let cname = conn.name.clone();
                    let orig_x = anchor_x;
                    let orig_y = anchor_y;
                    left_rail = left_rail.child(
                        h_flex()
                            .h(px(30.0))
                            .flex_shrink_0()
                            .w_full()
                            .px(px(8.0))
                            .gap(px(7.0))
                            .rounded(px(6.0))
                            .bg(if is_active { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_panel } })
                            .border_1()
                            .border_color(if is_active { palette.primary } else { Rgba { a: 0.0, ..t.bg_panel } })
                            .when(blocked_by_lock, |el| el.opacity(0.45))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .items_center()
                            .overflow_hidden()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    if blocked_by_lock {
                                        let msg = "Agent terkunci di task aktif — klik New Task untuk ganti Agent AI".to_string();
                                        this.ai_done_toast = Some((msg.clone(), std::time::Instant::now()));
                                        this.settings_status_toast = msg;
                                        cx.notify();
                                        return;
                                    }
                                    this.sync_provider_environment(target_kind.clone());
                                    this.current_thread_mut().model_id = first_model.clone();
                                    this.synced_models = all_models
                                        .iter()
                                        .map(|m| acp_client::sync::SyncedModelOption {
                                            id: m.clone(),
                                            label: m.clone(),
                                            description: Some(cname.clone()),
                                            provider: target_kind.clone(),
                                        })
                                        .collect();
                                    this.composer_popup = Some((ComposerPopupKind::Model, orig_x, orig_y));
                                    this.composer_model_scroll = 0;
                                    this.model_picker_search.clear();
                                    this.input_target = InputTarget::ModelPickerSearch;
                                    this.sync_current_thread_to_pool();
                                    cx.notify();
                                }),
                            )
                            .child(crate::settings_agents::render_connection_template_logo(
                                &conn.template_id,
                                15.0,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(11.5))
                                    .text_color(if is_active { t.text_primary } else { t.text_secondary })
                                    .child(conn.name.clone()),
                            ),
                    );
                }
            }

            // Right pane: Live search bar + provider-grouped model list + segmented effort bar
            let search_focused = ws.input_target == InputTarget::ModelPickerSearch;
            let search_bar = h_flex()
                .w_full()
                .h(px(34.0))
                .px(px(10.0))
                .gap(px(6.0))
                .items_center()
                .border_b_1()
                .border_color(if search_focused { palette.primary } else { t.border_hairline })
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.input_target = InputTarget::ModelPickerSearch;
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("fluxicon/search.svg")
                        .size(px(12.0))
                        .text_color(t.text_muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .rounded(px(3.0))
                        .when(search_focused && ws.input_all_selected && !ws.model_picker_search.is_empty(), |el| {
                            el.px(px(3.0)).bg(gpui::rgba(0xdc262655))
                        })
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(11.5))
                        .text_color(if ws.model_picker_search.is_empty() {
                            t.text_muted
                        } else {
                            t.text_primary
                        })
                        .child(if ws.model_picker_search.is_empty() {
                            format!("Search {} models or providers...", ws.synced_models.len())
                        } else {
                            format!("{}{}", ws.model_picker_search, if search_focused { "│" } else { "" })
                        }),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.5))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_hairline)
                        .cursor_pointer()
                        .hover(|s| s.border_color(palette.primary))
                        .text_size(px(10.0))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                let cur_prov = this.current_thread().provider.clone();
                                if let AgentProviderKind::NativeCustomOpenAiCompatible { ref base_url } = cur_prov {
                                    if let Some(conn) = this
                                        .settings
                                        .saved_connections
                                        .iter()
                                        .find(|c| &c.id == base_url)
                                        .cloned()
                                    {
                                        this.synced_models = conn
                                            .fetched_models
                                            .iter()
                                            .map(|m| acp_client::sync::SyncedModelOption {
                                                id: m.clone(),
                                                label: m.clone(),
                                                description: Some(conn.name.clone()),
                                                provider: cur_prov.clone(),
                                            })
                                            .collect();
                                    }
                                } else {
                                    this.refresh_synced_sessions();
                                }
                                let msg = format!("Refreshed {} models", this.synced_models.len());
                                this.ai_done_toast = Some((msg.clone(), std::time::Instant::now()));
                                this.settings_status_toast = msg;
                                cx.notify();
                            }),
                        )
                        .child(i18n::tr("↻ Refresh")),
                );

            let mut model_rows = v_flex().w_full().p(px(6.0)).gap(px(2.0));
            let typed_custom = ws.model_picker_search.trim().to_string();
            let has_exact_custom = !typed_custom.is_empty()
                && ws
                    .synced_models
                    .iter()
                    .any(|m| m.id.eq_ignore_ascii_case(&typed_custom) || m.label.eq_ignore_ascii_case(&typed_custom));
            if !typed_custom.is_empty() && !has_exact_custom {
                let custom_id = typed_custom.clone();
                model_rows = model_rows.child(
                    h_flex()
                        .h(px(30.0))
                        .flex_shrink_0()
                        .w_full()
                        .px(px(8.0))
                        .gap(px(6.0))
                        .rounded(px(6.0))
                        .bg(palette.subtle_bg)
                        .border_1()
                        .border_color(palette.primary)
                        .cursor_pointer()
                        .items_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.select_synced_model(&custom_id);
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .child(format!("+ Use custom model \"{typed_custom}\"")),
                        ),
                );
            }
            let show_headers = groups.len() >= 2;
            if groups.is_empty() {
                model_rows = model_rows.child(
                    div()
                        .px(px(10.0))
                        .py(px(12.0))
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child(i18n::tr("No matching models found.")),
                );
            } else {
                for (grp_label, items) in groups {
                    if show_headers {
                        model_rows = model_rows.child(
                            h_flex()
                                .flex_shrink_0()
                                .w_full()
                                .px(px(8.0))
                                .pt(px(7.0))
                                .pb(px(3.0))
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_muted)
                                        .child(grp_label.to_uppercase()),
                                )
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(t.text_muted)
                                        .child(format!("{}", items.len())),
                                ),
                        );
                    }
                    for m in items {
                        let key = if m.id.is_empty() { m.label.clone() } else { m.id.clone() };
                        let selected = m.label == cur_model || (!m.id.is_empty() && m.id == cur_model);
                        let is_fav = ws.favorite_models.iter().any(|f| f == &key);
                        let chosen = key.clone();
                        let fav_key = key.clone();
                        model_rows = model_rows.child(
                            h_flex()
                                .h(px(30.0))
                                .flex_shrink_0()
                                .w_full()
                                .px(px(8.0))
                                .gap(px(6.0))
                                .rounded(px(6.0))
                                .bg(if selected { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_popover } })
                                .cursor_pointer()
                                .hover(|s| s.bg(t.bg_elevated))
                                .items_center()
                                .overflow_hidden()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.select_synced_model(&chosen);
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(11.5))
                                        .text_color(if selected { t.text_primary } else { t.text_secondary })
                                        .child(m.label.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(16.0))
                                        .flex_shrink_0()
                                        .text_size(px(11.0))
                                        .text_color(if is_fav { palette.primary } else { t.text_muted })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.toggle_favorite_model(&fav_key);
                                                cx.notify();
                                            }),
                                        )
                                        .child(if is_fav { "★" } else { "☆" }),
                                )
                                .child(
                                    div()
                                        .w(px(12.0))
                                        .flex_shrink_0()
                                        .text_size(px(11.0))
                                        .text_color(palette.primary)
                                        .child(if selected { "✓" } else { "" }),
                                ),
                        );
                    }
                }
            }

            let mut right_pane = v_flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .min_h_0()
                .child(search_bar)
                .child(
                    div()
                        .id("composer-model-matrix-scroll")
                        .flex_1()
                        .w_full()
                        .min_h_0()
                        .overflow_y_scroll()
                        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
                            cx.stop_propagation();
                        }))
                        .child(model_rows),
                );

            // Segmented Abyssal Crimson effort strip at the bottom (original Nakroth style)
            if !caps.effort_levels.is_empty() {
                let mut effort_bar = h_flex()
                    .w_full()
                    .p(px(6.0))
                    .gap(px(4.0))
                    .border_t_1()
                    .border_color(t.border_hairline)
                    .items_center();
                for lvl in caps.effort_levels {
                    let is_cur = lvl == ws.effort_level;
                    let lvl_c = lvl.clone();
                    effort_bar = effort_bar.child(
                        div()
                            .flex_1()
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.0))
                            .bg(if is_cur { palette.primary } else { t.bg_elevated })
                            .cursor_pointer()
                            .text_size(px(10.5))
                            .text_color(if is_cur { t.text_on_accent } else { t.text_secondary })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.effort_level = lvl_c.clone();
                                    this.current_thread_mut().effort_preset = lvl_c.clone();
                                    this.sync_current_thread_to_pool();
                                    cx.notify();
                                }),
                            )
                            .child(lvl),
                    );
                }
                right_pane = right_pane.child(effort_bar);
            }

            let matrix_w = 486.0_f32;
            let matrix_h = 376.0_f32;
            let matrix_left = (anchor_x - 140.0).clamp(12.0, (vw - matrix_w - 14.0).max(12.0));
            let matrix_bottom = bottom_pos.clamp(56.0, (vh - matrix_h - 44.0).max(56.0));
            return div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
                    cx.stop_propagation();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.composer_popup = None;
                        this.model_picker_search.clear();
                        this.input_target = InputTarget::AiComposer;
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .absolute()
                        .left(px(matrix_left))
                        .bottom(px(matrix_bottom))
                        .w(px(matrix_w))
                        .h(px(matrix_h))
                        .rounded(px(10.0))
                        .bg(t.bg_popover)
                        .border_1()
                        .border_color(t.border_subtle)
                        .overflow_hidden()
                        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
                            cx.stop_propagation();
                        }))
                        .on_mouse_down(MouseButton::Left, cx.listener(|_this, _ev, _win, cx| {
                            cx.stop_propagation();
                        }))
                        .child(left_rail)
                        .child(right_pane),
                );
        }
        ComposerPopupKind::Effort => {
            let caps = provider_capabilities(&ws.current_thread().provider);
            for lvl in caps.effort_levels {
                let selected = lvl == ws.effort_level;
                let lvl_c = lvl.clone();
                rows_col = rows_col.child(
                    h_flex()
                        .h(px(32.0))
                        .flex_shrink_0()
                        .w_full()
                        .px(px(10.0))
                        .rounded(px(6.0))
                        .bg(if selected { t.bg_elevated } else { Rgba { a: 0.0, ..t.bg_popover } })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .items_center()
                        .justify_between()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                this.effort_level = lvl_c.clone();
                                this.current_thread_mut().effort_preset = lvl_c.clone();
                                this.composer_popup = None;
                                this.sync_current_thread_to_pool();
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(if selected { t.text_primary } else { t.text_secondary })
                                .child(lvl),
                        )
                        .child(
                            div()
                                .w(px(14.0))
                                .text_size(px(11.5))
                                .text_color(palette.primary)
                                .child(if selected { "✓" } else { "" }),
                        ),
                );
            }
        }
    }

    let popup_h = match kind {
        ComposerPopupKind::Permission => 168.0,
        ComposerPopupKind::Effort => 188.0,
        _ => 320.0,
    };
    let scroll_viewport = v_flex()
        .id("composer-popup-scroll")
        .w_full()
        .h(px(popup_h))
        .min_h_0()
        .overflow_y_scroll()
        .child(rows_col);

    let mut card = v_flex()
        .absolute()
        .left(px(left_pos))
        .bottom(px(bottom_pos))
        .w(px(menu_w))
        .rounded(px(10.0))
        .bg(t.bg_popover)
        .border_1()
        .border_color(t.border_subtle)
        .overflow_hidden()
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
            cx.stop_propagation();
        }))
        .on_mouse_down(MouseButton::Left, cx.listener(|_this, _ev, _win, cx| {
            cx.stop_propagation();
        }));
    if let Some((hdr_left, hdr_right)) = popup_header {
        card = card.child(
            h_flex()
                .w_full()
                .h(px(30.0))
                .flex_shrink_0()
                .px(px(12.0))
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(t.border_hairline)
                .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(hdr_left))
                .child(div().text_size(px(10.5)).text_color(t.text_muted).child(hdr_right)),
        );
    }
    let card = card.child(scroll_viewport);

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
            cx.stop_propagation();
        }))
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.composer_popup = None;
                cx.notify();
            }),
        )
        .child(card.occlude())
}

/// Centered, Draggable, Zero-Dim Thread History & Synced CLI Past Conversations Palette:
/// Shows `Threads in this project` + `Agent's past conversations` with provider filter pills,
/// live search, drag-to-move header, and crystal-clear un-dimmed background.
pub(super) fn history_matches(ws: &NakrothRootWindow) -> (Vec<(usize, &agent_panel::chat::AgentThread)>, Vec<&acp_client::sync::SyncedPastSession>) {
    let q = ws.thread_history_query.trim().to_ascii_lowercase();
    let cur_filter = ws.v114.thread_history_filter.clone();
    let pool = if ws.is_chat_pool_active() { &ws.chat_threads } else { &ws.ai_threads };
    let local_matches: Vec<(usize, &agent_panel::chat::AgentThread)> = pool
        .iter()
        .enumerate()
        .filter(|(_, th)| {
            let f_ok = cur_filter.is_empty()
                || cur_filter == "All"
                || cur_filter == "Project"
                || provider_short_label(&th.provider).eq_ignore_ascii_case(&cur_filter);
            let q_ok = q.is_empty()
                || th.title.to_ascii_lowercase().contains(&q)
                || th.blocks.iter().any(|b| match b {
                    TranscriptBlock::UserBubble { text, .. }
                    | TranscriptBlock::AssistantMarkdown { text, .. } => {
                        text.to_ascii_lowercase().contains(&q)
                    }
                    _ => false,
                });
            f_ok && q_ok
        })
        .collect();

    // Prioritize sessions matching the active provider, then include other synced CLI sessions
    let mut past_matches: Vec<&acp_client::sync::SyncedPastSession> = ws
        .synced_past_sessions
        .iter()
        .filter(|s| {
            let f_ok = match cur_filter.as_str() {
                "" | "All" => true,
                "Project" => s.is_current_project,
                other => provider_short_label(&s.provider).eq_ignore_ascii_case(other),
            };
            let q_ok = q.is_empty()
                || s.title.to_ascii_lowercase().contains(&q)
                || s.cwd.to_string_lossy().to_ascii_lowercase().contains(&q);
            f_ok && q_ok
        })
        .collect();
    past_matches.sort_by(|a, b| {
        let a_same = a.provider == ws.current_thread().provider;
        let b_same = b.provider == ws.current_thread().provider;
        b_same
            .cmp(&a_same)
            .then_with(|| b.is_current_project.cmp(&a.is_current_project))
            .then_with(|| b.updated_at_epoch_secs.cmp(&a.updated_at_epoch_secs))
    });
    past_matches.truncate(45);

    (local_matches, past_matches)
}

pub fn render_thread_history_modal(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let cur_filter = ws.v114.thread_history_filter.clone();

    let modal_w: f32 = 620.0;
    let modal_h_est: f32 = 540.0;
    let vw = ws.last_viewport_w.max(720.0);
    let vh = ws.last_viewport_h.max(600.0);
    let default_x = ((vw - modal_w) * 0.5).max(16.0);
    let default_y = ((vh - modal_h_est) * 0.40).max(46.0);
    let (pos_x, pos_y) = ws.v114.thread_history_pos.unwrap_or((default_x, default_y));
    let pos_x = pos_x.clamp(12.0, (vw - modal_w - 12.0).max(12.0));
    let pos_y = pos_y.clamp(38.0, (vh - 140.0).max(38.0));
    let is_moved = ws.v114.thread_history_pos.is_some();

    let (local_matches, past_matches) = history_matches(ws);

    // Collect distinct provider labels for quick filter pills
    let mut prov_pills: Vec<String> = Vec::new();
    for s in &ws.synced_past_sessions {
        let lbl = provider_short_label(&s.provider).to_string();
        if !prov_pills.iter().any(|p| p.eq_ignore_ascii_case(&lbl)) {
            prov_pills.push(lbl);
        }
    }

    let total_shown = local_matches.len() + past_matches.len();

    let make_filter_pill = |lbl: String, key: String, active: bool, cx: &mut Context<NakrothRootWindow>| {
        div()
            .px(px(8.0))
            .py(px(2.5))
            .rounded(px(5.0))
            .bg(if active { palette.subtle_bg } else { t.bg_editor })
            .border_1()
            .border_color(if active { palette.primary } else { t.border_hairline })
            .cursor_pointer()
            .text_size(px(10.0))
            .text_color(if active { t.text_primary } else { t.text_muted })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    cx.stop_propagation();
                    this.v114.thread_history_filter = key.clone();
                    this.thread_history_selected = 0;
                    cx.notify();
                }),
            )
            .child(lbl)
    };

    let mut filter_bar = h_flex()
        .w_full()
        .px(px(12.0))
        .py(px(6.0))
        .gap(px(5.0))
        .flex_wrap()
        .items_center()
        .border_b_1()
        .border_color(t.border_hairline)
        .child(make_filter_pill(
            i18n::tr("All"),
            "All".into(),
            cur_filter.is_empty() || cur_filter == "All",
            cx,
        ))
        .child(make_filter_pill(
            i18n::tr("This Project"),
            "Project".into(),
            cur_filter == "Project",
            cx,
        ));
    for pl in &prov_pills {
        let act = cur_filter.eq_ignore_ascii_case(pl);
        filter_bar = filter_bar.child(make_filter_pill(pl.clone(), pl.clone(), act, cx));
    }

    let mut content = v_flex()
        .id("thread-history-scroll")
        .w_full()
        .h(px(370.0))
        .min_h_0()
        .px(px(6.0))
        .py(px(6.0))
        .gap(px(2.0))
        .overflow_y_scroll()
        .track_scroll(&ws.thread_history_scroll_handle);
    content = content.child(
        div()
            .px(px(8.0))
            .py(px(4.0))
            .text_size(px(10.5))
            .text_color(t.text_muted)
            .child(format!("{} ({})", i18n::tr("Threads in this project"), local_matches.len())),
    );

    let mut row_cursor: usize = 0;
    for (ti, th) in &local_matches {
        let ti = *ti;
        let selected = row_cursor == ws.thread_history_selected;
        row_cursor += 1;
        let started = format_relative_age(th.started_at_epoch_secs);
        let input = format_relative_age(th.last_input_epoch_secs);
        let tok = agent_panel::format_compact_tokens(th.meter.used_tokens);
        let meta = if th.meter.used_tokens > 0 {
            format!("⎇ {} · Σ {tok} · {input}", ws.git_branch)
        } else {
            format!("started {started}")
        };
        content = content.child(
            h_flex()
                .h(px(32.0))
                .w_full()
                .px(px(10.0))
                .gap(px(8.0))
                .rounded(px(6.0))
                .bg(if selected { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_popover } })
                .hover(|s| s.bg(t.bg_elevated))
                .items_center()
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .gap(px(8.0))
                        .items_center()
                        .cursor_pointer()
                        .overflow_hidden()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                if this.is_chat_pool_active() { this.switch_chat_thread(ti); } else { this.switch_ai_thread(ti); }
                                this.v114.thread_history_drag = None;
                                this.thread_history_open = false;
                                this.input_target = InputTarget::AiComposer;
                                cx.notify();
                            }),
                        )
                        .child(crate::settings_agents::render_colored_agent_logo(
                            &th.provider,
                            18.0,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .child(th.title.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(meta),
                        ),
                )
                .child(
                    div()
                        .px(px(4.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .hover(|s| s.text_color(t.accent_danger))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                if this.is_chat_pool_active() { this.delete_or_close_chat_thread(ti); } else { this.delete_or_close_thread(ti); }
                                cx.notify();
                            }),
                        )
                        .child("×"),
                ),
        );
    }

    let past_section_label = match cur_filter.as_str() {
        "" | "All" => format!("Synced CLI conversations ({})", past_matches.len()),
        "Project" => format!("Past conversations — This Project ({})", past_matches.len()),
        other => format!("Agent's past conversations — {other} ({})", past_matches.len()),
    };
    content = content.child(
        div()
            .px(px(8.0))
            .pt(px(10.0))
            .pb(px(4.0))
            .text_size(px(10.5))
            .text_color(t.text_muted)
            .child(past_section_label),
    );

    if past_matches.is_empty() {
        content = content.child(
            div()
                .px(px(10.0))
                .py(px(10.0))
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .child(i18n::tr("No matching past CLI conversations found.")),
        );
    } else {
        for sess in past_matches {
            let selected = row_cursor == ws.thread_history_selected;
            row_cursor += 1;
            let sess_clone = sess.clone();
            let sid_del = sess.session_id.clone();
            content = content.child(
                h_flex()
                    .h(px(30.0))
                    .w_full()
                    .px(px(10.0))
                    .gap(px(8.0))
                    .rounded(px(6.0))
                    .bg(if selected { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_popover } })
                    .hover(|s| s.bg(t.bg_elevated))
                    .items_center()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .gap(px(8.0))
                            .items_center()
                            .cursor_pointer()
                            .overflow_hidden()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.v114.thread_history_drag = None;
                                    this.resume_past_session(sess_clone.clone());
                                    cx.notify();
                                }),
                            )
                            .child(crate::settings_agents::render_colored_agent_logo(
                                &sess.provider,
                                18.0,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(12.0))
                                    .text_color(t.text_primary)
                                    .child(sess.title.clone()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .whitespace_nowrap()
                                    .child(sess.relative_age.clone()),
                            ),
                    )
                    .child(
                        div()
                            .px(px(4.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .hover(|s| s.text_color(t.accent_danger))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.delete_past_session(&sid_del);
                                    cx.notify();
                                }),
                            )
                            .child("×"),
                    ),
            );
        }
    }

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        // Crystal-clear transparent overlay: ZERO dim, ZERO blur behind Thread History!
        .bg(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
            cx.stop_propagation();
        }))
        .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, cx| {
            if let Some((dx, dy)) = this.v114.thread_history_drag {
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.v114.thread_history_drag = None;
                    cx.notify();
                    return;
                }
                let mx: f32 = ev.position.x.into();
                let my: f32 = ev.position.y.into();
                this.v114.thread_history_pos = Some((mx - dx, my - dy));
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                if this.v114.thread_history_drag.is_some() {
                    this.v114.thread_history_drag = None;
                    cx.notify();
                }
            }),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.v114.thread_history_drag = None;
                this.thread_history_open = false;
                cx.notify();
            }),
        )
        .child(
            v_flex()
                .absolute()
                .left(px(pos_x))
                .top(px(pos_y))
                .w(px(modal_w))
                .max_h(px(560.0))
                .rounded(px(12.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(t.border_subtle)
                .shadow_lg()
                .overflow_hidden()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                    cx.stop_propagation();
                })
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        if this.v114.thread_history_drag.is_some() {
                            this.v114.thread_history_drag = None;
                            cx.notify();
                        }
                    }),
                )
                .child(
                    // Draggable Title Bar
                    h_flex()
                        .h(px(36.0))
                        .w_full()
                        .px(px(12.0))
                        .bg(t.bg_panel)
                        .border_b_1()
                        .border_color(t.border_hairline)
                        .justify_between()
                        .items_center()
                        .cursor_grab()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                                cx.stop_propagation();
                                let mx: f32 = ev.position.x.into();
                                let my: f32 = ev.position.y.into();
                                this.v114.thread_history_drag = Some((mx - pos_x, my - pos_y));
                                cx.notify();
                            }),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child("⋮⋮"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(t.text_primary)
                                        .child(i18n::tr("Thread History")),
                                )
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(1.5))
                                        .rounded(px(99.0))
                                        .bg(t.bg_editor)
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(format!("{total_shown}")),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(3.0))
                                        .rounded(px(5.0))
                                        .bg(palette.subtle_bg)
                                        .border_1()
                                        .border_color(palette.border)
                                        .cursor_pointer()
                                        .text_size(px(10.5))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                if this.is_chat_pool_active() { this.create_new_chat_thread(None); } else { this.create_new_ai_thread(None); }
                                this.v114.thread_history_drag = None;
                                                this.thread_history_open = false;
                                                this.input_target = InputTarget::AiComposer;
                                                cx.notify();
                                            }),
                                        )
                                        .child("+ New"),
                                )
                                .when(is_moved, |el| {
                                    el.child(
                                        div()
                                            .px(px(7.0))
                                            .py(px(3.0))
                                            .rounded(px(5.0))
                                            .bg(t.bg_editor)
                                            .border_1()
                                            .border_color(t.border_hairline)
                                            .cursor_pointer()
                                            .text_size(px(10.0))
                                            .text_color(t.text_muted)
                                            .hover(|s| s.text_color(t.text_primary))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _ev, _win, cx| {
                                                    cx.stop_propagation();
                                                    this.v114.thread_history_pos = None;
                                                    this.v114.thread_history_drag = None;
                                                    cx.notify();
                                                }),
                                            )
                                            .child("Center"),
                                    )
                                })
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(t.bg_elevated))
                                        .text_size(px(12.0))
                                        .text_color(t.text_muted)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.v114.thread_history_drag = None;
                                                this.thread_history_open = false;
                                                cx.notify();
                                            }),
                                        )
                                        .child("×"),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .h(px(38.0))
                        .w_full()
                        .px(px(12.0))
                        .gap(px(8.0))
                        .items_center()
                        .border_b_1()
                        .border_color(t.border_hairline)
                        .child(
                            svg()
                                .path("fluxicon/search.svg")
                                .size(px(14.0))
                                .text_color(t.text_muted),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(12.5))
                                .text_color(if ws.thread_history_query.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .child(if ws.thread_history_query.is_empty() {
                                    "│ Open a past thread or search every thread's messages…".to_string()
                                } else {
                                    format!("{}│", ws.thread_history_query)
                                }),
                        )
                        .when(!ws.thread_history_query.is_empty(), |el| {
                            el.child(
                                div()
                                    .px(px(5.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(t.bg_elevated))
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _ev, _win, cx| {
                                            cx.stop_propagation();
                                            this.thread_history_query.clear();
                                            this.thread_history_selected = 0;
                                            cx.notify();
                                        }),
                                    )
                                    .child("×"),
                            )
                        }),
                )
                .child(filter_bar)
                .child(content)
                .child(
                    h_flex()
                        .h(px(28.0))
                        .w_full()
                        .px(px(12.0))
                        .justify_between()
                        .items_center()
                        .border_t_1()
                        .border_color(t.border_hairline)
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(i18n::tr("↑ ↓ to select · Enter to open · esc to close"))
                        .child("Drag header to move"),
                ),
        )
}

/// Sleek Searchable Top-Left `Switch project…` Dropdown (Package #8):
/// Lists projects with identity dot, path, indented git branch/worktrees, plus `+ Open folder…`.
pub fn render_project_popover(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let q = ws.project_switcher_query.trim().to_ascii_lowercase();

    let mut proj_list = v_flex().w_full().py(px(4.0)).gap(px(2.0));
    for (idx, path) in ws.recent_projects.iter().enumerate() {
        let p_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Project")
            .to_string();
        let p_str = path.to_string_lossy().into_owned();
        if !q.is_empty()
            && !p_name.to_ascii_lowercase().contains(&q)
            && !p_str.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        let is_cur = p_str == ws.project_path;
        let dot_col = ProjectColorPalette::from_kind(ws.rail_color_for(path, idx)).primary;
        let p_clone = path.clone();

        proj_list = proj_list.child(
            h_flex()
                .w_full()
                .h(px(34.0))
                .px(px(10.0))
                .rounded(px(6.0))
                .bg(if is_cur { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_popover } })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .justify_between()
                .items_center()
                .gap(px(8.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.project_menu_open = false;
                        this.input_target = InputTarget::None;
                        this.switch_workspace_root(p_clone.clone());
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .min_w_0()
                        .child(div().size(px(8.0)).rounded(px(4.0)).flex_shrink_0().bg(dot_col))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.text_primary)
                                .whitespace_nowrap()
                                .child(p_name),
                        ),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(p_str),
                ),
        );

        // Indented branch / worktree rows for the active project
        if is_cur {
            proj_list = proj_list.child(
                h_flex()
                    .w_full()
                    .h(px(26.0))
                    .pl(px(26.0))
                    .pr(px(10.0))
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        svg()
                            .path("fluxicon/git-branch.svg")
                            .size(px(12.0))
                            .text_color(palette.primary),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .child(ws.git_branch.clone()),
                    )
                    .child(
                        div()
                            .ml(px(6.0))
                            .text_size(px(10.0))
                            .text_color(t.text_muted)
                            .child(i18n::tr("active")),
                    ),
            );
            for wt in ws.git_worktrees.iter().take(4) {
                if wt.branch != ws.git_branch && !wt.branch.is_empty() {
                    let wt_path = wt.path.clone();
                    proj_list = proj_list.child(
                        h_flex()
                            .w_full()
                            .h(px(26.0))
                            .pl(px(26.0))
                            .pr(px(10.0))
                            .gap(px(6.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .items_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.project_menu_open = false;
                                    this.switch_workspace_root(wt_path.clone());
                                    cx.notify();
                                }),
                            )
                            .child(
                                svg()
                                    .path("fluxicon/git-branch.svg")
                                    .size(px(11.5))
                                    .text_color(t.text_muted),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_secondary)
                                    .child(wt.branch.clone()),
                            ),
                    );
                }
            }
        }
    }

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
            cx.stop_propagation();
        }))
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.project_menu_open = false;
                this.input_target = InputTarget::None;
                cx.notify();
            }),
        )
        .child(
            v_flex()
                .absolute()
                .top(px(40.0))
                .left(px(8.0))
                .w(px(340.0))
                .p(px(8.0))
                .gap(px(6.0))
                .rounded(px(10.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(t.border_subtle)
                .occlude()
                .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                    cx.stop_propagation();
                })
                .child(
                    h_flex()
                        .h(px(32.0))
                        .w_full()
                        .px(px(10.0))
                        .gap(px(8.0))
                        .rounded(px(6.0))
                        .bg(t.bg_editor)
                        .border_1()
                        .border_color(if ws.input_target == InputTarget::ProjectSwitcherSearch {
                            palette.primary
                        } else {
                            t.border_hairline
                        })
                        .items_center()
                        .cursor_text()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.input_target = InputTarget::ProjectSwitcherSearch;
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/search.svg")
                                .size(px(13.0))
                                .text_color(t.text_muted),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(12.0))
                                .text_color(if ws.project_switcher_query.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .child(if ws.project_switcher_query.is_empty() {
                                    "Switch project…".to_string()
                                } else {
                                    format!("{}│", ws.project_switcher_query)
                                }),
                        ),
                )
                .child(proj_list)
                .child(div().h(px(1.0)).w_full().bg(t.border_hairline))
                .child(
                    h_flex()
                        .h(px(32.0))
                        .w_full()
                        .px(px(10.0))
                        .gap(px(8.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .items_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.project_menu_open = false;
                                this.input_target = InputTarget::None;
                                this.open_folder_dialog(cx);
                                cx.notify();
                            }),
                        )
                        .child(
                            svg()
                                .path("fluxicon/folder-open.svg")
                                .size(px(14.0))
                                .text_color(palette.primary),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(i18n::tr("+ Open folder…")),
                        ),
                ),
        )
}

/// Exact Nakroth `[+]` Centered Project Picker Modal (Screenshot 3: `Open or choose a recent project…`).
pub fn render_rail_plus_popover(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let q = ws.project_picker_query.trim().to_ascii_lowercase();

    let filtered_projects: Vec<(usize, std::path::PathBuf)> = ws
        .recent_projects
        .iter()
        .enumerate()
        .filter(|(_, p)| q.is_empty() || p.to_string_lossy().to_ascii_lowercase().contains(&q))
        .map(|(i, p)| (i, p.clone()))
        .collect();

    let action_row = |idx: usize,
                      label: &'static str,
                      on_click: Box<dyn Fn(&mut NakrothRootWindow, &mut Context<NakrothRootWindow>)>| {
        let sel = ws.project_picker_selected == idx;
        h_flex()
            .w_full()
            .h(px(36.0))
            .px(px(14.0))
            .rounded(px(6.0))
            .bg(if sel { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_popover } })
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_elevated))
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    on_click(this, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(if sel { t.text_primary } else { t.text_secondary })
                    .child(label),
            )
    };

    let mut list = v_flex()
        .w_full()
        .p(px(6.0))
        .gap(px(2.0))
        .child(action_row(
            0,
            "Open Folder…",
            Box::new(|this, cx| {
                this.rail_plus_menu_open = false;
                this.input_target = InputTarget::None;
                this.open_folder_dialog(cx);
            }),
        ))
        .child(action_row(
            1,
            "Open File…",
            Box::new(|this, cx| {
                this.rail_plus_menu_open = false;
                this.input_target = InputTarget::None;
                this.open_file_via_dialog(cx);
            }),
        ))
        .child(action_row(
            2,
            "Connect to Remote SSH…",
            Box::new(|this, _cx| {
                this.open_ssh_picker();
            }),
        ));

    for (row_offset, (orig_idx, proj)) in filtered_projects.into_iter().enumerate() {
        let sel = ws.project_picker_selected == 3 + row_offset;
        let p_name = proj
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Workspace")
            .to_string();
        let p_full = proj.display().to_string();
        let dot_col = ProjectColorPalette::from_kind(ws.rail_color_for(&proj, orig_idx)).primary;
        let target_path = proj.clone();

        list = list.child(
            h_flex()
                .w_full()
                .h(px(36.0))
                .px(px(14.0))
                .justify_between()
                .items_center()
                .rounded(px(6.0))
                .bg(if sel { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_popover } })
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.rail_plus_menu_open = false;
                        this.input_target = InputTarget::None;
                        this.switch_workspace_root(target_path.clone());
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .gap(px(9.0))
                        .items_center()
                        .child(div().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(dot_col))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(t.text_primary)
                                .child(p_name),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child(p_full),
                ),
        );
    }

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
            cx.stop_propagation();
        }))
        .bg(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.45 })
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.rail_plus_menu_open = false;
                this.input_target = InputTarget::None;
                cx.notify();
            }),
        )
        .child(
            v_flex()
                .absolute()
                .top(px(64.0))
                .left(px(300.0))
                .w(px(600.0))
                .rounded(px(10.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(t.border_subtle)
                .overflow_hidden()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div().w_full().p(px(10.0)).child(
                        h_flex()
                            .h(px(38.0))
                            .w_full()
                            .px(px(12.0))
                            .gap(px(10.0))
                            .items_center()
                            .rounded(px(8.0))
                            .bg(t.bg_editor)
                            .border_1()
                            .border_color(palette.primary)
                            .child(
                                svg()
                                    .path("fluxicon/search.svg")
                                    .size(px(15.0))
                                    .text_color(t.text_muted),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(13.0))
                                    .text_color(if ws.project_picker_query.is_empty() {
                                        t.text_muted
                                    } else {
                                        t.text_primary
                                    })
                                    .child(if ws.project_picker_query.is_empty() {
                                        "Open or choose a recent project…".to_string()
                                    } else {
                                        format!("{}│", ws.project_picker_query)
                                    }),
                            ),
                    ),
                )
                .child(list),
        )
}

/// Exact Nakroth Left Rail Project Badge Right-Click Context Menu (Screenshot 4):
/// Color swatch grid, `More colors…`, `Open in new window`, `Details…`, `Copy path`, `Copy branch name`, `Remove from rail`.
pub fn render_rail_project_context_menu(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let Some((proj_idx, anchor_y)) = ws.rail_project_ctx else {
        return div();
    };
    let Some(proj_path) = ws.recent_projects.get(proj_idx).cloned() else {
        return div();
    };
    let current_col = ws.rail_color_for(&proj_path, proj_idx);
    let proj_name = proj_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("App")
        .to_string();

    let mut swatches = h_flex().w_full().flex_wrap().gap(px(7.0)).p(px(8.0));
    for &c in ProjectIdentityColor::all() {
        let p = ProjectColorPalette::from_kind(c);
        let active = c == current_col;
        let path_c = proj_path.clone();
        swatches = swatches.child(
            div()
                .size(px(24.0))
                .rounded(px(6.0))
                .bg(p.primary)
                .border_2()
                .border_color(if active { t.text_primary } else { t.bg_popover })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.set_rail_project_color(&path_c, c);
                        this.rail_project_ctx = None;
                        cx.notify();
                    }),
                ),
        );
    }

    let menu_item = |icon: &'static str,
                     label: &'static str,
                     danger: bool,
                     on_click: Box<dyn Fn(&mut NakrothRootWindow, &mut Context<NakrothRootWindow>)>| {
        h_flex()
            .h(px(32.0))
            .w_full()
            .px(px(12.0))
            .gap(px(10.0))
            .rounded(px(5.0))
            .items_center()
            .cursor_pointer()
            .hover(|s| s.bg(t.bg_elevated))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    on_click(this, cx);
                    cx.notify();
                }),
            )
            .child(
                svg()
                    .path(icon)
                    .size(px(14.0))
                    .text_color(if danger { t.accent_danger } else { t.text_muted }),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(if danger { t.accent_danger } else { t.text_primary })
                    .child(label),
            )
    };

    let path_new_win = proj_path.clone();
    let path_details = proj_path.clone();
    let path_copy = proj_path.clone();
    let path_more = proj_path.clone();

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
            cx.stop_propagation();
        }))
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.rail_project_ctx = None;
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.rail_project_ctx = None;
                cx.notify();
            }),
        )
        .child(
            v_flex()
                .absolute()
                .left(px(48.0))
                .top(px((anchor_y - 8.0).max(40.0)))
                .w(px(244.0))
                .p(px(8.0))
                .gap(px(3.0))
                .rounded(px(10.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .occlude()
                .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                    cx.stop_propagation();
                })
                .child(
                    h_flex()
                        .px(px(8.0))
                        .py(px(4.0))
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .child(proj_name),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(i18n::tr("WORKSPACE")),
                        ),
                )
                .child(swatches)
                .child(menu_item(
                    "fluxicon/sparkles.svg",
                    "Cycle accent color",
                    false,
                    Box::new(move |this, _cx| {
                        let all = ProjectIdentityColor::all();
                        let cur = this.rail_color_for(&path_more, proj_idx);
                        let pos = all.iter().position(|c| *c == cur).unwrap_or(0);
                        let next = all[(pos + 1) % all.len()];
                        this.set_rail_project_color(&path_more, next);
                    }),
                ))
                .child(div().my(px(3.0)).h(px(1.0)).w_full().bg(t.border_hairline))
                .child(menu_item(
                    "fluxicon/info.svg",
                    "Details…",
                    false,
                    Box::new(move |this, _cx| {
                        this.project_details_modal = Some(path_details.clone());
                        this.rail_project_ctx = None;
                    }),
                ))
                .child(menu_item(
                    "fluxicon/external-link.svg",
                    "Open in new window",
                    false,
                    Box::new(move |this, _cx| {
                        this.open_project_in_new_window(&path_new_win);
                        this.rail_project_ctx = None;
                    }),
                ))
                .child(menu_item(
                    "fluxicon/copy.svg",
                    "Copy path",
                    false,
                    Box::new(move |this, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                            path_copy.display().to_string(),
                        ));
                        this.rail_project_ctx = None;
                    }),
                ))
                .child(menu_item(
                    "fluxicon/git-branch.svg",
                    "Copy branch name",
                    false,
                    Box::new(|this, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                            this.git_branch.clone(),
                        ));
                        this.rail_project_ctx = None;
                    }),
                ))
                .child(div().my(px(3.0)).h(px(1.0)).w_full().bg(t.border_hairline))
                .child(menu_item(
                    "fluxicon/x.svg",
                    "Remove from rail",
                    true,
                    Box::new(move |this, _cx| {
                        this.remove_rail_project(proj_idx);
                    }),
                )),
        )
}

/// Clean Nakroth Project Details Modal (Package #8).
pub fn render_project_details_modal(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let Some(proj_path) = ws.project_details_modal.clone() else {
        return div();
    };
    let proj_name = proj_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Workspace")
        .to_string();
    let idx = ws
        .recent_projects
        .iter()
        .position(|p| p == &proj_path)
        .unwrap_or(0);
    let dot_col = ProjectColorPalette::from_kind(ws.rail_color_for(&proj_path, idx)).primary;
    let is_current = proj_path.to_string_lossy() == ws.project_path;
    let branch_lbl = if is_current {
        ws.git_branch.clone()
    } else {
        "—".to_string()
    };
    let state_lbl = if ws.current_run().mascot_agent_running && is_current {
        "Workspace · Working"
    } else if !ws.git_changes.is_empty() && is_current {
        "Workspace · Modified"
    } else {
        "Workspace · Ready"
    };
    let thread_count = ws.ai_threads.len();
    let prov_lbl = provider_short_label(&ws.active_thread.provider);
    let total_tok: u64 = ws.ai_threads.iter().map(|th| th.meter.used_tokens).sum();
    let tok_lbl = agent_panel::format_compact_tokens(total_tok);
    let opened_lbl = acp_client::sync::format_relative_age(ws.active_thread.started_at_epoch_secs);
    let last_req = acp_client::sync::format_relative_age(ws.active_thread.last_input_epoch_secs);
    let path_str = proj_path.display().to_string();

    let kv_row = |k: &'static str, v: String| {
        h_flex()
            .w_full()
            .py(px(4.0))
            .gap(px(16.0))
            .items_center()
            .child(
                div()
                    .w(px(124.0))
                    .flex_shrink_0()
                    .text_size(px(12.0))
                    .text_color(t.text_muted)
                    .child(k),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(12.0))
                    .text_color(t.text_primary)
                    .child(v),
            )
    };

    let copy_p = path_str.clone();
    let open_p = path_str.clone();

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
            cx.stop_propagation();
        }))
        .bg(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.52 })
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.project_details_modal = None;
                cx.notify();
            }),
        )
        .child(
            v_flex()
                .w(px(460.0))
                .p(px(18.0))
                .gap(px(8.0))
                .rounded(px(12.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(t.border_subtle)
                .occlude()
                .on_mouse_down(MouseButton::Left, |_ev, _win, cx| cx.stop_propagation())
                .child(
                    h_flex()
                        .w_full()
                        .pb(px(6.0))
                        .gap(px(9.0))
                        .items_center()
                        .child(div().size(px(10.0)).rounded(px(5.0)).bg(dot_col))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .text_color(t.text_primary)
                                .child(proj_name),
                        ),
                )
                .child(kv_row("Kind and state", state_lbl.to_string()))
                .child(kv_row("Branch", branch_lbl))
                .child(kv_row("Location", path_str))
                .child(kv_row("Opened", opened_lbl))
                .child(kv_row("Threads", format!("{thread_count} ({prov_lbl})")))
                .child(kv_row("Last request", last_req))
                .child(kv_row("Tokens", tok_lbl))
                .child(
                    h_flex()
                        .w_full()
                        .pt(px(10.0))
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(12.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(dot_col))
                                .flex()
                                .items_center()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.open_path_in_os_explorer(std::path::Path::new(&open_p));
                                    }),
                                )
                                .child(i18n::tr("Open in Explorer")),
                        )
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(12.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(dot_col))
                                .flex()
                                .items_center()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            copy_p.clone(),
                                        ));
                                        this.project_details_modal = None;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Copy path")),
                        )
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(14.0))
                                .rounded(px(6.0))
                                .bg(t.bg_elevated)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.bg(t.bg_popover))
                                .flex()
                                .items_center()
                                .text_size(px(12.0))
                                .text_color(t.text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.project_details_modal = None;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("Close")),
                        ),
                ),
        )
}

/// Remote SSH Host Picker + Inline `Add Remote Host` Form + `Enter URI manually…` Modal (Package #1).
pub fn render_ssh_picker_modal(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let q = ws.ssh_picker_query.trim().to_ascii_lowercase();

    let field_row = |label: &'static str, value: &str, placeholder: &'static str, target: InputTarget| {
        let focused = ws.input_target == target;
        v_flex()
            .w_full()
            .gap(px(4.0))
            .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(label))
            .child(
                div()
                    .h(px(34.0))
                    .w_full()
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(if focused { palette.primary } else { t.border_subtle })
                    .flex()
                    .items_center()
                    .cursor_text()
                    .text_size(px(12.5))
                    .text_color(if value.is_empty() { t.text_muted } else { t.text_primary })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.input_target = target;
                            cx.notify();
                        }),
                    )
                    .child(if value.is_empty() {
                        if focused { "│".to_string() } else { placeholder.to_string() }
                    } else if focused {
                        format!("{value}│")
                    } else {
                        value.to_string()
                    }),
            )
    };

    let inner_card = if ws.ssh_add_form_open {
        v_flex()
            .w(px(520.0))
            .p(px(16.0))
            .gap(px(10.0))
            .rounded(px(10.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_subtle)
            .occlude()
            .on_mouse_down(MouseButton::Left, |_ev, _win, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        v_flex()
                            .gap(px(2.0))
                            .child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("REMOTE")))
                            .child(div().text_size(px(14.5)).text_color(t.text_primary).child(i18n::tr("Add Remote Host"))),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.bg_elevated))
                            .text_size(px(12.0))
                            .text_color(t.text_muted)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    cx.stop_propagation();
                                    this.ssh_add_form_open = false;
                                    this.input_target = InputTarget::SshPicker;
                                    cx.notify();
                                }),
                            )
                            .child(i18n::tr("Cancel")),
                    ),
            )
            .child(field_row("Name", &ws.ssh_form_name, "prod-server", InputTarget::SshFormName))
            .child(field_row("User", &ws.ssh_form_user, "root", InputTarget::SshFormUser))
            .child(field_row("Host", &ws.ssh_form_host, "192.168.1.10", InputTarget::SshFormHost))
            .child(field_row("Port", &ws.ssh_form_port, "22", InputTarget::SshFormPort))
            .child(field_row("Key Path (optional)", &ws.ssh_form_key, "~/.ssh/id_ed25519", InputTarget::SshFormKey))
            .when(!ws.ssh_status_msg.is_empty(), |col| {
                col.child(div().text_size(px(11.0)).text_color(palette.primary).child(ws.ssh_status_msg.clone()))
            })
            .child(
                div()
                    .h(px(36.0))
                    .w_full()
                    .mt(px(4.0))
                    .rounded(px(6.0))
                    .bg(palette.primary)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.accent_button_hover))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.5))
                    .text_color(t.text_on_accent)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.submit_ssh_add_host();
                            cx.notify();
                        }),
                    )
                    .child(i18n::tr("Add Host")),
            )
    } else {
        let filtered: Vec<_> = ws
            .ssh_hosts
            .iter()
            .filter(|h| {
                q.is_empty()
                    || h.alias.to_ascii_lowercase().contains(&q)
                    || h.hostname
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(&q)
            })
            .collect();

        let mut list = v_flex().w_full().py(px(6.0)).gap(px(2.0));
        for (idx, h) in filtered.iter().take(10).enumerate() {
            let selected = idx == ws.ssh_picker_selected;
            let alias = h.alias.clone();
            let alias_browse = h.alias.clone();
            let host_str = h.hostname.as_deref().unwrap_or(&h.alias);
            let target_lbl = if let Some(u) = &h.user {
                format!("{u}@{host_str}")
            } else {
                host_str.to_string()
            };
            list = list.child(
                h_flex()
                    .w_full()
                    .h(px(36.0))
                    .px(px(12.0))
                    .justify_between()
                    .items_center()
                    .rounded(px(6.0))
                    .bg(if selected { palette.subtle_bg } else { t.bg_panel })
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.connect_ssh_target(&alias, cx);
                            this.browse_ssh_remote_dir(alias_browse.clone(), "~".into(), cx);
                            cx.notify();
                        }),
                    )
                    .child(div().text_size(px(13.0)).text_color(t.text_primary).child(h.alias.clone()))
                    .child(div().text_size(px(12.0)).text_color(t.text_muted).child(target_lbl)),
            );
        }

        if ws.ssh_manual_uri_open {
            list = list.child(
                div()
                    .w_full()
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(t.bg_elevated)
                    .child(field_row(
                        "Remote SSH URI (Enter to connect)",
                        &ws.ssh_manual_uri,
                        "ssh://root@52.140.115.117/var/www",
                        InputTarget::SshManualUri,
                    )),
            );
        }

        let manual_sel = ws.ssh_picker_selected == filtered.len();
        let add_sel = ws.ssh_picker_selected == filtered.len() + 1;

        list = list
            .child(
                h_flex()
                    .w_full()
                    .h(px(34.0))
                    .px(px(12.0))
                    .justify_between()
                    .items_center()
                    .rounded(px(6.0))
                    .bg(if manual_sel { palette.subtle_bg } else { t.bg_panel })
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.ssh_manual_uri_open = !this.ssh_manual_uri_open;
                            this.input_target = InputTarget::SshManualUri;
                            cx.notify();
                        }),
                    )
                    .child(div().text_size(px(12.5)).text_color(t.text_secondary).child(i18n::tr("Enter URI manually…")))
                    .child(div().text_size(px(11.5)).text_color(t.text_muted).child("ssh://user@host/path")),
            )
            .child(
                h_flex()
                    .w_full()
                    .h(px(34.0))
                    .px(px(12.0))
                    .justify_between()
                    .items_center()
                    .rounded(px(6.0))
                    .bg(if add_sel { palette.subtle_bg } else { t.bg_panel })
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _win, cx| {
                            cx.stop_propagation();
                            this.ssh_add_form_open = true;
                            this.ssh_status_msg.clear();
                            this.input_target = InputTarget::SshFormName;
                            cx.notify();
                        }),
                    )
                    .child(div().text_size(px(12.5)).text_color(palette.primary).child(i18n::tr("+ Add an SSH host…")))
                    .child(div().text_size(px(11.5)).text_color(t.text_muted).child("~/.ssh/config")),
            );

        v_flex()
            .w(px(560.0))
            .p(px(10.0))
            .gap(px(6.0))
            .rounded(px(10.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_subtle)
            .occlude()
            .on_mouse_down(MouseButton::Left, |_ev, _win, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .h(px(38.0))
                    .w_full()
                    .px(px(12.0))
                    .gap(px(10.0))
                    .items_center()
                    .rounded(px(8.0))
                    .bg(t.bg_editor)
                    .border_1()
                    .border_color(palette.primary)
                    .child(
                        svg()
                            .path("fluxicon/search.svg")
                            .size(px(15.0))
                            .text_color(t.text_muted),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(13.0))
                            .text_color(if ws.ssh_picker_query.is_empty() {
                                t.text_muted
                            } else {
                                t.text_primary
                            })
                            .child(if ws.ssh_picker_query.is_empty() {
                                "Select SSH host (~/.ssh/config)".to_string()
                            } else {
                                format!("{}│", ws.ssh_picker_query)
                            }),
                    ),
            )
            .child(list)
    };

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| {
            cx.stop_propagation();
        }))
        .flex()
        .items_start()
        .justify_center()
        .pt(px(64.0))
        .bg(gpui::rgba(0x050507AA))
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.ssh_picker_open = false;
                this.ssh_add_form_open = false;
                this.ssh_manual_uri_open = false;
                this.input_target = InputTarget::None;
                cx.notify();
            }),
        )
        .child(inner_card)
}

/// Exact Nakroth-style Notification History Popover (anchored under topbar Bell icon):
/// Shows AI completion ("Done: Thread ..."), failures ("Failed: ..."), extension installs, and updates.
pub fn render_notification_history_popover(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let unread = ws.inbox.items.iter().filter(|i| !i.read).count();

    let notif_h = if ws.inbox.items.is_empty() {
        86.0
    } else {
        ((ws.inbox.items.len().min(100) as f32) * 56.0 + 12.0).clamp(110.0, 340.0)
    };
    let mut list = v_flex()
        .id("notif-history-scroll")
        .w_full()
        .h(px(notif_h))
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&ws.notif_scroll_handle)
        .py(px(4.0));

    if ws.inbox.items.is_empty() {
        list = list.child(
            div()
                .w_full()
                .py(px(28.0))
                .px(px(16.0))
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .child(i18n::tr("No notifications yet. AI completions, errors, and updates appear here.")),
        );
    } else {
        for item in ws.inbox.items.iter().take(100) {
            let dot_col = if item.read {
                t.text_muted
            } else {
                match item.priority {
                    crate::voice_and_awake::InboxPriority::ErrorAlert => t.accent_danger,
                    crate::voice_and_awake::InboxPriority::NeedsAttention => t.accent_secondary,
                    crate::voice_and_awake::InboxPriority::CompletedTask => t.accent_emerald,
                }
            };
            let id_dismiss = item.id.clone();
            let id_row_read = item.id.clone();
            let age_lbl = chrono::DateTime::parse_from_rfc3339(&item.created_at)
                .ok()
                .map(|dt| {
                    let secs = (chrono::Utc::now().timestamp() - dt.timestamp()).max(0);
                    if secs < 60 {
                        "now".to_string()
                    } else if secs < 3600 {
                        format!("{}m", secs / 60)
                    } else {
                        format!("{}h", secs / 3600)
                    }
                })
                .unwrap_or_else(|| "now".to_string());

            list = list.child(
                h_flex()
                    .w_full()
                    .px(px(14.0))
                    .py(px(9.0))
                    .gap(px(10.0))
                    .items_start()
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_elevated))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, _win, cx| {
                            this.inbox.mark_resolved(&id_row_read);
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .mt(px(5.0))
                            .w(px(7.0))
                            .h(px(7.0))
                            .flex_shrink_0()
                            .rounded(px(4.0))
                            .bg(dot_col),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(3.0))
                            .child(
                                h_flex()
                                    .w_full()
                                    .justify_between()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(12.5))
                                            .text_color(if item.read {
                                                t.text_secondary
                                            } else {
                                                t.text_primary
                                            })
                                            .child(item.title.clone()),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(px(8.0))
                                            .items_center()
                                            .flex_shrink_0()
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(t.text_muted)
                                                    .child(age_lbl),
                                            )
                                            .child(
                                                div()
                                                    .size(px(14.0))
                                                    .rounded(px(7.0))
                                                    .border_1()
                                                    .border_color(t.text_muted)
                                                    .cursor_pointer()
                                                    .hover(|s| s.border_color(palette.primary))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, _ev, _win, cx| {
                                                            this.inbox.mark_resolved(&id_dismiss);
                                                            cx.notify();
                                                        }),
                                                    ),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child(item.detail.clone()),
                            ),
                    ),
            );
        }
    }

    div()
        .absolute()
        .top(px(40.0))
        .right(px(138.0))
        .w(px(380.0))
        .rounded(px(10.0))
        .bg(t.bg_popover)
        .border_1()
        .border_color(t.border_subtle)
        .overflow_hidden()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_ev, _win, cx| cx.stop_propagation())
        .on_scroll_wheel(cx.listener(|_this, _ev, _win, cx| cx.stop_propagation()))
        .child(
            v_flex()
                .w_full()
                .child(
                    h_flex()
                        .w_full()
                        .px(px(14.0))
                        .py(px(10.0))
                        .justify_between()
                        .items_center()
                        .border_b_1()
                        .border_color(t.border_hairline)
                        .child(
                            div()
                                .text_size(px(13.5))
                                .text_color(t.text_primary)
                                .child(i18n::tr("Notification history")),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(t.bg_elevated))
                                        .text_size(px(11.0))
                                        .text_color(if unread > 0 {
                                            t.text_secondary
                                        } else {
                                            t.text_muted
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                for it in this.inbox.items.iter_mut() {
                                                    it.read = true;
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Mark read")),
                                )
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(t.bg_elevated))
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.inbox.items.clear();
                                                cx.notify();
                                            }),
                                        )
                                        .child(i18n::tr("Clear")),
                                ),
                        ),
                )
                .child(list)
                .child(
                    h_flex()
                        .w_full()
                        .px(px(14.0))
                        .py(px(8.0))
                        .justify_between()
                        .items_center()
                        .border_t_1()
                        .border_color(t.border_hairline)
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(i18n::tr("Latest 100 in this window, kept while Nakroth is running")),
                        ),
                ),
        )
}
