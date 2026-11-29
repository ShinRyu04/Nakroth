use crate::NakrothRootWindow;
use acp_client::AgentActivityState;
use agent_panel::idle::MascotSkin;
use agent_panel::sound::{stop_wav, VoicePack, NAKROTH_AOV_21_LINES, YUKI_KAJI_27_LINES};
use gpui::{div, prelude::*, px, svg, Context, Div, MouseButton, Rgba};
use ui::{h_flex, v_flex};

/// Interactive Mascot Skin Gallery & 48-Line Official Nakroth Voice Soundboard Popover (Fase 53).
/// Opened by right-clicking the mascot or clicking the soundboard badge in the Companion Bar.
pub fn render_mascot_soundboard_popover(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let cur_skin = ws.mascot_animator.skin;
    let cur_state = ws.mascot_animator.state;
    let show_jp = ws.soundboard_tab_jp;

    let skin_card = |skin: MascotSkin, title: &'static str, sub: &'static str, cx: &mut Context<NakrothRootWindow>| {
        let active = cur_skin == skin;
        v_flex()
            .flex_1()
            .p(px(8.0))
            .gap(px(2.0))
            .rounded(px(6.0))
            .bg(if active { palette.subtle_bg } else { t.bg_elevated })
            .border_1()
            .border_color(if active { palette.primary } else { t.border_hairline })
            .cursor_pointer()
            .hover(|s| s.border_color(palette.primary))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    cx.stop_propagation();
                    this.mascot_animator.skin = skin;
                    this.settings.mascot_skin = match skin {
                        MascotSkin::NakrothDefaultExecutioner => "NakrothDefaultExecutioner".into(),
                        MascotSkin::NakrothDimensionBreaker => "NakrothDimensionBreaker".into(),
                        MascotSkin::NakrothAbyssalEmblem => "NakrothAbyssalEmblem".into(),
                        MascotSkin::MinimalPulse => "MinimalPulse".into(),
                    };
                    if skin == MascotSkin::NakrothDimensionBreaker {
                        this.voice_pack = VoicePack::NakrothDimensionBreakerJp;
                        this.settings.voice_pack = "NakrothDimensionBreakerJp".into();
                        this.soundboard_tab_jp = true;
                    } else if skin == MascotSkin::NakrothDefaultExecutioner {
                        this.voice_pack = VoicePack::NakrothExecutioner;
                        this.settings.voice_pack = "NakrothExecutioner".into();
                        this.soundboard_tab_jp = false;
                    }
                    let _ = this.settings.save_to(&paths::settings_file());
                    cx.notify();
                }),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(if active { palette.primary } else { t.text_primary })
                    .child(title),
            )
            .child(div().text_size(px(10.0)).text_color(t.text_muted).child(sub))
    };

    let pose_btn = |state: AgentActivityState, label: &'static str, cx: &mut Context<NakrothRootWindow>| {
        let active = cur_state == state;
        div()
            .px(px(8.0))
            .py(px(3.0))
            .rounded(px(5.0))
            .bg(if active { palette.primary } else { t.bg_elevated })
            .border_1()
            .border_color(if active { palette.primary } else { t.border_hairline })
            .cursor_pointer()
            .text_size(px(10.5))
            .text_color(if active { t.text_on_accent } else { t.text_secondary })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    cx.stop_propagation();
                    this.mascot_approval_since = None;
                    this.mascot_celebrate_until = None;
                    this.mascot_typing_until = None;
                    this.mascot_animator.set_state(state);
                    cx.notify();
                }),
            )
            .child(label)
    };

    let rage_label = if cur_skin == MascotSkin::NakrothDimensionBreaker {
        "💢 Rage"
    } else {
        "Worry"
    };

    let lines: &[(&str, &str)] = if show_jp {
        YUKI_KAJI_27_LINES
    } else {
        NAKROTH_AOV_21_LINES
    };
    let scroll = ws.soundboard_scroll.min(lines.len().saturating_sub(9));
    let mut voice_list = v_flex()
        .w_full()
        .gap(px(3.0))
        .on_scroll_wheel(cx.listener(|this, ev: &gpui::ScrollWheelEvent, _win, cx| {
            let dy: f32 = ev.delta.pixel_delta(px(24.0)).y.into();
            let total = if this.soundboard_tab_jp {
                YUKI_KAJI_27_LINES.len()
            } else {
                NAKROTH_AOV_21_LINES.len()
            };
            let max_s = total.saturating_sub(9);
            if dy < 0.0 {
                this.soundboard_scroll = (this.soundboard_scroll + 2).min(max_s);
            } else if dy > 0.0 {
                this.soundboard_scroll = this.soundboard_scroll.saturating_sub(2);
            }
            cx.notify();
        }));

    for (label, rel_path) in lines.iter().skip(scroll).take(9) {
        let rel = (*rel_path).to_string();
        let lbl = (*label).to_string();
        voice_list = voice_list.child(
            h_flex()
                .h(px(26.0))
                .w_full()
                .px(px(8.0))
                .rounded(px(5.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .justify_between()
                .items_center()
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_elevated).border_color(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.play_voice_asset_rel(&rel, &lbl);
                        cx.notify();
                    }),
                )
                .child(div().text_size(px(11.0)).text_color(t.text_primary).child(*label))
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(palette.primary)
                        .child("▶ Play"),
                ),
        );
    }

    // Backdrop click-away catcher + floating card anchored near right companion bar
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                this.mascot_soundboard_open = false;
                cx.notify();
            }),
        )
        .child(
            v_flex()
                .absolute()
                .right(px(16.0))
                .top(px(108.0))
                .w(px(360.0))
                .p(px(12.0))
                .gap(px(10.0))
                .rounded(px(10.0))
                .bg(t.bg_popover)
                .border_1()
                .border_color(palette.primary)
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_this, _ev, _win, cx| {
                        cx.stop_propagation();
                    }),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .child(
                                    svg()
                                        .path("fluxicon/volume-2.svg")
                                        .size(px(14.0))
                                        .text_color(palette.primary),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(t.text_primary)
                                        .child("Nakroth Mascot & Voice Soundboard"),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(t.accent_danger)
                                        .cursor_pointer()
                                        .text_size(px(10.5))
                                        .text_color(t.text_on_accent)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|_this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                stop_wav();
                                            }),
                                        )
                                        .child("■ Stop"),
                                )
                                .child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(t.bg_elevated)
                                        .cursor_pointer()
                                        .text_size(px(11.0))
                                        .text_color(t.text_secondary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                this.mascot_soundboard_open = false;
                                                cx.notify();
                                            }),
                                        )
                                        .child("✕"),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(6.0))
                        .child(skin_card(MascotSkin::NakrothDefaultExecutioner, "Executioner", "AoV Classic", cx))
                        .child(skin_card(
                            MascotSkin::NakrothDimensionBreaker,
                            "Dim. Breaker",
                            "Yuki Kaji JP",
                            cx,
                        ))
                        .child(skin_card(MascotSkin::NakrothAbyssalEmblem, "Emblem", "Minimal", cx)),
                )
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap(px(4.0))
                        .child(pose_btn(AgentActivityState::Idle, "Idle", cx))
                        .child(pose_btn(AgentActivityState::Typing, "Typing", cx))
                        .child(pose_btn(AgentActivityState::Thinking, "Thinking", cx))
                        .child(pose_btn(AgentActivityState::Celebrating, "Done", cx))
                        .child(pose_btn(AgentActivityState::WaitingApproval, "Plead", cx))
                        .child(pose_btn(AgentActivityState::ErrorWarning, rage_label, cx)),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .h(px(26.0))
                                .rounded(px(5.0))
                                .bg(if show_jp { palette.primary } else { t.bg_elevated })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.0))
                                .text_color(if show_jp { t.text_on_accent } else { t.text_secondary })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.soundboard_tab_jp = true;
                                        this.soundboard_scroll = 0;
                                        cx.notify();
                                    }),
                                )
                                .child("Yuki Kaji JP (27)"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h(px(26.0))
                                .rounded(px(5.0))
                                .bg(if !show_jp { palette.primary } else { t.bg_elevated })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(11.0))
                                .text_color(if !show_jp { t.text_on_accent } else { t.text_secondary })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.soundboard_tab_jp = false;
                                        this.soundboard_scroll = 0;
                                        cx.notify();
                                    }),
                                )
                                .child("Nakroth AoV (21)"),
                        ),
                )
                .child(voice_list)
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(Rgba { a: 0.78, ..t.text_muted })
                        .child("Scroll wheel for more voice lines · Right-click mascot anytime"),
                ),
        )
}
