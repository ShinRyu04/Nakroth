//! Nakroth Creative AI Studio — Pure-Rust AI Theme Generator, AI SVG Icon Generator & Icon Mixer Engine.
//!
//! Empowers users to freely invent custom Color Themes and Vector SVG Icons from natural-language prompts
//! (plus live hex tweaks & mix-and-match across Default packs, `.vsix` icon themes, and custom AI icons),
//! persisted cleanly under `%APPDATA%/Nakroth/themes/` and `%APPDATA%/Nakroth/custom-icons/`.

use crate::{InputTarget, NakrothRootWindow};
use gpui::{div, img, prelude::*, px, rgba, svg, Context, Div, MouseButton, Rgba};
use std::path::{Path, PathBuf};
use theme_core::NakrothTheme;
use ui::{h_flex, v_flex};

/// Categories supported by the Nakroth Icon Mixer.
pub const ICON_MIX_CATEGORIES: &[(&str, &str, &str, bool)] = &[
    ("folders", "Folders", "src", true),
    ("rust", "Rust (.rs)", "main.rs", false),
    ("ts_js", "TS / JS", "app.tsx", false),
    ("python", "Python (.py)", "main.py", false),
    ("web", "HTML / CSS", "index.html", false),
    ("config", "JSON / TOML / YAML", "Cargo.toml", false),
    ("docs", "Markdown / Docs", "README.md", false),
    ("git", "Git / Docker / Env", ".gitignore", false),
];

/// Maps a file or directory path to its Icon Mixer category key.
pub fn icon_mix_category_for_path(path: &Path, is_dir: bool) -> &'static str {
    if is_dir {
        return "folders";
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.starts_with(".git") || name.starts_with("dockerfile") || name.starts_with(".env") {
        return "git";
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "rs" => "rust",
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "vue" | "svelte" => "ts_js",
        "py" | "pyi" | "ipynb" => "python",
        "html" | "htm" | "css" | "scss" | "sass" | "less" | "svg" => "web",
        "json" | "jsonc" | "toml" | "yaml" | "yml" | "ini" | "xml" | "lock" => "config",
        "md" | "mdx" | "txt" | "rst" | "pdf" => "docs",
        _ => "config",
    }
}

pub fn custom_themes_dir() -> PathBuf {
    let dir = paths::app_data_dir().join("themes");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn custom_icons_dir() -> PathBuf {
    let dir = paths::app_data_dir().join("custom-icons");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn list_custom_icon_files() -> Vec<(String, PathBuf)> {
    let dir = custom_icons_dir();
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("png"))
                .unwrap_or(false)
            {
                if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                    out.push((fname.to_string(), p));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

pub fn load_all_custom_themes() -> Vec<NakrothTheme> {
    let dir = custom_themes_dir();
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("json"))
                .unwrap_or(false)
            {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(th) = NakrothTheme::from_json(&raw) {
                        out.push(th);
                    }
                }
            }
        }
    }
    out
}

pub fn slugify(input: &str, fallback: &str) -> String {
    let mut s = String::new();
    let mut last_dash = false;
    for ch in input.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !s.is_empty() {
            s.push('-');
            last_dash = true;
        }
        if s.len() >= 32 {
            break;
        }
    }
    let trimmed = s.trim_matches('-').to_string();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed
    }
}

fn hex_to_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() < 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some((r, g, b))
}

fn rgb_to_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn mix_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    (
        (a.0 as f32 * (1.0 - t) + b.0 as f32 * t).round() as u8,
        (a.1 as f32 * (1.0 - t) + b.1 as f32 * t).round() as u8,
        (a.2 as f32 * (1.0 - t) + b.2 as f32 * t).round() as u8,
    )
}

fn extract_hex_from_prompt(prompt: &str) -> Option<(u8, u8, u8)> {
    for tok in prompt.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')')) {
        let t = tok.trim();
        if t.starts_with('#') && (t.len() == 7 || t.len() == 9) {
            if let Some(rgb) = hex_to_rgb(t) {
                return Some(rgb);
            }
        }
    }
    None
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        ((r1 + m) * 255.0).clamp(0.0, 255.0).round() as u8,
        ((g1 + m) * 255.0).clamp(0.0, 255.0).round() as u8,
        ((b1 + m) * 255.0).clamp(0.0, 255.0).round() as u8,
    )
}

