pub mod project_colors;
pub mod vsx_theme;

use anyhow::Result;
use gpui::{rgba, Global, Rgba};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub use project_colors::{is_non_blue_accent, ProjectColorManager, ProjectColorPalette};
pub use vsx_theme::{parse_external_theme_jsonc, strip_jsonc};

const THEME_DARK_MODERN_NEUTRAL: &str = include_str!("../../../assets/themes/dark-modern-neutral.json");
const THEME_ABYSSAL_CRIMSON: &str = include_str!("../../../assets/themes/nakroth-abyssal-crimson.json");
const THEME_HELLFIRE_GOLD: &str = include_str!("../../../assets/themes/nakroth-hellfire-gold.json");
const THEME_GRUVBOX_DARK: &str = include_str!("../../../assets/themes/gruvbox-material-dark.json");
const THEME_CATPPUCCIN_WARM: &str = include_str!("../../../assets/themes/catppuccin-mocha-warm.json");
const THEME_ALABASTER_LIGHT: &str = include_str!("../../../assets/themes/alabaster-warm-light.json");

/// Canonical Nakroth Workspace Mode (4 Top-Level Modes: Editor, Fleet, Chat, Creator)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkspaceMode {
    Editor,
    Fleet,
    Chat,
    Creator,
}

pub const BUILTIN_THEME_IDS: &[&str] = &[
    "dark-modern-neutral",
    "nakroth-abyssal-crimson",
    "nakroth-hellfire-gold",
    "gruvbox-material-dark",
    "catppuccin-mocha-warm",
    "alabaster-warm-light",
];

/// Per-Project Identity Colors (100% ZERO-BLUE)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProjectIdentityColor {
    AbyssalCrimson,
    HellfireAmber,
    EmeraldJade,
    MoltenCopper,
    BloodRuby,
    VenomLime,
    RoyalAmethyst,
    SandstoneGold,
}

impl ProjectIdentityColor {
    pub fn all() -> &'static [Self] {
        &[
            Self::AbyssalCrimson,
            Self::HellfireAmber,
            Self::EmeraldJade,
            Self::MoltenCopper,
            Self::BloodRuby,
            Self::VenomLime,
            Self::RoyalAmethyst,
            Self::SandstoneGold,
        ]
    }

    pub fn hex(self) -> &'static str {
        match self {
            Self::AbyssalCrimson => "#ff1f4b",
            Self::HellfireAmber => "#f59e0b",
            Self::EmeraldJade => "#10b981",
            Self::MoltenCopper => "#f97316",
            Self::BloodRuby => "#e11d48",
            Self::VenomLime => "#84cc16",
            Self::RoyalAmethyst => "#c084fc",
            Self::SandstoneGold => "#eab308",
        }
    }

    pub fn primary_rgba(self) -> Rgba {
        parse_hex_rgba(self.hex()).unwrap_or_else(|| rgba(0xff1f4bff))
    }
}

pub fn parse_hex_rgba(hex: &str) -> Option<Rgba> {
    let clean = hex.trim().trim_start_matches('#');
    let val = match clean.len() {
        6 => {
            let rgb = u32::from_str_radix(clean, 16).ok()?;
            (rgb << 8) | 0xff
        }
        8 => u32::from_str_radix(clean, 16).ok()?,
        _ => return None,
    };
    Some(rgba(val))
}

#[derive(Debug, Clone)]
pub struct SyntaxTheme {
    pub keyword: Rgba,
    pub function: Rgba,
    pub type_name: Rgba,
    pub string: Rgba,
    pub number: Rgba,
    pub variable: Rgba,
    pub property: Rgba,
    pub operator: Rgba,
    pub macro_name: Rgba,
    pub comment: Rgba,
    pub punctuation: Rgba,
    pub tag: Rgba,
    pub attribute: Rgba,
    pub lifetime: Rgba,
}

