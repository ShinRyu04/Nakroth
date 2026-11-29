//! Native Rust VS Code File & Folder Icon Theme parser (`contributes.iconThemes`).
//! Supports real VS Code Marketplace extensions including Material Icon Theme (`PKief.material-icon-theme`),
//! VSCode Icons (`vscode-icons-team.vscode-icons`), Material Theme Icons, Catppuccin Icons, Symbols, etc.

use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct VsCodeIconTheme {
    pub id: String,
    pub label: String,
    pub extension_id: String,
    pub source_json: PathBuf,
    pub icon_paths: HashMap<String, PathBuf>,
    pub default_file: Option<String>,
    pub default_folder: Option<String>,
    pub default_folder_open: Option<String>,
    pub file_names: HashMap<String, String>,
    pub file_extensions: HashMap<String, String>,
    pub folder_names: HashMap<String, String>,
    pub folder_names_expanded: HashMap<String, String>,
    pub language_ids: HashMap<String, String>,
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn read_str_map_lower(obj: Option<&serde_json::Map<String, Value>>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(m) = obj {
        for (k, v) in m {
            if let Some(s) = v.as_str() {
                if !s.is_empty() {
                    map.insert(k.to_ascii_lowercase(), s.to_string());
                }
            }
        }
    }
    map
}

fn ext_to_vscode_language_id(ext: &str) -> Option<&'static str> {
    match ext {
        "rs" => Some("rust"),
        "ts" => Some("typescript"),
        "tsx" => Some("typescriptreact"),
        "js" | "mjs" | "cjs" => Some("javascript"),
        "jsx" => Some("javascriptreact"),
        "py" | "pyw" => Some("python"),
        "json" | "jsonc" => Some("json"),
        "toml" => Some("toml"),
        "md" | "markdown" => Some("markdown"),
        "html" | "htm" => Some("html"),
        "css" => Some("css"),
        "scss" => Some("scss"),
        "less" => Some("less"),
        "yaml" | "yml" => Some("yaml"),
        "xml" => Some("xml"),
        "svg" => Some("svg"),
        "go" => Some("go"),
        "java" => Some("java"),
        "kt" | "kts" => Some("kotlin"),
        "c" | "h" => Some("c"),
        "cpp" | "cc" | "cxx" | "hpp" => Some("cpp"),
        "cs" => Some("csharp"),
        "rb" => Some("ruby"),
        "php" => Some("php"),
        "sql" | "sqlite" | "db" => Some("sql"),
        "sh" | "bash" | "zsh" => Some("shellscript"),
        "ps1" | "psm1" => Some("powershell"),
        "bat" | "cmd" => Some("bat"),
        "lua" => Some("lua"),
        "swift" => Some("swift"),
        "dart" => Some("dart"),
        "vue" => Some("vue"),
        "svelte" => Some("svelte"),
        "graphql" | "gql" => Some("graphql"),
        "proto" => Some("proto3"),
        "ini" | "cfg" => Some("ini"),
        "env" => Some("dotenv"),
        "lock" => Some("plaintext"),
        _ => None,
    }
}

impl VsCodeIconTheme {
    pub fn load_from_file(
        id: String,
        label: String,
        extension_id: String,
        json_path: &Path,
    ) -> Result<Self> {
        let raw = fs::read_to_string(json_path)
            .with_context(|| format!("failed reading icon theme {}", json_path.display()))?;
        let clean = theme_core::strip_jsonc(&raw);
        let val: Value = serde_json::from_str(&clean)
            .with_context(|| format!("invalid icon theme JSON {}", json_path.display()))?;
        let base_dir = json_path.parent().unwrap_or_else(|| Path::new("."));

        let mut icon_paths = HashMap::new();
        if let Some(defs) = val.get("iconDefinitions").and_then(Value::as_object) {
            for (k, def) in defs {
                if let Some(rel) = def.get("iconPath").and_then(Value::as_str) {
                    let trimmed = rel.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let resolved = normalize_path(&base_dir.join(trimmed));
                    if resolved.is_file() {
                        icon_paths.insert(k.clone(), resolved);
                    }
                }
            }
        }

        let default_file = val.get("file").and_then(Value::as_str).map(String::from);
        let default_folder = val.get("folder").and_then(Value::as_str).map(String::from);
        let default_folder_open = val
            .get("folderExpanded")
            .and_then(Value::as_str)
            .map(String::from);

        let file_names = read_str_map_lower(val.get("fileNames").and_then(Value::as_object));
        let file_extensions =
            read_str_map_lower(val.get("fileExtensions").and_then(Value::as_object));
        let folder_names = read_str_map_lower(val.get("folderNames").and_then(Value::as_object));
        let folder_names_expanded =
            read_str_map_lower(val.get("folderNamesExpanded").and_then(Value::as_object));
        let language_ids = read_str_map_lower(val.get("languageIds").and_then(Value::as_object));

        Ok(Self {
            id,
            label,
            extension_id,
            source_json: json_path.to_path_buf(),
            icon_paths,
            default_file,
            default_folder,
            default_folder_open,
            file_names,
            file_extensions,
            folder_names,
            folder_names_expanded,
            language_ids,
        })
    }

