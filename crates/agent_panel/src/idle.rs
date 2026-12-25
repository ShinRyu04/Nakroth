use acp_client::AgentActivityState;
use anyhow::Result;
use gpui::{canvas, div, img, prelude::*, px, Corners, Div, RenderImage};
use image::{Frame, RgbaImage};
use serde::{Deserialize, Serialize};
use smallvec::smallvec;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// Official Hero Nakroth Mascot Skins (100% Nakroth — ZERO cat/neko skins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MascotSkin {
    NakrothDefaultExecutioner,
    NakrothDimensionBreaker,
    NakrothAbyssalEmblem,
    MinimalPulse,
}

impl Default for MascotSkin {
    fn default() -> Self {
        Self::NakrothDefaultExecutioner
    }
}

#[derive(Debug, Clone)]
pub struct SlicedSpriteStrip {
    pub frame_width: u32,
    pub frame_height: u32,
    pub frames: Vec<RgbaImage>,
}

/// Converts an `RgbaImage` to GPUI's `RenderImage` (BGRA8 premultiplied layout on Windows DirectX).
pub fn rgba_to_render_image(mut rgba: RgbaImage) -> Arc<RenderImage> {
    for pixel in rgba.pixels_mut() {
        // GPUI RenderImage expects BGRA byte order on DirectX/Metal surfaces
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(smallvec![Frame::new(rgba)]))
}

pub fn decode_animated_gif_frames(path: &Path, max_frames: usize) -> Vec<Arc<RenderImage>> {
    decode_gif_preview(path, max_frames, 12 * 1024 * 1024)
}

pub fn decode_gif_preview(path: &Path, max_frames: usize, bytes: usize) -> Vec<Arc<RenderImage>> {
    use image::{AnimationDecoder, ImageDecoder, codecs::gif::GifDecoder};
    if max_frames == 0 || bytes < 4 { return Vec::new(); }
    let Ok(file) = std::fs::File::open(path) else { return Vec::new() };
    let Ok(decoder) = GifDecoder::new(std::io::BufReader::new(file)) else { return Vec::new() };
    let (w,h) = decoder.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 16_777_216 { return Vec::new(); }
    let pixels = bytes / 4 / max_frames.min(12);
    let scale = ((pixels as f64 / (w as f64 * h as f64)).sqrt()).min(720.0 / w as f64).min(1.0);
    let width = ((w as f64 * scale) as u32).max(1);
    let height = ((h as f64 * scale) as u32).max(1);
    let capacity = max_frames.min(bytes / (width as usize * height as usize * 4));
    let mut result = Vec::with_capacity(capacity.min(60));
    for frame in decoder.into_frames().take(capacity) {
        let Ok(frame) = frame else { break };
        let rgba = frame.into_buffer();
        let rgba = if rgba.dimensions() == (width, height) { rgba } else {
            image::imageops::resize(&rgba, width, height, image::imageops::FilterType::Triangle)
        };
        result.push(rgba_to_render_image(rgba));
    }
    result
}

/// Pre-slices an in-memory PNG sprite strip into `Vec<Arc<gpui::RenderImage>>` for 0ms GPU frame swap.
pub fn slice_horizontal_strip_bytes(
    png_bytes: &[u8],
    expected_frames: Option<u32>,
) -> Result<Vec<Arc<RenderImage>>> {
    let img = image::load_from_memory(png_bytes)?.to_rgba8();
    let (w, h) = img.dimensions();
    let frame_count = expected_frames.unwrap_or_else(|| {
        if w == 900 && h == 72 {
            15
        } else if w == 512 && h == 64 {
            8
        } else if w > h && w % h == 0 {
            w / h
        } else if w >= h * 4 {
            8
        } else {
            1
        }
    });
    let frame_w = (w / frame_count.max(1)).max(1);
    let mut out = Vec::with_capacity(frame_count as usize);
    for i in 0..frame_count {
        let x0 = i * frame_w;
        let sub = image::imageops::crop_imm(&img, x0, 0, frame_w, h).to_image();
        out.push(rgba_to_render_image(sub));
    }
    Ok(out)
}