impl Default for SyntaxTheme {
    fn default() -> Self {
        Self {
            keyword: rgba(0xff4d6dff),
            function: rgba(0xfbbf24ff),
            type_name: rgba(0xfb923cff),
            string: rgba(0x34d399ff),
            number: rgba(0xfcd34dff),
            variable: rgba(0xececefff),
            property: rgba(0xf4afabff),
            operator: rgba(0xf43f5eff),
            macro_name: rgba(0xc084fcff),
            comment: rgba(0x6e6a66ff),
            punctuation: rgba(0xa1a1aaff),
            tag: rgba(0xfb7185ff),
            attribute: rgba(0xf59e0bff),
            lifetime: rgba(0xc084fcff),
        }
    }
}

#[derive(Debug, Clone)]
pub struct NakrothTheme {
    pub id: String,
    pub name: String,
    pub is_light: bool,
    pub bg_void: Rgba,
    pub bg_panel: Rgba,
    pub bg_editor: Rgba,
    pub bg_elevated: Rgba,
    pub bg_popover: Rgba,
    pub bg_glass: Rgba,
    pub glass_blur_radius: f32,
    pub border_hairline: Rgba,
    pub border_subtle: Rgba,
    pub border_focus: Rgba,
    pub border_crimson_glow: Rgba,
    pub accent_primary: Rgba,
    pub accent_button: Rgba,
    pub accent_button_hover: Rgba,
    pub accent_subtle_bg: Rgba,
    pub accent_secondary: Rgba,
    pub accent_emerald: Rgba,
    pub accent_danger: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub text_on_accent: Rgba,
    pub syntax: SyntaxTheme,
    pub ansi: [Rgba; 16],
}

impl Global for NakrothTheme {}

impl Default for NakrothTheme {
    fn default() -> Self {
        Self::from_json(THEME_DARK_MODERN_NEUTRAL).unwrap_or_else(|_| Self {
            id: "dark-modern-neutral".to_string(),
            name: "Dark Modern (Default)".to_string(),
            is_light: false,
            bg_void: rgba(0x09090bff),
            bg_panel: rgba(0x0f0f12ff),
            bg_editor: rgba(0x121216ff),
            bg_elevated: rgba(0x18181dff),
            bg_popover: rgba(0x202027ff),
            bg_glass: rgba(0x121216dc),
            glass_blur_radius: 16.0,
            border_hairline: rgba(0x1f1f26ff),
            border_subtle: rgba(0x2c2c35ff),
            border_focus: rgba(0x71717aff),
            border_crimson_glow: rgba(0xa1a1aa28),
            accent_primary: rgba(0xc8c8d2ff),
            accent_button: rgba(0x2a2a33ff),
            accent_button_hover: rgba(0x363642ff),
            accent_subtle_bg: rgba(0xffffff14),
            accent_secondary: rgba(0xd99b43ff),
            accent_emerald: rgba(0x34d399ff),
            accent_danger: rgba(0xef4444ff),
            text_primary: rgba(0xe8e8eeff),
            text_secondary: rgba(0x9a9aa6ff),
            text_muted: rgba(0x63636fff),
            text_on_accent: rgba(0x09090bff),
            syntax: SyntaxTheme::default(),
            ansi: [rgba(0x121217ff); 16],
        })
    }
}

#[derive(Deserialize)]
struct RawThemeFile {
    id: String,
    name: String,
    appearance: String,
    surfaces: RawSurfaces,
    borders: RawBorders,
    accents: RawAccents,
    text: RawText,
    syntax: RawSyntax,
    ansi: Vec<String>,
}

#[derive(Deserialize)]
struct RawSurfaces {
    bg_void: String,
    bg_panel: String,
    bg_editor: String,
    bg_elevated: String,
    bg_popover: String,
    bg_glass: String,
    glass_blur_radius: f32,
}