    pub fn resolve_folder_icon(&self, folder_name: &str, expanded: bool) -> Option<&PathBuf> {
        let low = folder_name.to_ascii_lowercase();
        if expanded {
            if let Some(k) = self.folder_names_expanded.get(&low) {
                if let Some(p) = self.icon_paths.get(k) {
                    return Some(p);
                }
            }
            if let Some(k) = self.default_folder_open.as_deref() {
                if let Some(p) = self.icon_paths.get(k) {
                    return Some(p);
                }
            }
        }
        if let Some(k) = self.folder_names.get(&low) {
            if let Some(p) = self.icon_paths.get(k) {
                return Some(p);
            }
        }
        self.default_folder
            .as_deref()
            .and_then(|k| self.icon_paths.get(k))
    }

    pub fn resolve_file_icon(&self, path: &Path) -> Option<&PathBuf> {
        let fname = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        // 1. Exact filename match (e.g., cargo.toml, dockerfile, package.json, .gitignore)
        if let Some(k) = self.file_names.get(&fname) {
            if let Some(p) = self.icon_paths.get(k) {
                return Some(p);
            }
        }

        // 2. Compound extensions (e.g., d.ts, test.tsx, spec.js, tar.gz)
        let parts: Vec<&str> = fname.split('.').collect();
        if parts.len() >= 3 {
            let compound = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
            if let Some(k) = self.file_extensions.get(&compound) {
                if let Some(p) = self.icon_paths.get(k) {
                    return Some(p);
                }
            }
        }

        // 3. Single file extension (e.g., rs, ts, py, json)
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            let ext_low = ext.to_ascii_lowercase();
            if let Some(k) = self.file_extensions.get(&ext_low) {
                if let Some(p) = self.icon_paths.get(k) {
                    return Some(p);
                }
            }
            // 4. Language ID fallback (critical for vscode-icons & Material themes)
            if let Some(lang_id) = ext_to_vscode_language_id(&ext_low) {
                if let Some(k) = self.language_ids.get(lang_id) {
                    if let Some(p) = self.icon_paths.get(k) {
                        return Some(p);
                    }
                }
            }
        }

        // 5. Fallback default file icon
        self.default_file
            .as_deref()
            .and_then(|k| self.icon_paths.get(k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_vscode_icon_theme_and_resolves_files_and_folders() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("nakroth-icon-theme-{nanos}"));
        let icons = root.join("icons");
        let dist = root.join("dist");
        fs::create_dir_all(&icons).unwrap();
        fs::create_dir_all(&dist).unwrap();
        fs::write(icons.join("rust.svg"), "<svg/>").unwrap();
        fs::write(icons.join("folder-src.svg"), "<svg/>").unwrap();
        fs::write(icons.join("file.svg"), "<svg/>").unwrap();

        let json_path = dist.join("material-icons.json");
        fs::write(
            &json_path,
            r#"{
                "iconDefinitions": {
                    "rust": { "iconPath": "./../icons/rust.svg" },
                    "folder-src": { "iconPath": "./../icons/folder-src.svg" },
                    "file": { "iconPath": "./../icons/file.svg" }
                },
                "file": "file",
                "fileExtensions": { "rs": "rust" },
                "folderNames": { "src": "folder-src" }
            }"#,
        )
        .unwrap();

        let theme = VsCodeIconTheme::load_from_file(
            "material-icon-theme".into(),
            "Material Icon Theme".into(),
            "pkief.material-icon-theme".into(),
            &json_path,
        )
        .unwrap();
        assert_eq!(
            theme.resolve_file_icon(Path::new("lib.rs")).unwrap(),
            &icons.join("rust.svg")
        );
        assert_eq!(
            theme.resolve_folder_icon("src", false).unwrap(),
            &icons.join("folder-src.svg")
        );
        assert_eq!(
            theme.resolve_file_icon(Path::new("unknown.xyz")).unwrap(),
            &icons.join("file.svg")
        );
        let _ = fs::remove_dir_all(&root);
    }
}