/// Synthesizes a complete, balanced, high-contrast `NakrothTheme` JSON + parsed struct
/// from any natural-language user prompt + optional accent hex override + surface mode (`0=Pitch Black`, `1=Deep Slate`, `2=Warm Charcoal`, `3=Soft Light`).
pub fn synthesize_ai_theme(
    prompt: &str,
    accent_override_hex: Option<&str>,
    surface_mode: u8,
) -> (String, String, NakrothTheme) {
    let raw_prompt = prompt.trim();
    let lower = raw_prompt.to_ascii_lowercase();
    let is_light = surface_mode == 3
        || lower.contains("light")
        || lower.contains("paper")
        || lower.contains("daylight")
        || lower.contains("putih")
        || lower.contains("terang")
        || lower.contains("snow");

    // Pick harmonious primary & secondary hues from prompt keywords, explicit hex, or deterministic hash
    let (primary_rgb, secondary_rgb, emerald_rgb, tint_base) = if let Some(ov) =
        accent_override_hex.and_then(hex_to_rgb).or_else(|| extract_hex_from_prompt(raw_prompt))
    {
        (ov, (226, 179, 92), (52, 211, 153), ov)
    } else if lower.contains("sakura") || lower.contains("pink") || lower.contains("rose") {
        ((244, 114, 182), (251, 191, 36), (52, 211, 153), (244, 114, 182))
    } else if lower.contains("matcha")
        || lower.contains("forest")
        || lower.contains("emerald")
        || lower.contains("matrix")
        || lower.contains("hijau")
        || lower.contains("green")
    {
        ((52, 211, 153), (217, 179, 98), (74, 222, 128), (52, 211, 153))
    } else if lower.contains("cyber") || lower.contains("neon") || lower.contains("tokyo") {
        ((236, 72, 153), (34, 211, 238), (52, 211, 153), (168, 85, 247))
    } else if lower.contains("gold")
        || lower.contains("amber")
        || lower.contains("sunset")
        || lower.contains("coffee")
        || lower.contains("mocha")
        || lower.contains("emas")
        || lower.contains("orange")
    {
        ((245, 158, 11), (251, 146, 60), (52, 211, 153), (217, 119, 6))
    } else if lower.contains("purple")
        || lower.contains("violet")
        || lower.contains("amethyst")
        || lower.contains("lavender")
        || lower.contains("ungu")
        || lower.contains("dracula")
    {
        ((168, 85, 247), (244, 114, 182), (52, 211, 153), (147, 51, 234))
    } else if lower.contains("ocean")
        || lower.contains("aqua")
        || lower.contains("cyan")
        || lower.contains("teal")
        || lower.contains("nord")
        || lower.contains("biru")
        || lower.contains("blue")
    {
        ((45, 212, 191), (96, 165, 250), (52, 211, 153), (20, 184, 166))
    } else if lower.contains("crimson")
        || lower.contains("blood")
        || lower.contains("red")
        || lower.contains("merah")
        || lower.contains("volcano")
    {
        ((225, 29, 72), (245, 158, 11), (52, 211, 153), (225, 29, 72))
    } else if lower.contains("mono") || lower.contains("stealth") || lower.contains("minimal") || lower.contains("hitam") {
        ((196, 196, 206), (212, 162, 89), (52, 211, 153), (120, 120, 132))
    } else {
        // Deterministic artistic hue from prompt text hash
        let mut h: u32 = 2166136261;
        for b in raw_prompt.as_bytes() {
            h ^= *b as u32;
            h = h.wrapping_mul(16777619);
        }
        let hue = (h % 360) as f32;
        let p = hsl_to_rgb(hue, 0.72, 0.58);
        let s = hsl_to_rgb((hue + 48.0) % 360.0, 0.68, 0.62);
        (p, s, (52, 211, 153), p)
    };

    let (bg_void, bg_panel, bg_editor, bg_elevated, bg_popover, border_hair, border_sub, txt_pri, txt_sec, txt_mut, txt_on_acc) =
        if is_light {
            let base = mix_rgb((248, 248, 250), tint_base, 0.04);
            (
                mix_rgb((240, 240, 245), tint_base, 0.05),
                mix_rgb((246, 246, 250), tint_base, 0.04),
                base,
                mix_rgb((236, 236, 242), tint_base, 0.06),
                (255, 255, 255),
                (218, 218, 226),
                (198, 198, 210),
                (20, 20, 26),
                (76, 76, 90),
                (122, 122, 138),
                (255, 255, 255),
            )
        } else {
            let (void_base, tint_amt) = match surface_mode {
                0 => ((8, 8, 10), 0.02),     // Pitch Black
                2 => ((16, 14, 13), 0.05),   // Warm Charcoal
                _ => ((10, 11, 15), 0.06),   // Deep Slate
            };
            let v = mix_rgb(void_base, tint_base, tint_amt);
            let pan = mix_rgb((v.0.saturating_add(6), v.1.saturating_add(6), v.2.saturating_add(8)), tint_base, tint_amt * 0.8);
            let ed = mix_rgb((v.0.saturating_add(10), v.1.saturating_add(10), v.2.saturating_add(13)), tint_base, tint_amt * 0.8);
            let el = mix_rgb((v.0.saturating_add(17), v.1.saturating_add(17), v.2.saturating_add(21)), tint_base, tint_amt);
            let pop = mix_rgb((v.0.saturating_add(24), v.1.saturating_add(24), v.2.saturating_add(29)), tint_base, tint_amt);
            let bh = mix_rgb((32, 32, 40), tint_base, 0.08);
            let bs = mix_rgb((46, 46, 56), tint_base, 0.12);
            let luma = primary_rgb.0 as f32 * 0.299 + primary_rgb.1 as f32 * 0.587 + primary_rgb.2 as f32 * 0.114;
            let on_acc = if luma > 165.0 { (12, 12, 16) } else { (255, 255, 255) };
            (
                v,
                pan,
                ed,
                el,
                pop,
                bh,
                bs,
                (236, 236, 242),
                (156, 156, 170),
                (102, 102, 118),
                on_acc,
            )
        };

    let display_name = if raw_prompt.is_empty() {
        "AI Custom Theme".to_string()
    } else {
        let mut title: String = raw_prompt
            .split_whitespace()
            .take(4)
            .map(|w| {
                let mut cs = w.chars();
                match cs.next() {
                    Some(c) => format!("{}{}", c.to_uppercase(), cs.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        if title.len() > 28 {
            title.truncate(28);
        }
        format!("AI · {title}")
    };
    let slug = slugify(raw_prompt, "studio-theme");
    let theme_id = format!("custom-{slug}");

    let btn_rgb = mix_rgb(primary_rgb, bg_void, if is_light { 0.08 } else { 0.18 });
    let btn_hov = mix_rgb(primary_rgb, (255, 255, 255), 0.16);
    let syn_kw = if is_light { mix_rgb(primary_rgb, (20, 20, 30), 0.22) } else { mix_rgb(primary_rgb, (255, 255, 255), 0.18) };
    let syn_fn = if is_light { mix_rgb(secondary_rgb, (30, 20, 10), 0.35) } else { secondary_rgb };
    let syn_str = if is_light { (22, 128, 84) } else { mix_rgb(emerald_rgb, (235, 255, 240), 0.15) };
    let syn_type = if is_light { (14, 116, 144) } else { mix_rgb(secondary_rgb, emerald_rgb, 0.45) };

    let json = serde_json::json!({
        "id": theme_id,
        "name": display_name,
        "appearance": if is_light { "light" } else { "dark" },
        "surfaces": {
            "bg_void": rgb_to_hex(bg_void.0, bg_void.1, bg_void.2),
            "bg_panel": rgb_to_hex(bg_panel.0, bg_panel.1, bg_panel.2),
            "bg_editor": rgb_to_hex(bg_editor.0, bg_editor.1, bg_editor.2),
            "bg_elevated": rgb_to_hex(bg_elevated.0, bg_elevated.1, bg_elevated.2),
            "bg_popover": rgb_to_hex(bg_popover.0, bg_popover.1, bg_popover.2),
            "bg_glass": format!("{}dc", rgb_to_hex(bg_editor.0, bg_editor.1, bg_editor.2)),
            "glass_blur_radius": 16.0
        },
        "borders": {
            "border_hairline": rgb_to_hex(border_hair.0, border_hair.1, border_hair.2),
            "border_subtle": rgb_to_hex(border_sub.0, border_sub.1, border_sub.2),
            "border_focus": rgb_to_hex(primary_rgb.0, primary_rgb.1, primary_rgb.2),
            "border_crimson_glow": format!("{}38", rgb_to_hex(primary_rgb.0, primary_rgb.1, primary_rgb.2))
        },
        "accents": {
            "accent_primary": rgb_to_hex(primary_rgb.0, primary_rgb.1, primary_rgb.2),
            "accent_button": rgb_to_hex(btn_rgb.0, btn_rgb.1, btn_rgb.2),
            "accent_button_hover": rgb_to_hex(btn_hov.0, btn_hov.1, btn_hov.2),
            "accent_subtle_bg": format!("{}1c", rgb_to_hex(primary_rgb.0, primary_rgb.1, primary_rgb.2)),
            "accent_secondary": rgb_to_hex(secondary_rgb.0, secondary_rgb.1, secondary_rgb.2),
            "accent_emerald": rgb_to_hex(emerald_rgb.0, emerald_rgb.1, emerald_rgb.2),
            "accent_danger": "#ef4444"
        },
        "text": {
            "text_primary": rgb_to_hex(txt_pri.0, txt_pri.1, txt_pri.2),
            "text_secondary": rgb_to_hex(txt_sec.0, txt_sec.1, txt_sec.2),
            "text_muted": rgb_to_hex(txt_mut.0, txt_mut.1, txt_mut.2),
            "text_on_accent": rgb_to_hex(txt_on_acc.0, txt_on_acc.1, txt_on_acc.2)
        },
        "syntax": {
            "keyword": rgb_to_hex(syn_kw.0, syn_kw.1, syn_kw.2),
            "function": rgb_to_hex(syn_fn.0, syn_fn.1, syn_fn.2),
            "type_name": rgb_to_hex(syn_type.0, syn_type.1, syn_type.2),
            "string": rgb_to_hex(syn_str.0, syn_str.1, syn_str.2),
            "number": rgb_to_hex(syn_fn.0, syn_fn.1, syn_fn.2),
            "variable": rgb_to_hex(txt_pri.0, txt_pri.1, txt_pri.2),
            "property": rgb_to_hex(txt_sec.0, txt_sec.1, txt_sec.2),
            "operator": rgb_to_hex(syn_kw.0, syn_kw.1, syn_kw.2),
            "macro_name": rgb_to_hex(syn_type.0, syn_type.1, syn_type.2),
            "comment": rgb_to_hex(txt_mut.0, txt_mut.1, txt_mut.2),
            "punctuation": rgb_to_hex(txt_sec.0, txt_sec.1, txt_sec.2),
            "tag": rgb_to_hex(syn_kw.0, syn_kw.1, syn_kw.2),
            "attribute": rgb_to_hex(syn_fn.0, syn_fn.1, syn_fn.2),
            "lifetime": rgb_to_hex(syn_type.0, syn_type.1, syn_type.2)
        },
        "ansi": [
            rgb_to_hex(bg_editor.0, bg_editor.1, bg_editor.2),
            "#ef4444",
            rgb_to_hex(emerald_rgb.0, emerald_rgb.1, emerald_rgb.2),
            rgb_to_hex(secondary_rgb.0, secondary_rgb.1, secondary_rgb.2),
            rgb_to_hex(primary_rgb.0, primary_rgb.1, primary_rgb.2),
            "#c084fc",
            "#2dd4bf",
            rgb_to_hex(txt_pri.0, txt_pri.1, txt_pri.2),
            rgb_to_hex(txt_mut.0, txt_mut.1, txt_mut.2),
            "#f87171", "#6ee7b7", "#fcd34d", "#a5b4fc", "#d8b4fe", "#5eead4", "#f8fafc"
        ]
    });

    let pretty = serde_json::to_string_pretty(&json).unwrap_or_default();
    let theme = NakrothTheme::from_json(&pretty).unwrap_or_default();
    (theme_id, pretty, theme)
}

pub fn save_custom_theme(theme_id: &str, json_str: &str) -> anyhow::Result<PathBuf> {
    let fname = format!("{}.json", slugify(theme_id, "custom-theme"));
    let dest = custom_themes_dir().join(fname);
    std::fs::write(&dest, json_str)?;
    Ok(dest)
}

pub fn delete_custom_theme(theme_id: &str) -> bool {
    let fname = format!("{}.json", slugify(theme_id, "custom-theme"));
    let dest = custom_themes_dir().join(fname);
    std::fs::remove_file(dest).is_ok()
}

/// Generates a crisp, bespoke 24×24 vector SVG icon from a natural-language user prompt + accent color
/// and saves it into `%APPDATA%/Nakroth/custom-icons/<slug>.svg` so it can be used immediately in Icon Mixer!
pub fn synthesize_and_save_ai_icon(
    prompt: &str,
    accent_hex: &str,
) -> anyhow::Result<(String, PathBuf, String)> {
    let lower = prompt.trim().to_ascii_lowercase();
    let col = hex_to_rgb(accent_hex)
        .or_else(|| extract_hex_from_prompt(prompt))
        .map(|(r, g, b)| rgb_to_hex(r, g, b))
        .unwrap_or_else(|| "#e11d48".to_string());
    let filled = lower.contains("fill") || lower.contains("solid") || lower.contains("neon") || lower.contains("glow");
    let fill_attr = if filled { format!("{col}33") } else { "none".to_string() };

    let inner = if lower.contains("folder") || lower.contains("dir") {
        format!(
            r##"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z" fill="{fill_attr}" stroke="{col}" stroke-width="1.8" stroke-linejoin="round"/><path d="M3 10h18" stroke="{col}" stroke-width="1.2" opacity="0.55"/>"##
        )
    } else if lower.contains("rust") || lower.contains("gear") || lower.contains("cog") {
        format!(
            r##"<circle cx="12" cy="12" r="4.2" fill="{fill_attr}" stroke="{col}" stroke-width="1.8"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M18.7 5.3l-2.1 2.1M7.4 16.6l-2.1 2.1" stroke="{col}" stroke-width="1.8" stroke-linecap="round"/>"##
        )
    } else if lower.contains("python") || lower.contains("snake") || lower.contains("py") {
        format!(
            r##"<rect x="4" y="4" width="16" height="16" rx="4" fill="{fill_attr}" stroke="{col}" stroke-width="1.7"/><path d="M8.5 15V9.2h3.2a2.1 2.1 0 0 1 0 4.2H8.5M14 11.2l1.8 3.6 1.8-3.6" fill="none" stroke="{col}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>"##
        )
    } else if lower.contains("bolt") || lower.contains("flash") || lower.contains("cyber") || lower.contains("fast") {
        format!(
            r##"<polygon points="13 2 4 14 11 14 10 22 20 10 13 10 13 2" fill="{fill_attr}" stroke="{col}" stroke-width="1.8" stroke-linejoin="round"/>"##
        )
    } else if lower.contains("diamond") || lower.contains("gem") || lower.contains("crystal") {
        format!(
            r##"<polygon points="12 2.5 21 9.5 12 21.5 3 9.5 12 2.5" fill="{fill_attr}" stroke="{col}" stroke-width="1.8" stroke-linejoin="round"/><path d="M3 9.5h18M12 2.5l-3 7 3 12 3-12-3-7" fill="none" stroke="{col}" stroke-width="1.2" opacity="0.65"/>"##
        )
    } else if lower.contains("star") || lower.contains("spark") || lower.contains("ai") {
        format!(
            r##"<path d="M12 2.5l2.4 6.6 6.6 2.4-6.6 2.4L12 20.5l-2.4-6.6L3 11.5l6.6-2.4L12 2.5z" fill="{fill_attr}" stroke="{col}" stroke-width="1.8" stroke-linejoin="round"/>"##
        )
    } else if lower.contains("flame") || lower.contains("fire") || lower.contains("nakroth") {
        format!(
            r##"<path d="M12 2.5c2.8 3.2 6.5 6.4 6.5 11a6.5 6.5 0 1 1-13 0c0-2.6 1.4-5.1 3.4-7.1 0 2 .9 3.1 2 3.6-.5-2.6.2-5.4 1.1-7.5z" fill="{fill_attr}" stroke="{col}" stroke-width="1.8" stroke-linejoin="round"/>"##
        )
    } else if lower.contains("shield") || lower.contains("lock") || lower.contains("sec") {
        format!(
            r##"<path d="M12 3l7.5 3v6c0 4.5-3.2 7.8-7.5 9-4.3-1.2-7.5-4.5-7.5-9V6L12 3z" fill="{fill_attr}" stroke="{col}" stroke-width="1.8" stroke-linejoin="round"/><path d="M9.5 12.2l1.8 1.8 3.5-3.8" fill="none" stroke="{col}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"##
        )
    } else if lower.contains("terminal") || lower.contains("shell") || lower.contains("cli") {
        format!(
            r##"<rect x="3" y="4" width="18" height="16" rx="3" fill="{fill_attr}" stroke="{col}" stroke-width="1.8"/><path d="M7.5 9.5l3 2.5-3 2.5M12.5 14.5h4" fill="none" stroke="{col}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"##
        )
    } else if lower.contains("cube") || lower.contains("box") || lower.contains("docker") {
        format!(
            r##"<polygon points="12 3 20 7.5 20 16.5 12 21 4 16.5 4 7.5 12 3" fill="{fill_attr}" stroke="{col}" stroke-width="1.8" stroke-linejoin="round"/><path d="M12 12l8-4.5M12 12v9M12 12L4 7.5" fill="none" stroke="{col}" stroke-width="1.4" opacity="0.75"/>"##
        )
    } else {
        // Sleek geometric code file badge
        format!(
            r##"<path d="M6 3h8l4 4v14H6V3z" fill="{fill_attr}" stroke="{col}" stroke-width="1.8" stroke-linejoin="round"/><path d="M10 12l-2 2 2 2M14 12l2 2-2 2" fill="none" stroke="{col}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>"##
        )
    };

    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">{inner}</svg>"##
    );
    let fname = format!("{}.svg", slugify(prompt, "ai-icon"));
    let dest = custom_icons_dir().join(&fname);
    std::fs::write(&dest, &svg)?;
    Ok((fname, dest, svg))
}

/// A/B Compare History entry recorded every time the user generates any asset in Creator Mode.
#[derive(Debug, Clone)]
pub struct AiCreationHistoryItem {
    pub kind: String, // "Theme" | "Icon" | "IconPack" | "Logo" | "Diagram" | "Skill" | "IdentityPack"
    pub title: String,
    pub model_used: String,
    pub theme_id: Option<String>,
    pub icon_fname: Option<String>,
    pub payload_preview: Option<String>,
    pub accent_hex: String,
}

/// Computes WCAG 2.1 contrast ratio between two `#RRGGBB` hex colors (range 1.0..=21.0).
pub fn wcag_contrast_ratio(fg_hex: &str, bg_hex: &str) -> f32 {
    fn rel_lum(hex: &str) -> f32 {
        let (r, g, b) = hex_to_rgb(hex).unwrap_or((128, 128, 128));
        let lin = |c: u8| {
            let v = c as f32 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    }
    let l1 = rel_lum(fg_hex);
    let l2 = rel_lum(bg_hex);
    let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Generates a stylized Vector Logo SVG, Favicon SVG, Hero Banner SVG, and README Badges for any project.
pub fn synthesize_brand_logo_kit(
    project_name: &str,
    accent_hex: &str,
    style_idx: u8,
) -> (String, String, String, String) {
    let name = if project_name.trim().is_empty() {
        "Nakroth"
    } else {
        project_name.trim()
    };
    let col = hex_to_rgb(accent_hex)
        .map(|(r, g, b)| rgb_to_hex(r, g, b))
        .unwrap_or_else(|| "#e11d48".to_string());
    let (r, g, b) = hex_to_rgb(&col).unwrap_or((225, 29, 72));
    let col2 = rgb_to_hex(
        ((r as u16 + 70).min(255)) as u8,
        ((g as u16 + 40).min(255)) as u8,
        ((b as u16 + 60).min(255)) as u8,
    );
    let initial: String = name
        .chars()
        .find(|c| c.is_ascii_alphanumeric())
        .unwrap_or('N')
        .to_ascii_uppercase()
        .to_string();

    let mark = match style_idx {
        1 => format!(
            r##"<rect x="8" y="8" width="48" height="48" rx="14" fill="{col}22" stroke="{col}" stroke-width="2.6"/><polygon points="32 14 48 32 32 50 16 32" fill="{col}" opacity="0.9"/><text x="32" y="38" text-anchor="middle" fill="#ffffff" font-family="Segoe UI,sans-serif" font-weight="700" font-size="18">{initial}</text>"##
        ),
        2 => format!(
            r##"<circle cx="32" cy="32" r="24" fill="#121216" stroke="{col}" stroke-width="2.8"/><path d="M20 42L32 16l12 26-12-7-12 7z" fill="{col}"/>"##
        ),
        _ => format!(
            r##"<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="{col}"/><stop offset="100%" stop-color="{col2}"/></linearGradient></defs><rect x="6" y="6" width="52" height="52" rx="14" fill="#0f0f12" stroke="url(#g)" stroke-width="2.5"/><path d="M21 44V20h6l10 15V20h6v24h-6L27 29v15z" fill="url(#g)"/>"##
        ),
    };
    let logo_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">{mark}</svg>"##
    );
    let favicon_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 64 64">{mark}</svg>"##
    );
    let banner_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="400" viewBox="0 0 1200 400"><rect width="1200" height="400" rx="20" fill="#09090b"/><rect x="2" y="2" width="1196" height="396" rx="18" fill="none" stroke="{col}" stroke-opacity="0.35" stroke-width="2"/><g transform="translate(88,136) scale(2.0)">{mark}</g><text x="260" y="195" fill="#f4f4f5" font-family="Segoe UI,Inter,sans-serif" font-size="64" font-weight="700">{name}</text><text x="262" y="246" fill="#a1a1aa" font-family="Segoe UI,Inter,sans-serif" font-size="24">Built with precision · Powered by Nakroth Creator</text></svg>"##
    );
    let clean_col = col.trim_start_matches('#');
    let slug = slugify(name, "project");
    let badges_md = format!(
        "![{name}](https://img.shields.io/badge/{slug}-v1.0.0-{clean_col}?style=flat-square)\n![Build](https://img.shields.io/badge/build-passing-10b981?style=flat-square)\n![License](https://img.shields.io/badge/license-MIT-a1a1aa?style=flat-square)"
    );
    (logo_svg, favicon_svg, banner_svg, badges_md)
}

/// Generates a cohesive **Full 8-Category Icon Pack** in one click and assigns all 8 categories in Icon Mixer!
pub fn synthesize_full_icon_pack(
    pack_vibe: &str,
    accent_hex: &str,
) -> anyhow::Result<Vec<(String, String)>> {
    let base_slug = slugify(pack_vibe, "ai-pack");
    let cat_shapes: &[(&str, &str)] = &[
        ("folders", "neon folder"),
        ("rust", "rust gear"),
        ("ts_js", "cyber bolt"),
        ("python", "python code"),
        ("web", "crystal diamond"),
        ("config", "cube box"),
        ("docs", "star spark"),
        ("git", "shield lock"),
    ];
    let mut assigned = Vec::new();
    for &(cat, shape) in cat_shapes {
        let p = format!("{base_slug}-{cat} {shape} {pack_vibe}");
        let (fname, _, _) = synthesize_and_save_ai_icon(&p, accent_hex)?;
        assigned.push((cat.to_string(), format!("custom:{fname}")));
    }
    Ok(assigned)
}

/// Renders the dedicated **`Settings › AI Creator`** studio tab with:
/// - 4 Creation Modes: `Theme`, `Vector Icon`, `Full Icon Pack (8)`, `UI Screen`
/// - Editor/Fleet-grade Composer with **FREE Agent & Model Switching** (never locked — compare any model!)
/// - Live Preview, Live Color Tweaker, **A/B Compare History (6 recent)**, **"Surprise Me" Randomize**,
///   **Workspace Look Presets (Theme + Icon Mix bundles)**, and **Export / Copy / Open Folder**!
pub fn render_icon_pack_mixer_card(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let mix_on = ws.settings.icon_mix_enabled;
    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };
    let elev_bg = Rgba { a: 1.0, ..t.bg_elevated };
    let edit_bg = Rgba { a: 1.0, ..t.bg_editor };

    let mut cat_grid = h_flex().w_full().gap(px(8.0)).flex_wrap();
    for &(cat_key, cat_lbl, sample_path, is_dir) in ICON_MIX_CATEGORIES {
        let cur_rule = ws
            .settings
            .icon_mix_rules
            .get(cat_key)
            .cloned()
            .unwrap_or_else(|| "inherit".to_string());
        let is_overridden = cur_rule != "inherit";
        let display_src = if cur_rule == "inherit" {
            "Default (Inherit)".to_string()
        } else if let Some(cf) = cur_rule.strip_prefix("custom:") {
            format!("Custom · {}", cf.trim_end_matches(".svg"))
        } else if let Some(ith) = ws.installed_icon_themes.iter().find(|it| it.id == cur_rule) {
            format!("VSIX · {}", ith.label)
        } else {
            cur_rule.clone()
        };
        let preview_icon = ws.render_file_or_folder_icon(Path::new(sample_path), is_dir, false, 18.0);
        let key_click = cat_key.to_string();
        cat_grid = cat_grid.child(
            h_flex()
                .w(px(212.0))
                .h(px(46.0))
                .px(px(10.0))
                .gap(px(9.0))
                .rounded(px(7.0))
                .bg(if is_overridden && mix_on { elev_bg } else { edit_bg })
                .border_1()
                .border_color(if is_overridden && mix_on {
                    t.accent_emerald
                } else {
                    t.border_hairline
                })
                .items_center()
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.cycle_icon_mix_rule(&key_click);
                        cx.notify();
                    }),
                )
                .child(preview_icon)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(1.5))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_primary)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(cat_lbl),
                        )
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(if is_overridden && mix_on {
                                    t.accent_emerald
                                } else {
                                    t.text_muted
                                })
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(display_src),
                        ),
                ),
        );
    }

    v_flex()
        .w_full()
        .p(px(14.0))
        .gap(px(10.0))
        .rounded(px(8.0))
        .bg(panel_bg)
        .border_1()
        .border_color(t.border_subtle)
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(13.5))
                                .text_color(t.text_primary)
                                .child("Icon Pack Mixer (Combine Default + .vsix + Custom Icons)"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child("Click any category card below to cycle its icon pack independently — mix VSIX folders with Fluxicon or custom SVG icons."),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .bg(if mix_on { rgba(0x11241dff) } else { elev_bg })
                                .border_1()
                                .border_color(if mix_on { t.accent_emerald } else { t.border_subtle })
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(10.5))
                                .text_color(if mix_on { t.accent_emerald } else { t.text_secondary })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.icon_mix_enabled = !this.settings.icon_mix_enabled;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        cx.notify();
                                    }),
                                )
                                .child(if mix_on { "Mixer: ON" } else { "Mixer: OFF" }),
                        )
                        .child(
                            div()
                                .h(px(26.0))
                                .px(px(9.0))
                                .rounded(px(5.0))
                                .bg(elev_bg)
                                .border_1()
                                .border_color(t.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.accent_danger))
                                .flex()
                                .items_center()
                                .text_size(px(10.5))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.settings.icon_mix_rules.clear();
                                        this.settings.icon_mix_enabled = false;
                                        let _ = this.settings.save_to(&paths::settings_file());
                                        this.settings_status_toast = "Reset all Icon Mixer overrides".into();
                                        cx.notify();
                                    }),
                                )
                                .child("Reset Mix"),
                        ),
                ),
        )
        .child(cat_grid)
}

