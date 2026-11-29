use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileCoord {
    pub col: u32,
    pub row: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Dirty-region GPU tile cache (default 64x64 tiles) so blinking cursors and
/// 48x48 animated mascots only re-rasterize the exact tiles they touch.
pub struct TileCache {
    tile_size: u32,
    viewport_width: u32,
    viewport_height: u32,
    dirty_tiles: HashSet<TileCoord>,
    generation: u64,
}

impl TileCache {
    pub fn new(viewport_width: u32, viewport_height: u32, tile_size: u32) -> Self {
        let mut cache = Self {
            tile_size: tile_size.max(32),
            viewport_width,
            viewport_height,
            dirty_tiles: HashSet::new(),
            generation: 0,
        };
        cache.invalidate_all();
        cache
    }

    pub fn resize(&mut self, viewport_width: u32, viewport_height: u32) {
        if self.viewport_width != viewport_width || self.viewport_height != viewport_height {
            self.viewport_width = viewport_width;
            self.viewport_height = viewport_height;
            self.invalidate_all();
        }
    }

    pub fn total_tiles(&self) -> usize {
        let cols = self.viewport_width.div_ceil(self.tile_size) as usize;
        let rows = self.viewport_height.div_ceil(self.tile_size) as usize;
        cols * rows
    }

    pub fn invalidate_all(&mut self) {
        self.dirty_tiles.clear();
        let cols = self.viewport_width.div_ceil(self.tile_size);
        let rows = self.viewport_height.div_ceil(self.tile_size);
        for row in 0..rows {
            for col in 0..cols {
                self.dirty_tiles.insert(TileCoord { col, row });
            }
        }
        self.generation += 1;
    }

    pub fn mark_dirty_rect(&mut self, rect: DirtyRect) {
        if rect.width == 0 || rect.height == 0 {
            return;
        }
        let max_col = self.viewport_width.div_ceil(self.tile_size).saturating_sub(1);
        let max_row = self.viewport_height.div_ceil(self.tile_size).saturating_sub(1);
        let c0 = (rect.x / self.tile_size).min(max_col);
        let r0 = (rect.y / self.tile_size).min(max_row);
        let c1 = ((rect.x + rect.width.saturating_sub(1)) / self.tile_size).min(max_col);
        let r1 = ((rect.y + rect.height.saturating_sub(1)) / self.tile_size).min(max_row);
        for row in r0..=r1 {
            for col in c0..=c1 {
                self.dirty_tiles.insert(TileCoord { col, row });
            }
        }
        self.generation += 1;
    }

    pub fn take_dirty_tiles(&mut self) -> Vec<TileCoord> {
        let mut tiles: Vec<TileCoord> = self.dirty_tiles.drain().collect();
        tiles.sort_by_key(|t| (t.row, t.col));
        tiles
    }

    pub fn dirty_count(&self) -> usize {
        self.dirty_tiles.len()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}