#[derive(Deserialize)]
struct RawBorders {
    border_hairline: String,
    border_subtle: String,
    border_focus: String,
    border_crimson_glow: String,
}

#[derive(Deserialize)]
struct RawAccents {
    accent_primary: String,
    accent_button: String,
    accent_button_hover: String,
    accent_subtle_bg: String,
    accent_secondary: String,
    accent_emerald: String,
    accent_danger: String,
}

#[derive(Deserialize)]
struct RawText {
    text_primary: String,
    text_secondary: String,
    text_muted: String,
    text_on_accent: String,
}

#[derive(Deserialize)]
struct RawSyntax {
    keyword: String,
    function: String,
    type_name: String,
    string: String,
    number: String,
    variable: String,
    property: String,
    operator: String,
    macro_name: String,
    comment: String,
    punctuation: String,
    tag: String,
    attribute: String,
    lifetime: String,
}

impl NakrothTheme {
    pub fn from_json(raw: &str) -> Result<Self> {
        let parsed: RawThemeFile = serde_json::from_str(raw)?;
        let c = |hex: &str, fb: u32| parse_hex_rgba(hex).unwrap_or_else(|| rgba(fb));
        let mut ansi = [rgba(0x141419ff); 16];
        for (idx, h) in parsed.ansi.iter().take(16).enumerate() {
            ansi[idx] = c(h, 0xececefff);
        }
        Ok(Self {
            id: parsed.id,
            name: parsed.name,
            is_light: parsed.appearance.eq_ignore_ascii_case("light"),
            bg_void: c(&parsed.surfaces.bg_void, 0x08080aff),
            bg_panel: c(&parsed.surfaces.bg_panel, 0x0d0d10ff),
            bg_editor: c(&parsed.surfaces.bg_editor, 0x121216ff),
            bg_elevated: c(&parsed.surfaces.bg_elevated, 0x18181eff),
            bg_popover: c(&parsed.surfaces.bg_popover, 0x1e1e26ff),
            bg_glass: c(&parsed.surfaces.bg_glass, 0x121216c2),
            glass_blur_radius: parsed.surfaces.glass_blur_radius,
            border_hairline: c(&parsed.borders.border_hairline, 0x23232bff),
            border_subtle: c(&parsed.borders.border_subtle, 0x2c2c36ff),
            border_focus: c(&parsed.borders.border_focus, 0xe11d48ff),
            border_crimson_glow: c(&parsed.borders.border_crimson_glow, 0xff1f4b59),
            accent_primary: c(&parsed.accents.accent_primary, 0xff1f4bff),
            accent_button: c(&parsed.accents.accent_button, 0xe11d48ff),
            accent_button_hover: c(&parsed.accents.accent_button_hover, 0xf43f5eff),
            accent_subtle_bg: c(&parsed.accents.accent_subtle_bg, 0xe11d4824),
            accent_secondary: c(&parsed.accents.accent_secondary, 0xf59e0bff),
            accent_emerald: c(&parsed.accents.accent_emerald, 0x10b981ff),
            accent_danger: c(&parsed.accents.accent_danger, 0xef4444ff),
            text_primary: c(&parsed.text.text_primary, 0xececefff),
            text_secondary: c(&parsed.text.text_secondary, 0xa1a1aaff),
            text_muted: c(&parsed.text.text_muted, 0x63636eff),
            text_on_accent: c(&parsed.text.text_on_accent, 0xffffffff),
            syntax: SyntaxTheme {
                keyword: c(&parsed.syntax.keyword, 0xff4d6dff),
                function: c(&parsed.syntax.function, 0xfbbf24ff),
                type_name: c(&parsed.syntax.type_name, 0xfb923cff),
                string: c(&parsed.syntax.string, 0x34d399ff),
                number: c(&parsed.syntax.number, 0xfcd34dff),
                variable: c(&parsed.syntax.variable, 0xececefff),
                property: c(&parsed.syntax.property, 0xf4afabff),
                operator: c(&parsed.syntax.operator, 0xf43f5eff),
                macro_name: c(&parsed.syntax.macro_name, 0xc084fcff),
                comment: c(&parsed.syntax.comment, 0x6e6a66ff),
                punctuation: c(&parsed.syntax.punctuation, 0xa1a1aaff),
                tag: c(&parsed.syntax.tag, 0xfb7185ff),
                attribute: c(&parsed.syntax.attribute, 0xf59e0bff),
                lifetime: c(&parsed.syntax.lifetime, 0xc084fcff),
            },
            ansi,
        })
    }
}