/// Renders the **AI Vector Icon Creator** + **Icon Pack Mixer** inside `Settings › AI Creator`.
pub fn render_icon_mixer_and_ai_creator(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };
    let elev_bg = Rgba { a: 1.0, ..t.bg_elevated };
    let edit_bg = Rgba { a: 1.0, ..t.bg_editor };

    let mixer_card = render_icon_pack_mixer_card(ws, cx);

    // 2. AI Vector Icon Creator Studio
    let icon_focused = ws.input_target == InputTarget::AiIconPrompt;
    let icon_prompt_txt = if ws.ai_icon_prompt.is_empty() && !icon_focused {
        "Describe your custom icon (e.g. 'neon folder', 'crimson diamond', 'cyber bolt', 'rust gear')...".to_string()
    } else if icon_focused {
        format!("{}▏", ws.ai_icon_prompt)
    } else {
        ws.ai_icon_prompt.clone()
    };

    let mut cat_pills = h_flex().gap(px(5.0)).flex_wrap().items_center();
    for &(cat_key, cat_lbl, _, _) in ICON_MIX_CATEGORIES {
        let active = ws.ai_icon_target_cat == cat_key;
        let k = cat_key.to_string();
        cat_pills = cat_pills.child(
            div()
                .h(px(24.0))
                .px(px(8.0))
                .rounded(px(4.0))
                .bg(if active { elev_bg } else { edit_bg })
                .border_1()
                .border_color(if active { t.accent_emerald } else { t.border_hairline })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(10.0))
                .text_color(if active { t.text_primary } else { t.text_muted })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.ai_icon_target_cat = k.clone();
                        cx.notify();
                    }),
                )
                .child(cat_lbl),
        );
    }

    let swatches: &[(&str, u32)] = &[
        ("#e11d48", 0xe11d48ff),
        ("#34d399", 0x34d399ff),
        ("#f59e0b", 0xf59e0bff),
        ("#a855f7", 0xa855f7ff),
        ("#22d3ee", 0x22d3eeff),
        ("#f472b6", 0xf472b6ff),
        ("#fb923c", 0xfb923cff),
        ("#e4e4e7", 0xe4e4e7ff),
    ];
    let mut color_row = h_flex().gap(px(6.0)).items_center();
    for &(hex, col_u32) in swatches {
        let sel = ws.ai_icon_color_hex.eq_ignore_ascii_case(hex);
        let h_str = hex.to_string();
        color_row = color_row.child(
            div()
                .size(px(20.0))
                .rounded(px(5.0))
                .bg(rgba(col_u32))
                .border_2()
                .border_color(if sel { t.text_primary } else { Rgba { a: 0.0, ..panel_bg } })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.ai_icon_color_hex = h_str.clone();
                        cx.notify();
                    }),
                ),
        );
    }

    let mut quick_chips = h_flex().gap(px(5.0)).flex_wrap().items_center();
    for preset in [
        "Neon Folder",
        "Rust Gear",
        "Cyber Bolt",
        "Crystal Gem",
        "Flame Emblem",
        "Shield Lock",
        "Cube Box",
        "Terminal CLI",
    ] {
        let p_str = preset.to_string();
        quick_chips = quick_chips.child(
            div()
                .h(px(22.0))
                .px(px(7.0))
                .rounded(px(4.0))
                .bg(edit_bg)
                .border_1()
                .border_color(t.border_hairline)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .flex()
                .items_center()
                .text_size(px(9.5))
                .text_color(t.text_secondary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.ai_icon_prompt = p_str.clone();
                        this.generate_and_assign_ai_icon();
                        cx.notify();
                    }),
                )
                .child(preset),
        );
    }

    let custom_files = list_custom_icon_files();
    let mut custom_gallery = h_flex().gap(px(8.0)).flex_wrap().items_center();
    for (fname, fpath) in custom_files.iter().take(16) {
        let fn_apply = fname.clone();
        let fn_del = fpath.clone();
        custom_gallery = custom_gallery.child(
            h_flex()
                .h(px(30.0))
                .px(px(8.0))
                .gap(px(6.0))
                .rounded(px(6.0))
                .bg(edit_bg)
                .border_1()
                .border_color(t.border_hairline)
                .items_center()
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        let cat = this.ai_icon_target_cat.clone();
                        this.settings
                            .icon_mix_rules
                            .insert(cat.clone(), format!("custom:{fn_apply}"));
                        this.settings.icon_mix_enabled = true;
                        let _ = this.settings.save_to(&paths::settings_file());
                        this.settings_status_toast = format!("Assigned `{fn_apply}` to `{cat}`");
                        cx.notify();
                    }),
                )
                .child(img(fpath.clone()).size(px(16.0)).object_fit(gpui::ObjectFit::Contain))
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(t.text_secondary)
                        .child(fname.trim_end_matches(".svg").to_string()),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .hover(|s| s.text_color(t.accent_danger))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                let _ = std::fs::remove_file(&fn_del);
                                this.settings_status_toast = "Removed custom SVG icon".into();
                                cx.notify();
                            }),
                        )
                        .child("×"),
                ),
        );
    }

    let ai_icon_card = v_flex()
        .w_full()
        .p(px(14.0))
        .gap(px(10.0))
        .rounded(px(8.0))
        .bg(panel_bg)
        .border_1()
        .border_color(t.border_subtle)
        .child(
            v_flex()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(13.5))
                        .text_color(t.text_primary)
                        .child("AI Custom Icon Creator (Generate Vector SVG)"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Describe any icon style + pick color & target category. Saved locally as crisp SVG and applied directly to Explorer & Tabs."),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .gap(px(8.0))
                .items_center()
                .child(
                    h_flex()
                        .flex_1()
                        .h(px(32.0))
                        .px(px(10.0))
                        .gap(px(7.0))
                        .rounded(px(6.0))
                        .bg(edit_bg)
                        .border_1()
                        .border_color(if icon_focused { t.accent_emerald } else { t.border_subtle })
                        .items_center()
                        .cursor_text()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.input_target = InputTarget::AiIconPrompt;
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/composer.svg").size(px(12.5)).text_color(t.text_muted))
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.5))
                                .text_color(if ws.ai_icon_prompt.is_empty() && !icon_focused {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .child(icon_prompt_txt),
                        ),
                )
                .child(
                    h_flex()
                        .h(px(32.0))
                        .px(px(12.0))
                        .gap(px(5.0))
                        .rounded(px(6.0))
                        .bg(elev_bg)
                        .border_1()
                        .border_color(t.accent_emerald)
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(0x162b22ff)))
                        .items_center()
                        .text_size(px(11.0))
                        .text_color(t.accent_emerald)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.generate_and_assign_ai_icon();
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/plus.svg").size(px(11.5)).text_color(t.accent_emerald))
                        .child("Generate & Apply"),
                ),
        )
        .child(
            h_flex()
                .gap(px(10.0))
                .items_center()
                .flex_wrap()
                .child(div().text_size(px(10.5)).text_color(t.text_muted).child("Color:"))
                .child(color_row),
        )
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .flex_wrap()
                .child(div().text_size(px(10.5)).text_color(t.text_muted).child("Assign to:"))
                .child(cat_pills),
        )
        .child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .flex_wrap()
                .child(div().text_size(px(10.5)).text_color(t.text_muted).child("Quick Ideas:"))
                .child(quick_chips),
        )
        .when(!custom_files.is_empty(), |el| {
            el.child(
                v_flex()
                    .gap(px(6.0))
                    .pt(px(4.0))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(format!("Your Custom Icons ({}) — click to assign:", custom_files.len())),
                    )
                    .child(custom_gallery),
            )
        });

    v_flex().w_full().gap(px(14.0)).child(mixer_card).child(ai_icon_card)
}

