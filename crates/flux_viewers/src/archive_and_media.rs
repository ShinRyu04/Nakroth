use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveEntryInfo {
    pub name: String,
    pub uncompressed_size: u64,
    pub compressed_size: u64,
    pub compression_ratio_pct: f32,
    pub is_dir: bool,
}

pub fn list_zip_entries(path: &Path) -> Result<Vec<ArchiveEntryInfo>> {
    let f = File::open(path)?;
    let mut archive = zip::ZipArchive::new(f)?;
    let mut out = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let raw = entry.size();
        let comp = entry.compressed_size();
        let ratio = if raw > 0 {
            ((1.0 - (comp as f64 / raw as f64)) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            0.0
        };
        out.push(ArchiveEntryInfo {
            name: entry.name().to_string(),
            uncompressed_size: raw,
            compressed_size: comp,
            compression_ratio_pct: ratio,
            is_dir: entry.is_dir(),
        });
    }
    Ok(out)
}

pub fn preview_zip_entry_text(path: &Path, entry_name: &str, max_bytes: usize) -> Result<String> {
    let f = File::open(path)?;
    let mut archive = zip::ZipArchive::new(f)?;
    let mut entry = archive.by_name(entry_name)?;
    let mut buf = Vec::new();
    entry.by_ref().take(max_bytes as u64).read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Extracts plain text paragraphs from `.docx` (`word/document.xml`) without external tools.
pub fn extract_docx_text(path: &Path) -> Result<String> {
    let xml = preview_zip_entry_text(path, "word/document.xml", 4 * 1024 * 1024)?;
    let mut out = String::new();
    let mut in_tag = false;
    for ch in xml.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    Ok(out.trim().to_string())
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ImageEyedropperSample {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl ImageEyedropperSample {
    pub fn hex_rgb(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

pub fn sample_image_pixel(path: &Path, x: u32, y: u32) -> Result<ImageEyedropperSample> {
    let img = image::open(path)?.to_rgba8();
    let (w, h) = img.dimensions();
    let px = img.get_pixel(x.min(w.saturating_sub(1)), y.min(h.saturating_sub(1)));
    Ok(ImageEyedropperSample {
        x,
        y,
        width: w,
        height: h,
        r: px[0],
        g: px[1],
        b: px[2],
        a: px[3],
    })
}