/// Pre-slices a horizontal PNG sprite strip file into equal-sized `RgbaImage` frames.
pub fn slice_horizontal_strip_file(path: &Path, expected_frames: Option<u32>) -> Result<SlicedSpriteStrip> {
    let img = image::open(path)?.to_rgba8();
    let (w, h) = img.dimensions();
    let frame_count = expected_frames.unwrap_or_else(|| {
        if w == 900 && h == 72 {
            15
        } else if w == 512 && h == 64 {
            8
        } else if w > h && w % h == 0 {
            w / h
        } else if w >= h * 4 {
            8
        } else {
            1
        }
    });
    let frame_w = (w / frame_count.max(1)).max(1);
    let mut frames = Vec::with_capacity(frame_count as usize);
    for i in 0..frame_count {
        let x0 = i * frame_w;
        let sub = image::imageops::crop_imm(&img, x0, 0, frame_w, h).to_image();
        frames.push(sub);
    }
    Ok(SlicedSpriteStrip {
        frame_width: frame_w,
        frame_height: h,
        frames,
    })
}

/// Builds ONE multi-frame `Arc<gpui::RenderImage>` holding all frames of a horizontal PNG strip
/// (exact `nakroth` `load_mascot_atlas` pattern: 1 stable GPU ImageId, 0 flicker, 0 white flash).
pub fn load_mascot_atlas_bytes(
    png_bytes: &[u8],
    expected_frames: Option<u32>,
) -> Result<(Arc<RenderImage>, usize)> {
    let mut source = image::load_from_memory(png_bytes)?.to_rgba8();
    // GPUI RenderImage expects BGRA byte order on DirectX/Metal surfaces
    for pixel in source.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let (w, h) = source.dimensions();
    let frame_count = expected_frames.unwrap_or_else(|| {
        if w == 900 && h == 72 {
            15
        } else if w == 512 && h == 64 {
            8
        } else if w > h && w % h == 0 {
            w / h
        } else if w >= h * 4 {
            8
        } else {
            1
        }
    });
    let frame_w = (w / frame_count.max(1)).max(1);
    let mut frames = Vec::with_capacity(frame_count as usize);
    for i in 0..frame_count {
        let sub = image::imageops::crop_imm(&source, i * frame_w, 0, frame_w, h).to_image();
        frames.push(Frame::new(sub));
    }
    let n = frames.len();
    Ok((Arc::new(RenderImage::new(frames)), n))
}

