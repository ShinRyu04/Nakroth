use crate::{parse_hex_rgba, ProjectIdentityColor};
use gpui::Rgba;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

#[derive(Debug, Clone, Copy)]
pub struct ProjectColorPalette {
    pub kind: ProjectIdentityColor,
    pub primary: Rgba,
    pub subtle_bg: Rgba,
    pub glow: Rgba,
    pub border: Rgba,
}

impl ProjectColorPalette {
    pub fn from_kind(kind: ProjectIdentityColor) -> Self {
        let mut primary = kind.primary_rgba();
        primary.a = 1.0;
        let subtle_bg = Rgba { a: 0.14, ..primary };
        let glow = Rgba { a: 0.35, ..primary };
        let border = Rgba { a: 0.85, ..primary };
        Self {
            kind,
            primary,
            subtle_bg,
            glow,
            border,
        }
    }
}

#[derive(Debug, Default)]
pub struct ProjectColorManager {
    assignments: HashMap<String, ProjectIdentityColor>,
}

impl ProjectColorManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_color(&mut self, project_path: &str, color: ProjectIdentityColor) {
        self.assignments
            .insert(normalize_key(project_path), color);
    }

    pub fn color_for(&mut self, project_path: &str) -> ProjectIdentityColor {
        let key = normalize_key(project_path);
        if let Some(&c) = self.assignments.get(&key) {
            return c;
        }
        // First opened project always defaults to AbyssalCrimson
        let chosen = if self.assignments.is_empty() {
            ProjectIdentityColor::AbyssalCrimson
        } else {
            deterministic_color(&key)
        };
        self.assignments.insert(key, chosen);
        chosen
    }

    pub fn palette_for(&mut self, project_path: &str) -> ProjectColorPalette {
        ProjectColorPalette::from_kind(self.color_for(project_path))
    }

    pub fn parse_by_name(name: &str) -> Option<ProjectIdentityColor> {
        match name {
            "AbyssalCrimson" => Some(ProjectIdentityColor::AbyssalCrimson),
            "HellfireAmber" => Some(ProjectIdentityColor::HellfireAmber),
            "EmeraldJade" => Some(ProjectIdentityColor::EmeraldJade),
            "MoltenCopper" => Some(ProjectIdentityColor::MoltenCopper),
            "BloodRuby" => Some(ProjectIdentityColor::BloodRuby),
            "VenomLime" => Some(ProjectIdentityColor::VenomLime),
            "RoyalAmethyst" => Some(ProjectIdentityColor::RoyalAmethyst),
            "SandstoneGold" => Some(ProjectIdentityColor::SandstoneGold),
            _ => None,
        }
    }
}

fn normalize_key(path: &str) -> String {
    path.trim().replace('\\', "/").to_ascii_lowercase()
}

fn deterministic_color(key: &str) -> ProjectIdentityColor {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    let idx = (hasher.finish() as usize) % ProjectIdentityColor::all().len();
    ProjectIdentityColor::all()[idx]
}

pub fn is_non_blue_accent(hex: &str) -> bool {
    if let Some(c) = parse_hex_rgba(hex) {
        !(c.b > c.r && c.b > c.g)
    } else {
        false
    }
}
