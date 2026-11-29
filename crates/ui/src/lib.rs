pub mod flux_anim;
pub mod fluxicon;
pub mod liquid_glass;
pub mod scene;

use gpui::{div, prelude::*, px, Div, Rgba};
use serde::{Deserialize, Serialize};
use theme_core::NakrothTheme;

pub use flux_anim::{ease_in_out_cubic, FluxAnimClock, BG_ANIMATION_FPS, BG_FRAME_INTERVAL};
pub use fluxicon::fluxicon_for_path;
pub use liquid_glass::{
    apply_current_window_backdrop, apply_liquid_glass, apply_windows_backdrop,
    apply_windows_backdrop_mode, find_current_process_hwnd, GlassSurfaceRole, LiquidGlassStyle,
    WindowBlurMode,
};
pub use scene::{AnimatedBackdropState, AnimatedSceneKind, SceneParticle};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DensityScale {
    Compact,
    Comfortable,
    Spacious,
}

impl DensityScale {
    pub fn row_height_px(self) -> f32 {
        match self {
            Self::Compact => 22.0,
            Self::Comfortable => 26.0,
            Self::Spacious => 30.0,
        }
    }

    pub fn padding_x_px(self) -> f32 {
        match self {
            Self::Compact => 8.0,
            Self::Comfortable => 12.0,
            Self::Spacious => 16.0,
        }
    }
}

pub fn h_flex() -> Div {
    div().flex().flex_row().items_center()
}

pub fn v_flex() -> Div {
    div().flex().flex_col()
}

pub fn crimson_pill(label: impl Into<gpui::SharedString>, theme: &NakrothTheme) -> Div {
    h_flex()
        .px(px(10.0))
        .h(px(22.0))
        .rounded(px(6.0))
        .bg(theme.bg_elevated)
        .border_1()
        .border_color(theme.border_subtle)
        .text_size(px(11.5))
        .text_color(theme.text_primary)
        .child(label.into())
}

pub fn kbd_badge(keys: impl Into<gpui::SharedString>, theme: &NakrothTheme) -> Div {
    h_flex()
        .px(px(6.0))
        .h(px(20.0))
        .rounded(px(4.0))
        .bg(theme.bg_elevated)
        .border_1()
        .border_color(theme.border_subtle)
        .text_size(px(11.0))
        .text_color(theme.text_primary)
        .child(keys.into())
}

pub fn accent_badge(label: impl Into<gpui::SharedString>, accent: Rgba, text: Rgba) -> Div {
    h_flex()
        .px(px(8.0))
        .h(px(20.0))
        .rounded(px(4.0))
        .bg(accent)
        .text_size(px(11.0))
        .text_color(text)
        .child(label.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn all_14_scenes_sample_and_pause_at_zero_cpu() {
        assert_eq!(AnimatedSceneKind::all().len(), 14);
        let mut st = AnimatedBackdropState::default();
        assert!(!st.is_animating());
        assert!(st.sample_particles().is_empty());

        st.kind = AnimatedSceneKind::NakrothAbyssalHellfire;
        assert!(st.is_animating());
        st.clock.tick(0.05);
        assert_eq!(st.sample_particles().len(), 54);

        // Minimizing stops animation completely (0% CPU)
        st.window_minimized = true;
        assert!(!st.is_animating());
        assert!(st.sample_particles().is_empty());
    }

    #[test]
    fn liquid_glass_style_switches_between_matte_and_translucent() {
        let t = NakrothTheme::default();
        let matte = LiquidGlassStyle::resolve(&t, false, GlassSurfaceRole::Sidebar, false);
        assert_eq!(matte.bg.a, 1.0);
        let glass = LiquidGlassStyle::resolve(&t, true, GlassSurfaceRole::Sidebar, true);
        assert!((glass.bg.a - 0.74).abs() < 0.01);
    }

    #[test]
    fn fluxicon_maps_common_and_specialized_files() {
        assert_eq!(fluxicon_for_path(Path::new("Cargo.toml"), false), "fluxicon/cargo.svg");
        assert_eq!(fluxicon_for_path(Path::new("state.sqlite"), false), "fluxicon/sqlite.svg");
        assert_eq!(fluxicon_for_path(Path::new("main.rs"), false), "fluxicon/rust.svg");
        assert_eq!(fluxicon_for_path(Path::new("src"), true), "fluxicon/folder.svg");
    }
}
