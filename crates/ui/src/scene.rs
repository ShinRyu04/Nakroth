use crate::flux_anim::FluxAnimClock;
use gpui::{div, img, prelude::*, px, rgba, Div, Rgba};
use serde::{Deserialize, Serialize};
use theme_core::NakrothTheme;

/// Canonical Animated Background Scenes (Contract 2.2)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnimatedSceneKind {
    StaticNone,
    NakrothAbyssalHellfire,
    Aurora,
    Clouds,
    Ocean,
    Mountains,
    Forest,
    Lake,
    Beach,
    Dunes,
    City,
    Rain,
    Snow,
    Galaxy,
}

impl AnimatedSceneKind {
    pub fn all() -> &'static [Self] {
        &[
            Self::StaticNone,
            Self::NakrothAbyssalHellfire,
            Self::Aurora,
            Self::Clouds,
            Self::Ocean,
            Self::Mountains,
            Self::Forest,
            Self::Lake,
            Self::Beach,
            Self::Dunes,
            Self::City,
            Self::Rain,
            Self::Snow,
            Self::Galaxy,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::StaticNone => "Static (0% GPU)",
            Self::NakrothAbyssalHellfire => "Lokheim",
            Self::Aurora => "Aurora",
            Self::Clouds => "Clouds",
            Self::Ocean => "Ocean",
            Self::Mountains => "Mountains",
            Self::Forest => "Forest",
            Self::Lake => "Lake",
            Self::Beach => "Beach",
            Self::Dunes => "Dunes",
            Self::City => "City",
            Self::Rain => "Rain",
            Self::Snow => "Snow",
            Self::Galaxy => "Galaxy",
        }
    }

    pub fn backdrop_image_asset(self) -> Option<&'static str> {
        match self {
            Self::NakrothAbyssalHellfire => Some("backgrounds/lokheim-devils-lair.jpg"),
            Self::Galaxy | Self::Aurora => Some("backgrounds/dimension-breaker-nakroth.jpg"),
            Self::Mountains => Some("backgrounds/nakroth-abyss.jpg"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SceneParticle {
    pub x_norm: f32,
    pub y_norm: f32,
    pub size_px: f32,
    pub alpha: f32,
    pub is_secondary: bool,
}

#[derive(Debug, Clone)]
pub struct AnimatedBackdropState {
    pub kind: AnimatedSceneKind,
    pub clock: FluxAnimClock,
    pub vignette_opacity: f32,
    pub window_focused: bool,
    pub window_minimized: bool,
    pub battery_saver: bool,
}

impl Default for AnimatedBackdropState {
    fn default() -> Self {
        Self {
            kind: AnimatedSceneKind::StaticNone,
            clock: FluxAnimClock::default(),
            vignette_opacity: 0.72,
            window_focused: true,
            window_minimized: false,
            battery_saver: false,
        }
    }
}

impl AnimatedBackdropState {
    pub fn effective_kind(&self) -> AnimatedSceneKind {
        if self.battery_saver || self.window_minimized {
            AnimatedSceneKind::StaticNone
        } else {
            self.kind
        }
    }

    pub fn is_animating(&self) -> bool {
        let k = self.effective_kind();
        self.clock
            .next_interval(
                k == AnimatedSceneKind::StaticNone,
                self.window_focused,
                self.window_minimized,
            )
            .is_some()
    }

    /// Generates deterministic procedural particles (45-60 embers/stars/rain/snow/fireflies)
    /// for the current elapsed timestamp.
    pub fn sample_particles(&self) -> Vec<SceneParticle> {
        let k = self.effective_kind();
        if k == AnimatedSceneKind::StaticNone {
            return Vec::new();
        }
        let t = self.clock.elapsed_secs;
        let count = match k {
            AnimatedSceneKind::NakrothAbyssalHellfire => 54,
            AnimatedSceneKind::Rain => 60,
            AnimatedSceneKind::Snow | AnimatedSceneKind::Galaxy => 48,
            _ => 32,
        };
        let phi = (1.0_f32 + 5.0_f32.sqrt()) * 0.5;
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let seed = (i as f32 + 1.0) * phi;
            let phase = (seed * 13.37).fract();
            let speed = 0.04 + (seed * 7.13).fract() * 0.14;
            let (x_norm, y_norm) = match k {
                AnimatedSceneKind::NakrothAbyssalHellfire | AnimatedSceneKind::Forest => {
                    // Embers / fireflies drifting upward along smooth sine wave
                    let y = 1.0 - ((phase + t * speed) % 1.0);
                    let x = ((seed * 3.71).fract() + (t * 0.8 + seed).sin() * 0.04).clamp(0.0, 1.0);
                    (x, y)
                }
                AnimatedSceneKind::Rain => {
                    let y = (phase + t * (speed * 4.0)) % 1.0;
                    let x = ((seed * 5.23).fract() - y * 0.08).rem_euclid(1.0);
                    (x, y)
                }
                AnimatedSceneKind::Snow => {
                    let y = (phase + t * (speed * 0.7)) % 1.0;
                    let x = ((seed * 4.19).fract() + (t * 0.6 + seed).sin() * 0.03).clamp(0.0, 1.0);
                    (x, y)
                }
                _ => {
                    // Horizontal drift for Aurora, Clouds, Ocean, Mountains, Dunes, City, Galaxy
                    let x = ((seed * 2.91).fract() + t * speed * 0.35) % 1.0;
                    let y = (seed * 6.41).fract();
                    (x, y)
                }
            };
            let pulse = 0.45 + 0.55 * ((t * 1.8 + seed * 2.0).sin() * 0.5 + 0.5);
            out.push(SceneParticle {
                x_norm,
                y_norm,
                size_px: if k == AnimatedSceneKind::Rain { 1.5 } else { 2.0 + (i % 4) as f32 },
                alpha: (0.25 + 0.55 * pulse).clamp(0.1, 0.85),
                is_secondary: i % 3 == 0,
            });
        }
        out
    }

    pub fn render_layer(&self, theme: &NakrothTheme, width: f32, height: f32) -> Div {
        let k = self.effective_kind();
        let mut root = div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(theme.bg_void);

        if k == AnimatedSceneKind::StaticNone {
            return root;
        }

        if let Some(asset) = k.backdrop_image_asset() {
            root = root.child(
                img(asset)
                    .absolute()
                    .inset_0()
                    .size_full(),
            );
        }

        // Dark vignette veil to guarantee WCAG AA readability of UI/code on top
        let vignette = Rgba {
            r: theme.bg_void.r,
            g: theme.bg_void.g,
            b: theme.bg_void.b,
            a: self.vignette_opacity.clamp(0.45, 0.92),
        };
        root = root.child(div().absolute().inset_0().bg(vignette));

        // Zero-layout GPU canvas batch: paints aura + all particles in 1 DirectX/Metal draw pass
        // instead of allocating 50-60 Taffy flexbox div elements + hitboxes per frame.
        let particles = self.sample_particles();
        let elapsed_secs = self.clock.elapsed_secs;
        let accent_primary = theme.accent_primary;
        let accent_secondary = theme.accent_secondary;
        let accent_emerald = theme.accent_emerald;
        let text_primary = theme.text_primary;
        root = root.child(
            gpui::canvas(
                move |_bounds, _window, _cx| (),
                move |bounds, _state, window, _cx| {
                    let origin = bounds.origin;
                    let w: f32 = bounds.size.width.into();
                    let h: f32 = bounds.size.height.into();
                    let w = if w > 1.0 { w } else { width };
                    let h = if h > 1.0 { h } else { height };
                    let _ = elapsed_secs;

                    for p in &particles {
                        let base = if p.is_secondary {
                            accent_secondary
                        } else {
                            match k {
                                AnimatedSceneKind::Aurora | AnimatedSceneKind::Forest => {
                                    accent_emerald
                                }
                                AnimatedSceneKind::Snow | AnimatedSceneKind::Galaxy => text_primary,
                                _ => accent_primary,
                            }
                        };
                        let color = Rgba { a: p.alpha, ..base };
                        let ph = if k == AnimatedSceneKind::Rain {
                            p.size_px * 7.0
                        } else {
                            p.size_px
                        };
                        let p_bounds = gpui::Bounds::new(
                            gpui::point(origin.x + px(p.x_norm * w), origin.y + px(p.y_norm * h)),
                            gpui::size(px(p.size_px), px(ph)),
                        );
                        window.paint_quad(
                            gpui::fill(p_bounds, color).corner_radii(px(p.size_px * 0.5)),
                        );
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        );

        // Subtle scene tint strip at top
        if k == AnimatedSceneKind::Aurora {
            root = root.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(height * 0.22))
                    .bg(rgba(0xff1f4b14)),
            );
        }

        root
    }
}