/// Pre-sliced GPU `RenderImage` atlas for all official Nakroth mascot strips (loaded once at startup).
/// Individual per-frame `strips` are decoded lazily on demand only if explicitly requested,
/// cutting startup decode time and mascot texture RAM in half.
pub struct MascotRenderAtlas {
    atlases: HashMap<(MascotSkin, &'static str), (Arc<RenderImage>, usize)>,
    strips: OnceLock<HashMap<(MascotSkin, &'static str), Vec<Arc<RenderImage>>>>,
}

const EMBEDDED_MASCOT_ENTRIES: &[(MascotSkin, &'static str, &[u8], u32)] = &[
    // Skin 1: Chibi Nakroth Executioner (Default — 15 frames @ 60x72)
    (MascotSkin::NakrothDefaultExecutioner, "doze", include_bytes!("../../../assets/mascot/doze-strip.png"), 15),
    (MascotSkin::NakrothDefaultExecutioner, "think", include_bytes!("../../../assets/mascot/think-strip.png"), 15),
    (MascotSkin::NakrothDefaultExecutioner, "typing", include_bytes!("../../../assets/mascot/typing-strip.png"), 15),
    (MascotSkin::NakrothDefaultExecutioner, "celebrate", include_bytes!("../../../assets/mascot/celebrate-strip.png"), 15),
    (MascotSkin::NakrothDefaultExecutioner, "plead", include_bytes!("../../../assets/mascot/plead-strip.png"), 15),
    (MascotSkin::NakrothDefaultExecutioner, "worry", include_bytes!("../../../assets/mascot/worry-strip.png"), 15),
    // Skin 2: Chibi Nakroth Dimension Breaker (15 frames @ 60x72)
    (MascotSkin::NakrothDimensionBreaker, "doze", include_bytes!("../../../assets/mascot/db-doze-strip.png"), 15),
    (MascotSkin::NakrothDimensionBreaker, "think", include_bytes!("../../../assets/mascot/db-think-strip.png"), 15),
    (MascotSkin::NakrothDimensionBreaker, "typing", include_bytes!("../../../assets/mascot/db-typing-strip.png"), 15),
    (MascotSkin::NakrothDimensionBreaker, "celebrate", include_bytes!("../../../assets/mascot/db-celebrate-strip.png"), 15),
    (MascotSkin::NakrothDimensionBreaker, "plead", include_bytes!("../../../assets/mascot/db-plead-strip.png"), 15),
    (MascotSkin::NakrothDimensionBreaker, "worry", include_bytes!("../../../assets/mascot/db-worry-strip.png"), 15),
    // Skin 3: Nakroth Abyssal Emblem (8 frames @ 64x64)
    (MascotSkin::NakrothAbyssalEmblem, "emblem", include_bytes!("../../../assets/mascot/nakroth-emblem-strip.png"), 8),
    // Minimal single-frame fallback
    (MascotSkin::MinimalPulse, "idle", include_bytes!("../../../assets/mascot/idle.png"), 1),
];

impl MascotRenderAtlas {
    /// Loads and pre-slices all embedded Hero Nakroth PNG strips into GPU `RenderImage` atlases once.
    pub fn global() -> &'static Self {
        static ATLAS: OnceLock<MascotRenderAtlas> = OnceLock::new();
        ATLAS.get_or_init(Self::build_embedded)
    }

    fn build_embedded() -> Self {
        let mut atlases: HashMap<(MascotSkin, &'static str), (Arc<RenderImage>, usize)> =
            HashMap::new();

        for &(skin, key, bytes, count) in EMBEDDED_MASCOT_ENTRIES {
            if let Ok(atlas) = load_mascot_atlas_bytes(bytes, Some(count)) {
                atlases.insert((skin, key), atlas);
            }
        }
        Self {
            atlases,
            strips: OnceLock::new(),
        }
    }

    fn key_for(skin: MascotSkin, state: AgentActivityState) -> &'static str {
        match skin {
            MascotSkin::NakrothAbyssalEmblem => "emblem",
            MascotSkin::MinimalPulse => "idle",
            _ => match state {
                AgentActivityState::Idle => "doze",
                AgentActivityState::Thinking | AgentActivityState::Compacting => "think",
                AgentActivityState::Typing | AgentActivityState::ExecutingTool => "typing",
                AgentActivityState::WaitingApproval => "plead",
                AgentActivityState::ErrorWarning => "worry",
                AgentActivityState::Celebrating => "celebrate",
            },
        }
    }

    pub fn atlas_for(
        &self,
        skin: MascotSkin,
        state: AgentActivityState,
    ) -> Option<&(Arc<RenderImage>, usize)> {
        self.atlases.get(&(skin, Self::key_for(skin, state)))
    }

    pub fn frames_for(&self, skin: MascotSkin, state: AgentActivityState) -> Option<&[Arc<RenderImage>]> {
        let strips = self.strips.get_or_init(|| {
            let mut map = HashMap::new();
            for &(s, k, bytes, count) in EMBEDDED_MASCOT_ENTRIES {
                if let Ok(frames) = slice_horizontal_strip_bytes(bytes, Some(count)) {
                    map.insert((s, k), frames);
                }
            }
            map
        });
        strips.get(&(skin, Self::key_for(skin, state))).map(Vec::as_slice)
    }
}

pub fn mascot_strip_asset_path(skin: MascotSkin, state: AgentActivityState) -> &'static str {
    match skin {
        MascotSkin::NakrothAbyssalEmblem => "mascot/nakroth-emblem-strip.png",
        MascotSkin::MinimalPulse => "mascot/idle.png",
        MascotSkin::NakrothDimensionBreaker => match state {
            AgentActivityState::Idle => "mascot/db-doze-strip.png",
            AgentActivityState::Thinking | AgentActivityState::Compacting => "mascot/db-think-strip.png",
            AgentActivityState::Typing | AgentActivityState::ExecutingTool => "mascot/db-typing-strip.png",
            AgentActivityState::WaitingApproval => "mascot/db-plead-strip.png",
            AgentActivityState::ErrorWarning => "mascot/db-worry-strip.png",
            AgentActivityState::Celebrating => "mascot/db-celebrate-strip.png",
        },
        MascotSkin::NakrothDefaultExecutioner => match state {
            AgentActivityState::Idle => "mascot/doze-strip.png",
            AgentActivityState::Thinking | AgentActivityState::Compacting => "mascot/think-strip.png",
            AgentActivityState::Typing | AgentActivityState::ExecutingTool => "mascot/typing-strip.png",
            AgentActivityState::WaitingApproval => "mascot/plead-strip.png",
            AgentActivityState::ErrorWarning => "mascot/worry-strip.png",
            AgentActivityState::Celebrating => "mascot/celebrate-strip.png",
        },
    }
}

#[derive(Debug, Clone)]
pub struct MascotAnimator {
    pub skin: MascotSkin,
    pub state: AgentActivityState,
    pub frame_index: usize,
    pub frame_count: usize,
}

impl Default for MascotAnimator {
    fn default() -> Self {
        Self {
            skin: MascotSkin::NakrothDefaultExecutioner,
            state: AgentActivityState::Idle,
            frame_index: 0,
            frame_count: 15,
        }
    }
}

impl MascotAnimator {
    pub fn set_state(&mut self, next: AgentActivityState) {
        if self.state != next {
            self.state = next;
            self.frame_index = 0;
        }
    }

