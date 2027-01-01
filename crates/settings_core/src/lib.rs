pub mod ghostty;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiDensity {
    Compact,
    Comfortable,
    Spacious,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedApiConnection {
    pub id: String,
    pub template_id: String,
    pub name: String,
    pub api_format: String, // "anthropic" | "openai"
    pub base_url: String,
    pub key_last4: String,
    pub setup_guide_url: String,
    #[serde(default)]
    pub fetched_models: Vec<String>,
    #[serde(default)]
    pub fetched_context_windows: std::collections::BTreeMap<String, u64>,
    #[serde(default)]
    pub context_window_overrides: std::collections::BTreeMap<String, u64>,
}

impl SavedApiConnection {
    pub fn context_window_for_usage(&self, _model: &str, usage: &serde_json::Value) -> u64 {
        ["contextWindow", "context_window", "context_window_max"]
            .iter().find_map(|key| usage.get(*key).and_then(serde_json::Value::as_u64).filter(|v| *v > 0))
            .unwrap_or(0)
    }

    pub fn context_window_for(&self, model: &str) -> u64 {
        self.context_window_overrides.get(model).copied().filter(|v| *v > 0)
            .or_else(|| self.fetched_context_windows.get(model).copied().filter(|v| *v > 0))
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProjectAgentPref {
    pub agent_key: String,
    pub model_id: String,
    pub effort: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLookPreset {
    pub name: String,
    pub theme_id: String,
    pub icon_pack: String,
    pub icon_mix_enabled: bool,
    pub icon_mix_rules: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NakrothSettings {
    pub theme: String,
    pub locale: String,
    pub ui_density: UiDensity,
    pub editor_font_family: String,
    pub editor_font_size: f32,
    pub ui_font_family: String,
    pub ui_font_size: f32,
    pub liquid_glass_enabled: bool,
    pub animated_scene: String,
    pub mascot_skin: String,
    pub sound_chimes_enabled: bool,
    pub auto_save_delay_ms: u64,
    #[serde(default)]
    pub disabled_js_extensions: Vec<String>,
    #[serde(default)]
    pub auto_update_extensions: bool,
    pub tab_size: usize,
    pub minimap_enabled: bool,
    pub sticky_scroll_enabled: bool,
    pub format_on_save: bool,
    pub memtrim_enabled: bool,
    pub mcp_stdio_enabled: bool,
    #[serde(default = "default_true")]
    pub separate_chat_and_editor_threads: bool,
    #[serde(default)]
    pub chat_directory: String,
    #[serde(default = "default_chat_idle_stop")]
    pub chat_idle_stop_mins: u32,
    #[serde(default = "default_true")]
    pub chat_connectors_enabled: bool,
    #[serde(default = "default_true")]
    pub editor_connectors_enabled: bool,
    #[serde(default)]
    pub chat_instructions: String,
    #[serde(default = "default_icon_pack")]
    pub icon_pack: String,
    #[serde(default)]
    pub word_wrap: bool,
    #[serde(default = "default_true")]
    pub line_numbers: bool,
    #[serde(default = "default_true", rename = "editor.scrollBeyondLastLine", alias = "scroll_beyond_last_line")]
    pub scroll_beyond_last_line: bool,
    #[serde(default = "default_disabled_agents")]
    pub disabled_agents: Vec<String>,
    #[serde(default = "default_agent_key")]
    pub default_agent_key: String,
    #[serde(default = "default_true")]
    pub default_run_without_asking: bool,
    #[serde(default)]
    pub disabled_mcp_servers: Vec<String>,
    #[serde(default)]
    pub disabled_skills: Vec<String>,
    #[serde(default)]
    pub saved_connections: Vec<SavedApiConnection>,
    #[serde(default)]
    pub claude_connection_id: String,
    #[serde(default)]
    pub opencode_connection_id: String,
    /// Per-agent saved API connection binding (key = canonical `agent_key_for_provider`, value = `SavedApiConnection::id`).
    #[serde(default)]
    pub agent_connections: std::collections::BTreeMap<String, String>,
    #[serde(default = "default_voice_pack")]
    pub voice_pack: String,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    #[serde(default = "default_true")]
    pub insert_spaces: bool,
    #[serde(default = "default_true")]
    pub auto_close_brackets: bool,
    #[serde(default)]
    pub trim_trailing_whitespace: bool,
    #[serde(default = "default_line_height")]
    pub editor_line_height: f32,
    #[serde(default = "default_editor_cursor")]
    pub editor_cursor_style: String,
    #[serde(default)]
    pub disabled_lsp_servers: Vec<String>,
    #[serde(default = "default_terminal_shell")]
    pub terminal_default_shell: String,
    #[serde(default = "default_terminal_font")]
    pub terminal_font_family: String,
    #[serde(default = "default_terminal_font_size")]
    pub terminal_font_size: f32,
    #[serde(default = "default_terminal_cursor")]
    pub terminal_cursor_style: String,
    /// Terminal panel placement: `"bottom"` (default) or `"right"`.
    #[serde(default = "default_terminal_position")]
    pub terminal_position: String,
    #[serde(default = "default_terminal_scrollback")]
    pub terminal_scrollback: usize,
    #[serde(default)]
    pub terminal_copy_on_select: bool,
    /// Custom terminal background wallpaper path (`.png`/`.jpg`/`.webp`).
    #[serde(default)]
    pub terminal_bg_image: String,
    /// Custom terminal wallpaper opacity (`0.08..=0.85`; dark overlay keeps text crisp).
    #[serde(default = "default_terminal_bg_opacity")]
    pub terminal_bg_opacity: f32,
    /// Terminal background image fit mode (`"cover"` | `"contain"`).
    #[serde(default = "default_terminal_bg_fit")]
    pub terminal_bg_fit: String,
    /// Terminal background color theme preset (`""` = theme default | `"obsidian"` | `"midnight"` | `"slate"` | `"matrix"` | `"crimson"` | `"#RRGGBB"`).
    #[serde(default)]
    pub terminal_bg_color: String,
    /// Terminal line height multiplier (`1.05..=1.80`, default `1.35`).
    #[serde(default = "default_terminal_line_height")]
    pub terminal_line_height: f32,
    #[serde(default = "default_window_blur_mode")]
    pub window_blur_mode: String, // "off" | "mica" | "acrylic" | "transparent"
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f32,
    #[serde(default = "default_glass_sidebar_opacity")]
    pub glass_sidebar_opacity: f32,
    #[serde(default = "default_glass_content_opacity")]
    pub glass_content_opacity: f32,
    #[serde(default = "default_glass_composer_opacity")]
    pub glass_composer_opacity: f32,
    #[serde(default)]
    pub custom_bg_path: String,
    #[serde(default = "default_custom_bg_opacity")]
    pub custom_bg_opacity: f32,
    #[serde(default)]
    pub custom_bg_blur: f32,
    #[serde(default)]
    pub recent_themes: Vec<String>,
    #[serde(default)]
    pub mobile_vps_ssh: String,
    #[serde(default = "default_mobile_vps_ssh_port")]
    pub mobile_vps_ssh_port: u16,
    #[serde(default = "default_mobile_vps_port")]
    pub mobile_vps_remote_port: u16,
    #[serde(default)]
    pub mobile_vps_public_url: String,
    #[serde(default = "default_chat_user_font_size")]
    pub chat_user_font_size: f32,
    #[serde(default = "default_chat_ai_font_size")]
    pub chat_ai_font_size: f32,
    #[serde(default = "default_true")]
    pub confirm_close_active_agent: bool,
    /// Enables per-category & per-extension Icon Pack Mixer (combines Default + VSIX + Custom AI SVG icons).
    #[serde(default)]
    pub icon_mix_enabled: bool,
    /// Maps category/extension keys ("folders", "rust", "ts_js", "python", "web", "config", "docs", "git", ".rs", etc.)
    /// to an icon pack ID ("fluxicon-monochrome" | "fluxicon-vivid" | "nakroth-minimal" | "<vsix-id>" | "custom:<file.svg>").
    #[serde(default)]
    pub icon_mix_rules: std::collections::BTreeMap<String, String>,
    /// Native Discord Rich Presence (IPC named pipe, zero external deps).
    #[serde(default = "default_true")]
    pub discord_rpc_enabled: bool,
    /// Hide workspace/file names in Discord Rich Presence ("Coding in Nakroth").
    #[serde(default)]
    pub discord_rpc_privacy: bool,
    /// Discord Application ID (defaults to official Nakroth App ID 1575381849461497919).
    #[serde(default = "default_discord_client_id")]
    pub discord_client_id: String,
    /// Saved 1-click Workspace Look presets (Theme + Icon Mix bundles).
    #[serde(default)]
    pub workspace_look_presets: Vec<WorkspaceLookPreset>,
    /// Dedicated Computer Use Engine permissions, safety guardrails & performance settings.
    #[serde(default)]
    pub computer_use: ComputerUseSettings,
    /// v1.1.4 (#8): Per-workspace default agent, model ID & reasoning effort memory.
    #[serde(default)]
    pub per_project_agent_prefs: std::collections::BTreeMap<String, ProjectAgentPref>,
    /// v1.1.8 Nakroth behavior: manual `/compact` by default (off unless user explicitly enables Auto /compact).
    #[serde(default)]
    pub auto_compact_enabled: bool,
    /// v1.1.4 (#10): Auto-compact context window percentage threshold (default 80%).
    #[serde(default = "default_auto_compact_threshold")]
    pub auto_compact_threshold_pct: u8,
    /// v1.1.8 Developer Mode: enables live zero-restart runtime hot-reload + seamless binary hot-swap.
    #[serde(default)]
    pub dev_mode: bool,
    /// Watches settings.json, project rules & extensions for instant 0ms in-place reload.
    #[serde(default = "default_true")]
    pub dev_live_runtime_reload: bool,
    /// Automatically persists session & hot-swaps when a freshly compiled Nakroth binary appears.
    #[serde(default = "default_true")]
    pub dev_auto_hot_swap: bool,
    /// Keeps a sticky banner showing the prompt for the AI answer currently in view.
    #[serde(default = "default_true")]
    pub pin_prompt_enabled: bool,
    /// Optional explicit path to Nakroth source repo (auto-detected when empty).
    #[serde(default)]
    pub dev_source_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComputerUseSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_cu_safety_mode")]
    pub safety_mode: String, // "full_auto" | "confirm_destructive" | "read_only"
    #[serde(default = "default_true")]
    pub perm_screen_capture: bool,
    #[serde(default = "default_true")]
    pub perm_mouse: bool,
    #[serde(default = "default_true")]
    pub perm_keyboard: bool,
    #[serde(default = "default_true")]
    pub perm_windows: bool,
    #[serde(default = "default_true")]
    pub perm_launcher: bool,
    #[serde(default = "default_true")]
    pub perm_clipboard: bool,
    #[serde(default = "default_true")]
    pub perm_processes: bool,
    #[serde(default = "default_cu_mouse_speed")]
    pub mouse_speed_ms: u32,
    #[serde(default = "default_cu_cap_w")]
    pub capture_max_width: u32,
    #[serde(default = "default_cu_cap_h")]
    pub capture_max_height: u32,
    #[serde(default)]
    pub action_cooldown_ms: u32,
    #[serde(default = "default_true")]
    pub human_override_guard: bool,
    #[serde(default = "default_cu_blocked_apps")]
    pub blocked_apps: Vec<String>,
}

fn default_cu_safety_mode() -> String {
    "full_auto".to_string()
}
fn default_cu_mouse_speed() -> u32 {
    140
}
fn default_cu_cap_w() -> u32 {
    1280
}
fn default_cu_cap_h() -> u32 {
    800
}
fn default_cu_blocked_apps() -> Vec<String> {
    vec![
        "1Password".to_string(),
        "Bitwarden".to_string(),
        "KeePass".to_string(),
        "Task Manager".to_string(),
    ]
}

impl Default for ComputerUseSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            safety_mode: default_cu_safety_mode(),
            perm_screen_capture: true,
            perm_mouse: true,
            perm_keyboard: true,
            perm_windows: true,
            perm_launcher: true,
            perm_clipboard: true,
            perm_processes: true,
            mouse_speed_ms: default_cu_mouse_speed(),
            capture_max_width: default_cu_cap_w(),
            capture_max_height: default_cu_cap_h(),
            action_cooldown_ms: 0,
            human_override_guard: true,
            blocked_apps: default_cu_blocked_apps(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NakrothProjectSettings {
    #[serde(default)]
    pub accent_color: Option<String>,
    #[serde(default)]
    pub custom_icon: Option<String>,
    #[serde(default)]
    pub worktree_setup_script: Option<String>,
    #[serde(default)]
    pub default_agent_key: Option<String>,
}

impl NakrothProjectSettings {
    pub fn load_for_workspace(workspace_root: &Path) -> Self {
        let p = workspace_root.join(".nakroth").join("settings.json");
        fs::read_to_string(p)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn load_rules_for_workspace(workspace_root: &Path) -> Option<String> {
        for rel in [".nakroth/rules.md", "AGENTS.md"] {
            let p = workspace_root.join(rel);
            if let Ok(raw) = fs::read_to_string(&p) {
                let trimmed = raw.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.chars().take(6000).collect());
                }
            }
        }
        None
    }
}

fn default_mobile_vps_ssh_port() -> u16 {
    22
}

fn default_chat_user_font_size() -> f32 {
    12.0
}

fn default_chat_ai_font_size() -> f32 {
    12.0
}

fn default_true() -> bool {
    true
}

fn default_chat_idle_stop() -> u32 {
    30
}

fn default_icon_pack() -> String {
    "fluxicon-monochrome".to_string()
}

fn default_agent_key() -> String {
    "claude".to_string()
}

/// Optional CLI agents start disabled by default until explicitly enabled in Settings -> AI Agents.
fn default_disabled_agents() -> Vec<String> {
    vec![
        "codex".into(),
        "opencode".into(),
        "copilot".into(),
        "hermes".into(),
        "omp".into(),
        "pi".into(),
        "gemini".into(),
        "qwen".into(),
        "kimi".into(),
        "grok".into(),
        "goose".into(),
        "aider".into(),
        "cursor".into(),
    ]
}

fn default_voice_pack() -> String {
    "NakrothExecutioner".to_string()
}

fn default_line_height() -> f32 {
    1.5
}

fn default_editor_cursor() -> String {
    "line".to_string()
}

fn default_terminal_shell() -> String {
    "powershell".to_string()
}

fn default_terminal_font() -> String {
    if cfg!(target_os = "windows") {
        "Consolas".to_string()
    } else if cfg!(target_os = "macos") {
        "Menlo".to_string()
    } else {
        "DejaVu Sans Mono".to_string()
    }
}

fn default_terminal_font_size() -> f32 {
    12.5
}

fn default_terminal_position() -> String {
    "bottom".to_string()
}

fn default_terminal_cursor() -> String {
    "block".to_string()
}

fn default_terminal_scrollback() -> usize {
    1500
}

fn default_terminal_bg_opacity() -> f32 {
    0.35
}

fn default_terminal_bg_fit() -> String {
    "cover".to_string()
}

fn default_terminal_line_height() -> f32 {
    1.35
}

fn default_window_blur_mode() -> String {
    "off".to_string()
}

fn default_glass_opacity() -> f32 {
    0.82
}

fn default_glass_sidebar_opacity() -> f32 {
    0.78
}

fn default_glass_content_opacity() -> f32 {
    0.86
}

fn default_glass_composer_opacity() -> f32 {
    0.92
}

fn default_custom_bg_opacity() -> f32 {
    0.45
}

fn default_mobile_vps_port() -> u16 {
    4881
}

pub fn default_discord_client_id() -> String {
    "1575381849461497919".to_string()
}

fn default_auto_compact_threshold() -> u8 {
    80
}

impl Default for NakrothSettings {
    fn default() -> Self {
        Self {
            theme: "dark-modern-neutral".to_string(),
            locale: "en".to_string(),
            ui_density: UiDensity::Compact,
            editor_font_family: "JetBrains Mono".to_string(),
            editor_font_size: 13.5,
            ui_font_family: "Segoe UI".to_string(),
            ui_font_size: 12.0,
            liquid_glass_enabled: false,
            animated_scene: "StaticNone".to_string(),
            mascot_skin: "NakrothDefaultExecutioner".to_string(),
            sound_chimes_enabled: true,
            auto_save_delay_ms: 1000,
            tab_size: 4,
            minimap_enabled: true,
            sticky_scroll_enabled: true,
            format_on_save: false,
            memtrim_enabled: true,
            mcp_stdio_enabled: true,
            separate_chat_and_editor_threads: true,
            chat_directory: String::new(),
            chat_idle_stop_mins: 30,
            chat_connectors_enabled: true,
            editor_connectors_enabled: true,
            chat_instructions: String::new(),
            icon_pack: default_icon_pack(),
            word_wrap: false,
            line_numbers: true,
            scroll_beyond_last_line: true,
            disabled_agents: default_disabled_agents(),
            default_agent_key: default_agent_key(),
            default_run_without_asking: true,
            disabled_mcp_servers: Vec::new(),
            disabled_skills: Vec::new(),
            saved_connections: Vec::new(),
            claude_connection_id: String::new(),
            opencode_connection_id: String::new(),
            agent_connections: std::collections::BTreeMap::new(),
            voice_pack: default_voice_pack(),
            notifications_enabled: true,
            insert_spaces: true,
            auto_close_brackets: true,
            trim_trailing_whitespace: false,
            editor_line_height: default_line_height(),
            editor_cursor_style: default_editor_cursor(),
            disabled_lsp_servers: Vec::new(),
            terminal_default_shell: default_terminal_shell(),
            terminal_font_family: default_terminal_font(),
            terminal_font_size: default_terminal_font_size(),
            terminal_cursor_style: default_terminal_cursor(),
            terminal_position: default_terminal_position(),
            terminal_scrollback: default_terminal_scrollback(),
            terminal_copy_on_select: false,
            terminal_bg_image: String::new(),
            terminal_bg_opacity: default_terminal_bg_opacity(),
            terminal_bg_fit: default_terminal_bg_fit(),
            terminal_bg_color: String::new(),
            terminal_line_height: default_terminal_line_height(),
            window_blur_mode: default_window_blur_mode(),
            glass_opacity: default_glass_opacity(),
            glass_sidebar_opacity: default_glass_sidebar_opacity(),
            glass_content_opacity: default_glass_content_opacity(),
            glass_composer_opacity: default_glass_composer_opacity(),
            custom_bg_path: String::new(),
            custom_bg_opacity: default_custom_bg_opacity(),
            custom_bg_blur: 0.0,
            recent_themes: Vec::new(),
            mobile_vps_ssh: String::new(),
            mobile_vps_ssh_port: default_mobile_vps_ssh_port(),
            mobile_vps_remote_port: default_mobile_vps_port(),
            mobile_vps_public_url: String::new(),
            chat_user_font_size: default_chat_user_font_size(),
            chat_ai_font_size: default_chat_ai_font_size(),
            confirm_close_active_agent: true,
            pin_prompt_enabled: true,
            icon_mix_enabled: false,
            disabled_js_extensions: Vec::new(),
            auto_update_extensions: false,
            icon_mix_rules: std::collections::BTreeMap::new(),
            discord_rpc_enabled: true,
            discord_rpc_privacy: false,
            discord_client_id: default_discord_client_id(),
            workspace_look_presets: Vec::new(),
            computer_use: ComputerUseSettings::default(),
            per_project_agent_prefs: std::collections::BTreeMap::new(),
            auto_compact_enabled: false,
            auto_compact_threshold_pct: default_auto_compact_threshold(),
            dev_mode: false,
            dev_live_runtime_reload: true,
            dev_auto_hot_swap: true,
            dev_source_dir: String::new(),
        }
    }
}

impl NakrothSettings {
    pub fn load_from(path: &Path) -> Result<Self> {
        if !path.exists() {
            let default = Self::default();
            default.save_to(path)?;
            return Ok(default);
        }
        let raw = fs::read_to_string(path)?;
        let parsed: Self = serde_json::from_str(&raw).unwrap_or_default();
        Ok(parsed)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string_pretty(self)?;
        fs::write(path, body)?;
        Ok(())
    }

    pub fn load_default() -> Result<Self> {
        paths::ensure_all_dirs()?;
        Self::load_from(&paths::settings_file())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn connection_context_is_scoped_and_backward_compatible() {
        let old = r#"{"id":"a","template_id":"custom","name":"A","api_format":"openai","base_url":"https://a","key_last4":"none","setup_guide_url":"","fetched_models":["shared"]}"#;
        let old: SavedApiConnection = serde_json::from_str(old).unwrap();
        assert_eq!(old.context_window_for("shared"), 0);
        let mut a = old.clone();
        a.fetched_context_windows.insert("shared".into(), 200000);
        a.context_window_overrides.insert("shared".into(), 100000);
        assert_eq!(a.context_window_for("shared"), 100000);
        let usage = serde_json::json!({"contextWindow": 240000});
        assert_eq!(a.context_window_for_usage("shared", &usage), 240000);
        assert_eq!(a.context_window_for_usage("shared", &serde_json::json!({"contextWindow": 0, "context_window": 300000})), 300000);
        assert_eq!(a.context_window_for_usage("shared", &serde_json::json!({"contextWindow": 0})), 0);
        let mut b = old;
        b.fetched_context_windows.insert("shared".into(), 32000);
        assert_eq!(b.context_window_for("shared"), 32000);
        assert_eq!(serde_json::from_str::<SavedApiConnection>(&serde_json::to_string(&a).unwrap()).unwrap().context_window_for("shared"), 100000);
    }

    #[test]
    fn roundtrips_settings_json() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let file = std::env::temp_dir().join(format!("nakroth-settings-{nanos}.json"));
        let mut s = NakrothSettings::default();
        let mut legacy = serde_json::to_value(&s).unwrap();
        legacy.as_object_mut().unwrap().remove("disabled_js_extensions");
        assert!(serde_json::from_value::<NakrothSettings>(legacy).unwrap().disabled_js_extensions.is_empty());
        s.disabled_js_extensions.push("test.disabled".into());
        s.editor_font_size = 14.0;
        s.save_to(&file).unwrap();
        let loaded = NakrothSettings::load_from(&file).unwrap();
        assert_eq!(loaded.disabled_js_extensions, ["test.disabled"]);
        assert_eq!(loaded.editor_font_size, 14.0);
        let mut saved = serde_json::to_value(&loaded).unwrap();
        saved.as_object_mut().unwrap().remove("scroll_beyond_last_line");
        saved["editor.scrollBeyondLastLine"] = serde_json::json!(false);
        assert!(!serde_json::from_value::<NakrothSettings>(saved).unwrap().scroll_beyond_last_line);
        assert_eq!(loaded.theme, "dark-modern-neutral");
        let _ = fs::remove_file(&file);
    }
}