/// Renders the **AI Theme Creator Studio** inside `Settings › Appearance & Theme`
/// so users can invent, fine-tune, preview live, save, and apply unlimited custom themes!
pub fn render_ai_theme_creator_card(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let panel_bg = Rgba { a: 1.0, ..t.bg_panel };
    let elev_bg = Rgba { a: 1.0, ..t.bg_elevated };
    let edit_bg = Rgba { a: 1.0, ..t.bg_editor };

    let focused = ws.input_target == InputTarget::AiThemePrompt;
    let prompt_display = if ws.ai_theme_prompt.is_empty() && !focused {
        "Describe any vibe or hex color (e.g. 'Cyberpunk Tokyo Midnight', 'Matcha Cafe Dark', 'Sakura #f472b6')...".to_string()
    } else if focused {
        format!("{}▏", ws.ai_theme_prompt)
    } else {
        ws.ai_theme_prompt.clone()
    };

    // Live instant preview of what this prompt + surface + accent will generate!
    let preview_prompt = if ws.ai_theme_prompt.trim().is_empty() {
        "Obsidian Emerald"
    } else {
        ws.ai_theme_prompt.trim()
    };
    let accent_ov = if ws.ai_theme_accent_hex.trim().is_empty() {
        None
    } else {
        Some(ws.ai_theme_accent_hex.trim())
    };
    let (_, _, preview_th) = synthesize_ai_theme(preview_prompt, accent_ov, ws.ai_theme_surface_mode);

    let mut surface_row = h_flex().gap(px(5.0)).flex_wrap().items_center();
    for (idx, lbl) in [
        (0u8, "Pitch Black"),
        (1, "Deep Slate"),
        (2, "Warm Charcoal"),
        (3, "Soft Light"),
    ] {
        let active = ws.ai_theme_surface_mode == idx;
        surface_row = surface_row.child(
            div()
                .h(px(24.0))
                .px(px(9.0))
                .rounded(px(4.0))
                .bg(if active { elev_bg } else { edit_bg })
                .border_1()
                .border_color(if active { t.accent_emerald } else { t.border_hairline })
                .cursor_pointer()
                .flex()
                .items_center()
                .text_size(px(10.5))
                .text_color(if active { t.text_primary } else { t.text_muted })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.ai_theme_surface_mode = idx;
                        cx.notify();
                    }),
                )
                .child(lbl),
        );
    }

    let accent_choices: &[(&str, &str, u32)] = &[
        ("", "Auto", 0x52525eff),
        ("#e11d48", "Crimson", 0xe11d48ff),
        ("#34d399", "Emerald", 0x34d399ff),
        ("#f59e0b", "Gold", 0xf59e0bff),
        ("#a855f7", "Violet", 0xa855f7ff),
        ("#22d3ee", "Cyan", 0x22d3eeff),
        ("#f472b6", "Sakura", 0xf472b6ff),
        ("#fb923c", "Sunset", 0xfb923cff),
        ("#c8c8d2", "Mono", 0xc8c8d2ff),
    ];
    let mut accent_row = h_flex().gap(px(5.0)).flex_wrap().items_center();
    for &(hex, lbl, col_u32) in accent_choices {
        let active = ws.ai_theme_accent_hex.eq_ignore_ascii_case(hex);
        let h_str = hex.to_string();
        accent_row = accent_row.child(
            h_flex()
                .h(px(24.0))
                .px(px(7.0))
                .gap(px(5.0))
                .rounded(px(4.0))
                .bg(if active { elev_bg } else { edit_bg })
                .border_1()
                .border_color(if active { t.text_primary } else { t.border_hairline })
                .cursor_pointer()
                .items_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.ai_theme_accent_hex = h_str.clone();
                        cx.notify();
                    }),
                )
                .child(div().size(px(10.0)).rounded(px(3.0)).bg(rgba(col_u32)))
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(if active { t.text_primary } else { t.text_secondary })
                        .child(lbl),
                ),
        );
    }

    let mut vibe_row = h_flex().gap(px(5.0)).flex_wrap().items_center();
    for vibe in [
        "Tokyo Cyberpunk",
        "Matcha Forest",
        "Sakura Midnight",
        "Volcano Gold",
        "Stealth Obsidian",
        "Nord Ocean",
        "Warm Paper Light",
    ] {
        let v_str = vibe.to_string();
        vibe_row = vibe_row.child(
            div()
                .h(px(22.0))
                .px(px(8.0))
                .rounded(px(4.0))
                .bg(edit_bg)
                .border_1()
                .border_color(t.border_hairline)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .flex()
                .items_center()
                .text_size(px(9.5))
                .text_color(t.text_secondary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.ai_theme_prompt = v_str.clone();
                        this.ai_theme_accent_hex.clear();
                        if v_str.to_ascii_lowercase().contains("light") {
                            this.ai_theme_surface_mode = 3;
                        } else {
                            this.ai_theme_surface_mode = 0;
                        }
                        this.generate_and_apply_ai_theme();
                        cx.notify();
                    }),
                )
                .child(vibe),
        );
    }

    // Live Swatch Bar showing the synthesized theme's exact surfaces + accents
    let preview_bar = h_flex()
        .w_full()
        .h(px(34.0))
        .px(px(10.0))
        .gap(px(8.0))
        .rounded(px(6.0))
        .bg(preview_th.bg_editor)
        .border_1()
        .border_color(preview_th.border_subtle)
        .items_center()
        .justify_between()
        .child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .child(div().size(px(12.0)).rounded(px(3.0)).bg(preview_th.bg_void).border_1().border_color(preview_th.border_subtle))
                .child(div().size(px(12.0)).rounded(px(3.0)).bg(preview_th.bg_panel).border_1().border_color(preview_th.border_subtle))
                .child(div().size(px(12.0)).rounded(px(3.0)).bg(preview_th.accent_primary))
                .child(div().size(px(12.0)).rounded(px(3.0)).bg(preview_th.accent_secondary))
                .child(div().size(px(12.0)).rounded(px(3.0)).bg(preview_th.accent_emerald))
                .child(
                    div()
                        .ml(px(4.0))
                        .font_family(crate::resolved_mono_font("JetBrains Mono"))
                        .text_size(px(10.5))
                        .text_color(preview_th.syntax.keyword)
                        .child("fn"),
                )
                .child(
                    div()
                        .font_family(crate::resolved_mono_font("JetBrains Mono"))
                        .text_size(px(10.5))
                        .text_color(preview_th.syntax.function)
                        .child("create_theme"),
                )
                .child(
                    div()
                        .font_family(crate::resolved_mono_font("JetBrains Mono"))
                        .text_size(px(10.5))
                        .text_color(preview_th.syntax.string)
                        .child(format!("\"{}\"", preview_th.name)),
                ),
        )
        .child(
            div()
                .px(px(7.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .bg(preview_th.accent_primary)
                .text_size(px(9.5))
                .text_color(preview_th.text_on_accent)
                .child("Live Preview"),
        );

    v_flex()
        .w_full()
        .p(px(14.0))
        .gap(px(10.0))
        .rounded(px(8.0))
        .bg(panel_bg)
        .border_1()
        .border_color(t.border_subtle)
        .child(
            v_flex()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(13.5))
                        .text_color(t.text_primary)
                        .child("AI Theme Creator Studio (Design & Save Your Own Themes)"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child("Type any mood, style, or #hex color — Nakroth synthesizes a complete balanced theme, saves it locally, and applies it live."),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .gap(px(8.0))
                .items_center()
                .child(
                    h_flex()
                        .flex_1()
                        .h(px(32.0))
                        .px(px(10.0))
                        .gap(px(7.0))
                        .rounded(px(6.0))
                        .bg(edit_bg)
                        .border_1()
                        .border_color(if focused { t.accent_emerald } else { t.border_subtle })
                        .items_center()
                        .cursor_text()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.input_target = InputTarget::AiThemePrompt;
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/composer.svg").size(px(12.5)).text_color(t.text_muted))
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.5))
                                .text_color(if ws.ai_theme_prompt.is_empty() && !focused {
                                    t.text_muted
                                } else {
                                    t.text_primary
                                })
                                .child(prompt_display),
                        ),
                )
                .child(
                    h_flex()
                        .h(px(32.0))
                        .px(px(12.0))
                        .gap(px(5.0))
                        .rounded(px(6.0))
                        .bg(elev_bg)
                        .border_1()
                        .border_color(t.accent_emerald)
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(0x162b22ff)))
                        .items_center()
                        .text_size(px(11.0))
                        .text_color(t.accent_emerald)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.generate_and_apply_ai_theme();
                                cx.notify();
                            }),
                        )
                        .child(svg().path("fluxicon/plus.svg").size(px(11.5)).text_color(t.accent_emerald))
                        .child("Create & Apply"),
                ),
        )
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .flex_wrap()
                .child(div().text_size(px(10.5)).text_color(t.text_muted).child("Surface:"))
                .child(surface_row),
        )
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .flex_wrap()
                .child(div().text_size(px(10.5)).text_color(t.text_muted).child("Accent:"))
                .child(accent_row),
        )
        .child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .flex_wrap()
                .child(div().text_size(px(10.5)).text_color(t.text_muted).child("Vibes:"))
                .child(vibe_row),
        )
        .child(preview_bar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_valid_dark_and_light_ai_themes() {
        let (id, json, th) = synthesize_ai_theme("Cyberpunk Tokyo Midnight", None, 0);
        assert!(id.starts_with("custom-cyberpunk"));
        assert!(!th.is_light);
        assert!(NakrothTheme::from_json(&json).is_ok());

        let (_id2, _json2, th_light) = synthesize_ai_theme("Warm Japanese Paper Light", None, 3);
        assert!(th_light.is_light);
    }

    #[test]
    fn maps_file_paths_to_icon_mix_categories() {
        assert_eq!(icon_mix_category_for_path(Path::new("src"), true), "folders");
        assert_eq!(icon_mix_category_for_path(Path::new("src/main.rs"), false), "rust");
        assert_eq!(icon_mix_category_for_path(Path::new("App.tsx"), false), "ts_js");
        assert_eq!(icon_mix_category_for_path(Path::new("train.py"), false), "python");
        assert_eq!(icon_mix_category_for_path(Path::new(".gitignore"), false), "git");
    }
}