    pub fn current_frame_count(&self) -> usize {
        MascotRenderAtlas::global()
            .atlas_for(self.skin, self.state)
            .map(|(_, count)| *count)
            .unwrap_or(1)
    }

    /// Returns the multi-frame `Arc<gpui::RenderImage>` atlas and active frame index
    /// (exact `nakroth` `window.paint_image` pattern — ZERO white flash / texture churn!).
    pub fn current_atlas_and_frame(&self) -> Option<(Arc<RenderImage>, usize)> {
        let (atlas, count) = MascotRenderAtlas::global().atlas_for(self.skin, self.state)?;
        if *count == 0 {
            return None;
        }
        Some((atlas.clone(), self.frame_index % *count))
    }

    /// Returns the pre-sliced `Arc<gpui::RenderImage>` for the current frame (zero static strip!).
    pub fn current_render_image(&self) -> Option<Arc<RenderImage>> {
        let frames = MascotRenderAtlas::global().frames_for(self.skin, self.state)?;
        if frames.is_empty() {
            return None;
        }
        Some(frames[self.frame_index % frames.len()].clone())
    }

    /// Returns `false` when Idle (0% CPU check), `true` when actively animating.
    pub fn tick_frame(&mut self) -> bool {
        if self.state == AgentActivityState::Idle {
            return false;
        }
        let n = self.current_frame_count().max(1);
        self.frame_index = (self.frame_index + 1) % n;
        true
    }

    /// Advances 1 frame for continuous live sprite animation (including ambient Doze on Idle).
    pub fn tick_live_frame(&mut self) -> bool {
        let n = self.current_frame_count();
        if n <= 1 {
            return false;
        }
        self.frame_index = (self.frame_index + 1) % n;
        true
    }
}

/// Renders the animated Hero Nakroth mascot using `nakroth`'s exact GPU `canvas` + `window.paint_image`
/// multi-frame `RenderImage` path (1 stable GPU texture per strip, 0 flicker, 0 white flash!).
pub fn render_mascot_canvas(animator: &MascotAnimator, height: f32) -> Div {
    let width = if animator.skin == MascotSkin::NakrothAbyssalEmblem {
        height
    } else {
        height * 60.0 / 72.0
    };
    if let Some((image, frame)) = animator.current_atlas_and_frame() {
        div()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .child(
                canvas(
                    |_bounds, _window, _cx| (),
                    move |bounds, (), window, _cx| {
                        let _ = window.paint_image(
                            bounds,
                            Corners::default(),
                            image.clone(),
                            frame,
                            false,
                        );
                    },
                )
                .size_full(),
            )
    } else {
        div()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .child(img("mascot/idle.png").w(px(width)).h(px(height)))
    }
}