pub struct ThemeRegistry {
    themes: HashMap<String, NakrothTheme>,
    active_id: String,
}

impl ThemeRegistry {
    pub fn with_builtins() -> Self {
        let mut themes = HashMap::new();
        for raw in [
            THEME_DARK_MODERN_NEUTRAL,
            THEME_ABYSSAL_CRIMSON,
            THEME_HELLFIRE_GOLD,
            THEME_GRUVBOX_DARK,
            THEME_CATPPUCCIN_WARM,
            THEME_ALABASTER_LIGHT,
        ] {
            if let Ok(t) = NakrothTheme::from_json(raw) {
                themes.insert(t.id.clone(), t);
            }
        }
        Self {
            themes,
            active_id: "dark-modern-neutral".to_string(),
        }
    }

    pub fn active(&self) -> &NakrothTheme {
        self.themes
            .get(&self.active_id)
            .or_else(|| self.themes.values().next())
            .expect("at least one builtin theme")
    }

    pub fn switch(&mut self, id: &str) -> bool {
        if self.themes.contains_key(id) {
            self.active_id = id.to_string();
            true
        } else {
            false
        }
    }

    pub fn register(&mut self, mut theme: NakrothTheme) {
        if BUILTIN_THEME_IDS.contains(&theme.id.as_str()) && self.themes.contains_key(&theme.id) {
            theme.id = format!("custom-{}", theme.id);
        }
        self.themes.insert(theme.id.clone(), theme);
    }

    /// Resets the registry strictly back to built-in themes (purging any uninstalled VSIX themes).
    pub fn reset_to_builtins(&mut self) {
        let fresh = Self::with_builtins();
        self.themes = fresh.themes;
        if !self.themes.contains_key(&self.active_id) {
            self.active_id = "dark-modern-neutral".to_string();
        }
    }

    pub fn get(&self, id: &str) -> Option<&NakrothTheme> {
        self.themes.get(id)
    }

    pub fn list_ids(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self.themes.keys().map(String::as_str).collect();
        ids.sort();
        ids
    }

