use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZenPomodoroState {
    pub zen_mode: bool,
    pub focus_minutes: u32,
    pub break_minutes: u32,
    pub seconds_remaining: u32,
    pub running: bool,
    pub completed_sessions: u32,
}

impl Default for ZenPomodoroState {
    fn default() -> Self {
        Self {
            zen_mode: false,
            focus_minutes: 25,
            break_minutes: 5,
            seconds_remaining: 25 * 60,
            running: false,
            completed_sessions: 0,
        }
    }
}

/// Optional opt-in Abyssal Typing Combo state (OFF by default — Fase 97).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TypingComboTracker {
    pub enabled: bool,
    pub combo_count: u32,
    pub max_combo: u32,
}

impl TypingComboTracker {
    pub fn record_keystroke(&mut self) {
        if !self.enabled {
            return;
        }
        self.combo_count = self.combo_count.saturating_add(1);
        if self.combo_count > self.max_combo {
            self.max_combo = self.combo_count;
        }
    }

    pub fn reset_streak(&mut self) {
        self.combo_count = 0;
    }
}

/// Exports a portable `.nakroth-profile` ZIP bundle containing settings, keybindings & metadata (Fase 98).
pub fn export_profile_bundle(
    dest_zip: &Path,
    settings_json: &str,
    keybindings_json: &str,
) -> std::io::Result<()> {
    let f = File::create(dest_zip)?;
    let mut zip = ZipWriter::new(f);
    let opts = SimpleFileOptions::default();
    zip.start_file("nakroth-profile.json", opts)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    zip.write_all(
        serde_json::json!({
            "format": "nakroth-profile-v1",
            "exported_at": chrono::Utc::now().to_rfc3339()
        })
        .to_string()
        .as_bytes(),
    )?;
    zip.start_file("settings.json", opts)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    zip.write_all(settings_json.as_bytes())?;
    zip.start_file("keybindings.json", opts)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    zip.write_all(keybindings_json.as_bytes())?;
    zip.finish()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    Ok(())
}

/// Imports a `.nakroth-profile` ZIP bundle and returns `(settings_json, keybindings_json)` (Fase 98).
pub fn import_profile_bundle(src_zip: &Path) -> std::io::Result<(String, String)> {
    let f = File::open(src_zip)?;
    let mut zip = ZipArchive::new(f)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    let mut settings = String::new();
    let mut keybindings = String::new();
    if let Ok(mut e) = zip.by_name("settings.json") {
        let _ = e.read_to_string(&mut settings);
    }
    if let Ok(mut e) = zip.by_name("keybindings.json") {
        let _ = e.read_to_string(&mut keybindings);
    }
    Ok((settings, keybindings))
}

/// Generates a trilingual (EN / ID / JA) `MANUAL.flux` interactive onboarding guide (Fase 99).
pub fn generate_trilingual_manual_flux() -> String {
    r#"# Nakroth IDE — Quick Start Guide / Panduan Cepat / クイックスタート

:::columns
### English (EN)
- `Ctrl+Shift+P` — Omni-Command Palette (120+ commands & Power Studios)
- `Ctrl+P` — Quick Open workspace files
- Right-click Mascot — Official 48-line Voice Soundboard & Skin Gallery

### Bahasa Indonesia (ID)
- `Ctrl+Shift+P` — Omni-Command Palette (120+ aksi & Power Studios)
- `Ctrl+P` — Buka file workspace instan
- Klik kanan Mascot — Soundboard 48 suara resmi & ganti skin

### 日本語 (JA)
- `Ctrl+Shift+P` — コマンドパレット (120+コマンド)
- `Ctrl+P` — クイックファイル検索
- マスコット右クリック — 梶裕貴27ボイス＆スキン切替
:::
"#
    .to_string()
}
