use anyhow::{Context, Result};
use directories::{BaseDirs, UserDirs};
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

/// Resolves the OS user Documents directory (`SHGetKnownFolderPath(FOLDERID_Documents)` on Windows,
/// `~/Documents` on macOS, `XDG_DOCUMENTS_DIR` on Linux).
pub fn documents_dir() -> PathBuf {
    if let Some(user_dirs) = UserDirs::new() {
        if let Some(doc) = user_dirs.document_dir() {
            return doc.to_path_buf();
        }
    }
    if let Some(base) = BaseDirs::new() {
        return base.home_dir().join("Documents");
    }
    app_data_dir().join("Documents")
}

/// Default root directory for project-free Chat Mode folders (`<Documents>/Nakroth Chats`).
/// Falls back to `<app_data_dir>/chats` if `<Documents>` itself is a Git repository so chats
/// never accidentally inherit a parent Git repo.
pub fn default_chat_workspace_root() -> PathBuf {
    let docs = documents_dir();
    if docs.join(".git").exists() {
        return app_data_dir().join("chats");
    }
    docs.join("Nakroth Chats")
}

/// Builds a safe, cross-platform folder name `YYYY-MM-DD <first-24-safe-chars>` from a date string
/// and the user's first chat message. Immune to invalid Windows characters, trailing dots/spaces,
/// UTF-8 slicing errors, and Windows reserved device names.
pub fn sanitize_chat_folder_name(date_ymd: &str, first_message: &str) -> String {
    let clean_date: String = date_ymd
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '-')
        .take(10)
        .collect();
    let date_prefix = if clean_date.len() == 10 {
        clean_date
    } else {
        "chat".to_string()
    };

    let mut cleaned = String::new();
    let mut prev_space = true;
    for ch in first_message.trim().chars() {
        let is_bad = ch.is_control()
            || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*');
        if is_bad || ch.is_whitespace() {
            if !prev_space && !cleaned.is_empty() {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(ch);
            prev_space = false;
        }
        if cleaned.chars().count() >= 24 {
            break;
        }
    }
    let trimmed = cleaned.trim().trim_end_matches('.').trim().to_string();
    const WIN_RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let safe_title = if trimmed.is_empty()
        || WIN_RESERVED.contains(&trimmed.to_ascii_uppercase().as_str())
    {
        "New chat".to_string()
    } else {
        trimmed
    };
    format!("{date_prefix} {safe_title}")
}

/// Allocates a unique per-chat folder path under `root` (`YYYY-MM-DD <slug>`, or `... 2`, `... 3`).
pub fn allocate_unique_chat_folder(root: &Path, date_ymd: &str, first_message: &str) -> PathBuf {
    let base = sanitize_chat_folder_name(date_ymd, first_message);
    let candidate = root.join(&base);
    if !candidate.exists() {
        return candidate;
    }
    for n in 2..=999usize {
        let numbered = root.join(format!("{base} {n}"));
        if !numbered.exists() {
            return numbered;
        }
    }
    root.join(format!("{base}-extra"))
}

/// Removes empty chat workspace directories under `root` (folders that contain no files
/// and at most an empty `artifacts/` subdirectory). Returns the count of cleaned directories.
pub fn cleanup_empty_chat_folders(root: &Path) -> usize {
    let Ok(rd) = fs::read_dir(root) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        if is_chat_folder_empty(&p) && fs::remove_dir_all(&p).is_ok() {
            removed += 1;
        }
    }
    removed
}

fn is_chat_folder_empty(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if p.is_file() {
            return false;
        }
        if p.is_dir() {
            if name == "artifacts" {
                if let Ok(mut art_rd) = fs::read_dir(&p) {
                    if art_rd.next().is_some() {
                        return false;
                    }
                }
            } else {
                return false;
            }
        }
    }
    true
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

    #[test]
    fn sanitizes_chat_folder_names_allocates_unique_and_cleans_empty_folders() {
        assert_eq!(
            sanitize_chat_folder_name("2026-11-30", "Fix: <auth> / token? *now*"),
            "2026-11-30 Fix auth token now"
        );
        assert_eq!(
            sanitize_chat_folder_name("2026-11-30", "CON"),
            "2026-11-30 New chat"
        );
        let long = sanitize_chat_folder_name("2026-11-30", "This is a very long first prompt message over 24 chars");
        assert!(long.starts_with("2026-11-30 "));
        assert!(long.chars().count() <= 11 + 24);

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("nakroth-chat-dirs-{nanos}"));
        fs::create_dir_all(&root).unwrap();

        let f1 = allocate_unique_chat_folder(&root, "2026-11-30", "Hello World");
        fs::create_dir_all(f1.join("artifacts")).unwrap();
        let f2 = allocate_unique_chat_folder(&root, "2026-11-30", "Hello World");
        assert!(f2.file_name().unwrap().to_string_lossy().ends_with(" 2"));
        fs::create_dir_all(f2.join("artifacts")).unwrap();
        fs::write(f2.join("artifacts").join("report.md"), "# Report").unwrap();

        // f1 has only empty artifacts/ -> cleaned; f2 has report.md -> preserved!
        let cleaned = cleanup_empty_chat_folders(&root);
        assert_eq!(cleaned, 1);
        assert!(!f1.exists());
        assert!(f2.exists());

        let _ = fs::remove_dir_all(&root);
    }
}