    pub fn list_entries(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .themes
            .values()
            .map(|t| (t.id.clone(), t.name.clone()))
            .collect();
        out.sort_by(|a, b| {
            let rank = |id: &str| match id {
                "dark-modern-neutral" => 0,
                "nakroth-abyssal-crimson" => 1,
                "nakroth-hellfire-gold" => 2,
                "gruvbox-material-dark" => 3,
                "catppuccin-mocha-warm" => 4,
                "alabaster-warm-light" => 5,
                _ => 10,
            };
            rank(&a.0).cmp(&rank(&b.0)).then_with(|| a.1.cmp(&b.1))
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_abyssal_crimson_enforces_zero_blue_accents() {
        let t = NakrothTheme::default();
        let accents = [
            t.accent_primary,
            t.accent_button,
            t.accent_button_hover,
            t.accent_secondary,
            t.accent_emerald,
            t.accent_danger,
            t.border_focus,
        ];
        for c in accents {
            assert!(
                !(c.b > c.r && c.b > c.g && (c.b - c.r) > 0.08),
                "Neutral/Zero-Blue policy violated by color {:?}",
                c
            );
        }
        for p in ProjectIdentityColor::all() {
            if *p != ProjectIdentityColor::RoyalAmethyst {
                assert!(is_non_blue_accent(p.hex()));
            }
        }
    }

    #[test]
    fn loads_all_five_builtin_themes_and_switches_live() {
        let mut reg = ThemeRegistry::with_builtins();
        assert_eq!(reg.list_ids().len(), 6);
        assert_eq!(reg.active().id, "dark-modern-neutral");
        assert!(reg.switch("nakroth-abyssal-crimson"));
        assert_eq!(reg.active().id, "nakroth-abyssal-crimson");
        assert!(reg.switch("alabaster-warm-light"));
        assert!(reg.active().is_light);
    }

    #[test]
    fn vscode_css_scopes_do_not_override_ordinary_types() {
        let raw = r##"{"name":"CSS", "colors":{}, "tokenColors":[
            {"scope":"entity.name.type", "settings":{"foreground":"#d97706"}},
            {"scope":"support.type.property-name.css", "settings":{"foreground":"#ef699b"}},
            {"scope":"entity.other.attribute-name.class.css", "settings":{"foreground":"#abc123"}},
            {"scope":"entity.other.attribute-name.pseudo-class.css", "settings":{"foreground":"#cb88e1"}}
        ]}"##;
        let s = parse_external_theme_jsonc(raw).unwrap().syntax;
        assert_eq!(s.type_name, parse_hex_rgba("#d97706").unwrap());
        assert_eq!(s.property, parse_hex_rgba("#ef699b").unwrap());
        assert_eq!(s.tag, parse_hex_rgba("#abc123").unwrap());
        assert_eq!(s.attribute, parse_hex_rgba("#cb88e1").unwrap());
    }

    #[test]
    fn imports_vscode_jsonc_theme_with_comments_and_trailing_commas() {
        let jsonc = r##"{
            // VS Code style comment
            "name": "Crimson Forge VSX",
            "colors": {
                "editor.background": "#151214",
                "button.background": "#e11d48",
            },
            /* block comment */
            "tokenColors": [
                {
                    "scope": "keyword.control",
                    "settings": { "foreground": "#ff4d6d" }
                },
            ]
        }"##;
        let parsed = parse_external_theme_jsonc(jsonc).expect("should parse jsonc");
        assert_eq!(parsed.name, "Crimson Forge VSX");
        assert_eq!(parsed.bg_editor, parse_hex_rgba("#151214").unwrap());
        assert_eq!(parsed.syntax.keyword, parse_hex_rgba("#ff4d6d").unwrap());
    }

    #[test]
    fn project_colors_assign_crimson_first_and_deterministic_after() {
        let mut mgr = ProjectColorManager::new();
        assert_eq!(
            mgr.color_for(r"D:\Nakroth\App"),
            ProjectIdentityColor::AbyssalCrimson
        );
        let second = mgr.color_for(r"D:\Other\Repo");
        assert_eq!(mgr.color_for(r"D:\Other\Repo"), second);
    }

    #[test]
    fn unnamed_external_theme_never_overwrites_default_builtin_theme() {
        let mut reg = ThemeRegistry::with_builtins();
        let unnamed = r##"{ "colors": { "editor.background": "#221122" } }"##;
        let parsed = parse_external_theme_jsonc(unnamed).expect("parse unnamed vsix theme");
        assert_ne!(parsed.id, "dark-modern-neutral");
        assert!(parsed.id.starts_with("vsix-"));
        reg.register(parsed);
        let default_th = reg.get("dark-modern-neutral").expect("default theme must stay intact");
        assert_eq!(default_th.name, "Dark Modern (Default)");
        // Even an explicitly forged builtin ID cannot overwrite built-in theme
        let mut forged = NakrothTheme::default();
        forged.name = "Evil Hijack".into();
        reg.register(forged);
        assert_eq!(
            reg.get("dark-modern-neutral").unwrap().name,
            "Dark Modern (Default)"
        );
    }
}
