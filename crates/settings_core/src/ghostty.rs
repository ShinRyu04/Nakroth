use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GhosttyConfig {
    pub font_family: Option<String>,
    pub font_size: Option<f32>,
    pub background: Option<String>,
    pub foreground: Option<String>,
    pub cursor_style: Option<String>,
    pub window_padding_x: Option<f32>,
    pub window_padding_y: Option<f32>,
    pub palette: HashMap<u8, String>,
}

/// Parses `~/.config/ghostty/config` or `%APPDATA%\ghostty\config`.
pub fn parse_ghostty_config(raw: &str) -> GhosttyConfig {
    let mut cfg = GhosttyConfig::default();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"');
        match key {
            "font-family" => cfg.font_family = Some(val.to_string()),
            "font-size" => cfg.font_size = val.parse::<f32>().ok(),
            "background" => cfg.background = Some(val.to_string()),
            "foreground" => cfg.foreground = Some(val.to_string()),
            "cursor-style" => cfg.cursor_style = Some(val.to_string()),
            "window-padding-x" => cfg.window_padding_x = val.parse::<f32>().ok(),
            "window-padding-y" => cfg.window_padding_y = val.parse::<f32>().ok(),
            "palette" => {
                if let Some((idx_s, hex)) = val.split_once('=') {
                    if let Ok(idx) = idx_s.trim().parse::<u8>() {
                        cfg.palette.insert(idx, hex.trim().to_string());
                    }
                }
            }
            _ => {}
        }
    }
    cfg
}

pub fn load_ghostty_config_from(path: &Path) -> Option<GhosttyConfig> {
    let raw = fs::read_to_string(path).ok()?;
    Some(parse_ghostty_config(&raw))
}
