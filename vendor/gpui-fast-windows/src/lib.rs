pub mod device_recovery;
pub mod directx_atlas;
pub mod tile_cache;

pub const ALPHA_CORRECTION_HLSL: &str = include_str!("../shaders/alpha_correction.hlsl");
pub const COLOR_TEXT_RASTER_HLSL: &str = include_str!("../shaders/color_text_raster.hlsl");

pub use device_recovery::{DeviceRecoveryManager, DeviceState, FrameScheduler};
pub use directx_atlas::{AtlasItemKind, AtlasKey, AtlasRect, DirectXAtlas};
pub use tile_cache::{DirtyRect, TileCache, TileCoord};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shaders_embedded_and_valid() {
        assert!(ALPHA_CORRECTION_HLSL.contains("PSMain"));
        assert!(COLOR_TEXT_RASTER_HLSL.contains("PSMain"));
    }

    #[test]
    fn tile_cache_minimizes_dirty_region_for_mascot_update() {
        let mut cache = TileCache::new(1440, 900, 64);
        assert!(cache.total_tiles() > 300);
        let _ = cache.take_dirty_tiles();
        assert_eq!(cache.dirty_count(), 0);

        // 48x48 mascot inside 1440x900 window only dirties 1-4 tiles
        cache.mark_dirty_rect(DirtyRect {
            x: 1120,
            y: 70,
            width: 48,
            height: 48,
        });
        let dirty = cache.take_dirty_tiles();
        assert!(!dirty.is_empty() && dirty.len() <= 4);
    }

    #[test]
    fn frame_scheduler_sleeps_when_idle_or_minimized() {
        let mut sched = FrameScheduler::default();
        assert!(sched.next_frame_interval().is_none()); // 0% CPU when StaticNone & no input
        sched.has_animated_background = true;
        let bg = sched.next_frame_interval().unwrap();
        assert!(bg.as_millis() >= 40 && bg.as_millis() <= 43); // ~24fps
        sched.window_minimized = true;
        assert!(sched.next_frame_interval().is_none()); // 0% CPU when minimized
    }

    #[test]
    fn atlas_packs_and_caches_glyphs() {
        let mut atlas = DirectXAtlas::new(1024, 1024);
        let key = AtlasKey {
            kind: AtlasItemKind::Glyph,
            hash: 42,
            scale_x100: 135,
        };
        assert!(atlas.get(&key).is_none());
        let rect = atlas.insert(key, 12, 18).unwrap();
        assert_eq!(rect.width, 12);
        assert_eq!(atlas.get(&key), Some(rect));
        assert_eq!(atlas.hits, 1);
    }
}
