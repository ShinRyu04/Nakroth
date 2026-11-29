use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AtlasKey {
    pub kind: AtlasItemKind,
    pub hash: u64,
    pub scale_x100: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AtlasItemKind {
    Glyph,
    FluxIconSvg,
    MascotFrame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Dynamic shelf-packing DirectX texture atlas for glyphs, SVG icons, and mascot strips.
pub struct DirectXAtlas {
    width: u32,
    height: u32,
    cursor_x: u32,
    cursor_y: u32,
    shelf_height: u32,
    entries: HashMap<AtlasKey, AtlasRect>,
    pub hits: u64,
    pub misses: u64,
}

impl DirectXAtlas {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width: width.max(256),
            height: height.max(256),
            cursor_x: 1,
            cursor_y: 1,
            shelf_height: 0,
            entries: HashMap::new(),
            hits: 0,
            misses: 0,
        }
    }

    pub fn get(&mut self, key: &AtlasKey) -> Option<AtlasRect> {
        if let Some(&rect) = self.entries.get(key) {
            self.hits += 1;
            Some(rect)
        } else {
            self.misses += 1;
            None
        }
    }

    pub fn insert(&mut self, key: AtlasKey, w: u32, h: u32) -> Option<AtlasRect> {
        if let Some(&existing) = self.entries.get(&key) {
            return Some(existing);
        }
        let pw = w.saturating_add(2);
        let ph = h.saturating_add(2);
        if self.cursor_x + pw > self.width {
            self.cursor_x = 1;
            self.cursor_y = self.cursor_y.saturating_add(self.shelf_height + 2);
            self.shelf_height = 0;
        }
        if self.cursor_y + ph > self.height {
            // Reset atlas when full (caller re-uploads visible frame glyphs)
            self.clear();
        }
        if self.cursor_x + pw > self.width || self.cursor_y + ph > self.height {
            return None;
        }
        let rect = AtlasRect {
            x: self.cursor_x,
            y: self.cursor_y,
            width: w,
            height: h,
        };
        self.cursor_x += pw;
        self.shelf_height = self.shelf_height.max(ph);
        self.entries.insert(key, rect);
        Some(rect)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.cursor_x = 1;
        self.cursor_y = 1;
        self.shelf_height = 0;
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
