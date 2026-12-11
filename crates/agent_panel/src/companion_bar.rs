use acp_client::AgentActivityState;
use gpui::{div, prelude::*, px, Div, Rgba};
use serde::{Deserialize, Serialize};
use theme_core::NakrothTheme;
use ui::h_flex;

use crate::idle::{render_mascot_canvas, MascotAnimator};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextMeterState {
    pub used_tokens: u64,
    pub max_tokens: u64,
    pub is_compacting: bool,
    pub auto_compact_threshold: f32,
}

impl Default for ContextMeterState {
    fn default() -> Self {
        Self {
            used_tokens: 0,
            max_tokens: 0,
            is_compacting: false,
            auto_compact_threshold: 0.85,
        }
    }
}

impl ContextMeterState {
    pub fn ratio(&self) -> f32 {
        if self.max_tokens == 0 {
            0.0
        } else {
            (self.used_tokens as f32 / self.max_tokens as f32).clamp(0.0, 1.0)
        }
    }

    pub fn format_ratio_label(&self) -> String {
        if self.max_tokens == 0 {
            format!("{}/?", format_compact_tokens(self.used_tokens))
        } else {
            format!("{}/{}", format_compact_tokens(self.used_tokens), format_compact_tokens(self.max_tokens))
        }
    }

    pub fn needs_auto_compact(&self) -> bool {
        self.ratio() >= self.auto_compact_threshold
    }
}

pub fn format_compact_tokens(n: u64) -> String {
    if n == 0 {
        "0".to_string()
    } else if n < 1000 {
        format!("{n}")
    } else {
        let k = n as f64 / 1000.0;
        if (k - k.round()).abs() < 0.05 {
            format!("{}k", k.round() as u64)
        } else {
            format!("{k:.1}k")
        }
    }
}

pub fn activity_label_and_color(
    state: AgentActivityState,
    theme: &NakrothTheme,
) -> (&'static str, Rgba) {
    match state {
        AgentActivityState::Idle => ("Idle", theme.text_muted),
        AgentActivityState::Thinking => ("✳ Thinking", theme.accent_secondary),
        AgentActivityState::Typing => ("⏺ Typing", theme.accent_primary),
        AgentActivityState::ExecutingTool => ("⏺ Running", theme.accent_primary),
        AgentActivityState::WaitingApproval => ("⚠ Waiting", theme.accent_secondary),
        AgentActivityState::ErrorWarning => ("⚠ Error", theme.accent_danger),
        AgentActivityState::Celebrating => ("✓ Done", theme.accent_emerald),
        AgentActivityState::Compacting => ("✳ Compacting", theme.accent_secondary),
    }
}

/// Renders the exact Agent Companion Bar with a live pre-sliced `Arc<gpui::RenderImage>` frame
/// (NEVER renders a static horizontal sprite strip!).
pub fn render_companion_bar(
    animator: &MascotAnimator,
    meter: &ContextMeterState,
    theme: &NakrothTheme,
) -> Div {
    let (mut label, label_col) = activity_label_and_color(animator.state, theme);
    if animator.skin == crate::idle::MascotSkin::NakrothDimensionBreaker
        && animator.state == AgentActivityState::ErrorWarning
    {
        label = "💢 Rage";
    }
    let ratio = meter.ratio();
    let fill_color = if ratio > 0.85 {
        theme.accent_primary
    } else if ratio >= 0.60 {
        theme.accent_secondary
    } else if meter.used_tokens > 0 {
        theme.accent_emerald
    } else {
        theme.border_subtle
    };
    let fill_w = (68.0 * ratio).clamp(if meter.used_tokens > 0 { 4.0 } else { 0.0 }, 68.0);

    let mascot_slot = render_mascot_canvas(animator, 56.0);

    h_flex()
        .h(px(62.0))
        .w_full()
        .px(px(14.0))
        .justify_between()
        .items_center()
        .bg(theme.bg_panel)
        .border_b_1()
        .border_color(theme.border_hairline)
        .child(
            div()
                .min_w(px(72.0))
                .text_size(px(12.0))
                .text_color(label_col)
                .child(label),
        )
        .child(mascot_slot)
        .child(
            h_flex()
                .gap(px(10.0))
                .items_center()
                .child(
                    div()
                        .w(px(68.0))
                        .h(px(5.0))
                        .rounded(px(3.0))
                        .bg(theme.border_hairline)
                        .overflow_hidden()
                        .child(div().h_full().w(px(fill_w)).bg(fill_color)),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_muted)
                        .child(meter.format_ratio_label()),
                ),
        )
        .child(
            h_flex()
                .h(px(22.0))
                .px(px(10.0))
                .rounded(px(6.0))
                .bg(theme.bg_elevated)
                .border_1()
                .border_color(theme.border_subtle)
                .text_size(px(11.5))
                .text_color(theme.text_secondary)
                .child("/compact"),
        )
}
