use anyhow::{Context, Result};
use directories::BaseDirs;
use once_cell::sync::OnceCell;
use std::fs;
use std::path::{Path, PathBuf};

static OVERRIDE_ROOT: OnceCell<PathBuf> = OnceCell::new();

/// Allows tests or portable mode to override the root app data directory.
pub fn set_override_root(path: PathBuf) -> Result<(), PathBuf> {
    OVERRIDE_ROOT.set(path)
}

/// Returns `%APPDATA%\Nakroth` on Windows or `~/.nakroth` on Unix-like systems.
pub fn app_data_dir() -> PathBuf {
    if let Some(root) = OVERRIDE_ROOT.get() {
        return root.clone();
    }
    if let Ok(env_dir) = std::env::var("NAKROTH_DATA_DIR") {
        if !env_dir.trim().is_empty() {
            return PathBuf::from(env_dir);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(base) = BaseDirs::new() {
            return base.config_dir().join("Nakroth");
        }
    }
    if let Some(base) = BaseDirs::new() {
        return base.home_dir().join(".nakroth");
    }
    PathBuf::from(".nakroth")
}

pub fn logs_dir() -> PathBuf {
    app_data_dir().join("logs")
}

pub fn cache_dir() -> PathBuf {
    app_data_dir().join("cache")
}

pub fn hot_exit_dir() -> PathBuf {
    app_data_dir().join("hot_exit")
}

pub fn checkpoints_dir() -> PathBuf {
    app_data_dir().join("checkpoints")
}

pub fn vscode_extensions_dir() -> PathBuf {
    app_data_dir().join("vscode-extensions")
}

pub fn custom_themes_dir() -> PathBuf {
    app_data_dir().join("themes")
}

pub fn settings_file() -> PathBuf {
    app_data_dir().join("settings.json")
}

pub fn keymap_file() -> PathBuf {
    app_data_dir().join("keymap.json")
}

pub fn state_db_file() -> PathBuf {
    app_data_dir().join("state.sqlite")
}

pub fn secrets_file() -> PathBuf {
    app_data_dir().join("secrets.bin")
}

pub fn log_file() -> PathBuf {
    logs_dir().join("nakroth.log")
}

pub fn ensure_all_dirs_at(root: &Path) -> Result<()> {
    let dirs = [
        root.to_path_buf(),
        root.join("logs"),
        root.join("cache"),
        root.join("hot_exit"),
        root.join("checkpoints"),
        root.join("vscode-extensions"),
    ];
    for dir in &dirs {
        fs::create_dir_all(dir)
            .with_context(|| format!("failed to create directory {}", dir.display()))?;
    }
    Ok(())
}

/// Ensures `%APPDATA%\Nakroth` and all required subdirectories exist.
pub fn ensure_all_dirs() -> Result<()> {
    ensure_all_dirs_at(&app_data_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn creates_all_required_directories() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("nakroth-paths-test-{nanos}"));
        ensure_all_dirs_at(&tmp).expect("ensure_all_dirs_at should succeed");
        assert!(tmp.join("logs").is_dir());
        assert!(tmp.join("cache").is_dir());
        assert!(tmp.join("hot_exit").is_dir());
        assert!(tmp.join("checkpoints").is_dir());
        assert!(tmp.join("vscode-extensions").is_dir());
        let _ = fs::remove_dir_all(&tmp);
    }
}
