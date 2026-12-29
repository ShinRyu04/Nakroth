mod activation_events;
mod zed_manifest;
pub mod zed;
mod upstream_host;
mod syntax;
pub mod snippet;
pub mod environment_collection;
pub mod debugger;
pub mod decorations;
pub mod launch;
pub mod icon_theme;
pub mod market;
pub mod node_host;
pub mod runtime;
pub mod tasks_runner;
pub mod test_explorer;
pub mod webview_host;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const VSCODE_MARKETPLACE_QUERY_URL: &str =
    "https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery";
pub const OPENVSX_SEARCH_URL: &str = "https://open-vsx.org/api/-/search";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarketplaceSortBy {
    Relevance,
    InstallCount,
    Rating,
    UpdatedDate,
    Name,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplaceExtensionSummary {
    pub id: String,
    pub display_name: String,
    pub publisher: String,
    pub version: String,
    pub description: String,
    pub installs: u64,
    pub rating: f32,
    pub vsix_download_url: Option<String>,
}

/// Builds the official VS Code Marketplace Gallery POST JSON request payload.
pub fn build_marketplace_query_payload(
    query: &str,
    page_number: u32,
    page_size: u32,
    sort_by: MarketplaceSortBy,
) -> Value {
    let sort_code = match sort_by {
        MarketplaceSortBy::Relevance => 0,
        MarketplaceSortBy::InstallCount => 4,
        MarketplaceSortBy::Rating => 12,
        MarketplaceSortBy::UpdatedDate => 1,
        MarketplaceSortBy::Name => 2,
    };
    json!({
        "filters": [{
            "criteria": [
                { "filterType": 8, "value": "Microsoft.VisualStudio.Code" },
                { "filterType": 10, "value": query }
            ],
            "pageNumber": page_number.max(1),
            "pageSize": page_size.clamp(1, 50),
            "sortBy": sort_code,
            "sortOrder": 0
        }],
        "flags": 914
    })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VsixContributions {
    pub themes: Vec<String>,
    pub icon_themes: Vec<String>,
    pub snippets: Vec<String>,
    pub grammars: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledVsixExtension {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub install_dir: PathBuf,
    pub enabled: bool,
    pub contributions: VsixContributions,
}

fn valid_vsix_manifest_component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && !value.contains("..")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
}

pub fn builtin_root() -> Option<PathBuf> {
    let rel="third-party/rscode/builtin";
    let exe=std::env::current_exe().ok()?;
    let base=exe.parent()?;
    [base.join(rel),base.join("resources").join(rel),
        #[cfg(target_os="macos")]
        base.join("../Resources").join(rel),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(rel)]
        .into_iter().find(|p| p.join("rscode-theme/package.json").is_file())
}

pub fn is_builtin(dir:&Path)->bool {
    dir.parent().and_then(Path::file_name).is_some_and(|s|s=="builtin") &&
        dir.parent().and_then(Path::parent).and_then(Path::file_name).is_some_and(|s|s=="rscode")
}

pub(crate) fn catalog_dirs(root:&Path)->Vec<PathBuf> {
    let users=installed_extension_dirs(root);
    let Some(base)=builtin_root() else {return users};
    let identity=|dir:&Path| -> Option<String> {
        let m:Value=serde_json::from_slice(&fs::read(dir.join("package.json")).ok()?).ok()?;
        Some(format!("{}.{}",m["publisher"].as_str()?,m["name"].as_str()?).to_ascii_lowercase())
    };
    let overrides=users.iter().filter_map(|dir|identity(dir)).collect::<std::collections::HashSet<_>>();
    let mut dirs=Vec::new();
    for name in ["apache","blood","zed-support","dotenv-intellisense","intl-peek","liquid-glass","rscode-theme","language-pack-id","language-pack-nb","language-pack-vi"] {
        let dir=base.join(name);
        if identity(&dir).is_some_and(|key|!overrides.contains(&key)) {dirs.push(dir);}
    }
    dirs.extend(users);
    dirs
}

/// Returns one complete installation per extension ID, choosing the newest numeric version.
/// Interrupted install/replace directories must never become active extensions.
pub(crate) fn installed_extension_dirs(root: &Path) -> Vec<PathBuf> {
    let mut chosen = std::collections::HashMap::<String, (String, PathBuf)>::new();
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() || entry.file_name().to_string_lossy().starts_with(".nakroth-") {
            continue;
        }
        let Some(pkg) = zed_manifest::manifest(&dir, false) else { continue };
        let publisher = pkg.get("publisher").and_then(Value::as_str).unwrap_or("local");
        let name = pkg.get("name").and_then(Value::as_str).unwrap_or("ext");
        let version = pkg.get("version").and_then(Value::as_str).unwrap_or("0.0.0");
        let id = format!("{publisher}.{name}").to_ascii_lowercase();
        let replace = chosen.get(&id).is_none_or(|(old, old_dir)| {
            let order = match (semver::Version::parse(version), semver::Version::parse(old)) {
                (Ok(new), Ok(old)) => new.cmp_precedence(&old),
                (Ok(_), Err(_)) => std::cmp::Ordering::Greater,
                (Err(_), Ok(_)) => std::cmp::Ordering::Less,
                (Err(_), Err(_)) => version.cmp(old),
            };
            order.then_with(|| dir.cmp(old_dir)).is_gt()
        });
        if replace { chosen.insert(id, (version.to_string(), dir)); }
    }
    let mut dirs: Vec<_> = chosen.into_values().map(|(_, dir)| dir).collect();
    dirs.sort();
    dirs
}

/// Extracts a local `.vsix` package (ZIP with `extension/package.json`) into `extensions_root`
/// and parses `contributes` natively in Rust without Node.js!
pub fn install_local_vsix(vsix_path: &Path, extensions_root: &Path) -> Result<InstalledVsixExtension> {
    install_checked_vsix(vsix_path, extensions_root, None, None)
}

fn resolve_main(dir: &Path, main: &str) -> Option<PathBuf> {
    let relative = Path::new(main);
    if !relative.components().all(|c| matches!(c, std::path::Component::CurDir | std::path::Component::Normal(_))) { return None; }
    let path = dir.join(relative);
    let mut candidates = vec![path.clone()];
    if path.extension().is_none() {
        candidates.push(path.with_extension("js"));
        candidates.push(path.with_extension("cjs"));
        candidates.push(path.with_extension("mjs"));
    }
    candidates.push(path.join("index.js"));
    let root = dir.canonicalize().ok()?;
    candidates.into_iter().find(|p| p.is_file() && p.canonicalize().is_ok_and(|actual| actual.starts_with(&root)))
}

fn lock_extension_changes(root: &Path) -> Result<File> {
    let lock = File::options().read(true).write(true).create(true).truncate(false)
        .open(root.join(".nakroth-install.lock"))?;
    lock.try_lock().context("Could not lock extension directory for changes")?;
    Ok(lock)
}

fn install_checked_vsix(vsix_path: &Path, extensions_root: &Path, expected: Option<(&str, &str, bool)>, previous: Option<(&str, bool)>) -> Result<InstalledVsixExtension> {
    let f = File::open(vsix_path).with_context(|| format!("failed to open {}", vsix_path.display()))?;
    let mut archive = zip::ZipArchive::new(f)?;

    // Read extension/package.json first
    let pkg_raw = {
        let mut pkg = archive
            .by_name("extension/package.json")
            .context("VSIX missing extension/package.json")?;
        anyhow::ensure!(pkg.size() <= 16 * 1024 * 1024, "VSIX manifest exceeds 16 MiB");
        let mut s = String::new();
        pkg.read_to_string(&mut s)?;
        s
    };
    let pkg_json: Value = serde_json::from_str(&pkg_raw)?;
    let name = pkg_json.get("name").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
    let publisher = pkg_json.get("publisher").and_then(|v| v.as_str()).unwrap_or("local").to_string();
    let version = pkg_json.get("version").and_then(|v| v.as_str()).unwrap_or("0.0.1").to_string();
    if ![&name, &publisher, &version].into_iter().all(|part| valid_vsix_manifest_component(part)) {
        anyhow::bail!("VSIX manifest contains an invalid publisher, name, or version");
    }
    let id = format!("{publisher}.{name}");
    if let Some((expected_id, expected_version, _)) = expected {
        anyhow::ensure!(pkg_json["publisher"].is_string() && pkg_json["name"].is_string()
            && pkg_json["version"].is_string() && id.eq_ignore_ascii_case(expected_id),
            "Downloaded extension ID or version is missing or does not match {expected_id}");
        anyhow::ensure!(expected_version == "latest" || version == expected_version, "Downloaded extension version does not match {expected_version}");
    }
    let install_dir = extensions_root.join(format!("{id}-{version}"));
    if let Some((previous, _)) = previous {
        let engine = pkg_json["engines"]["vscode"].as_str().context("Missing VS Code engine requirement")?;
        anyhow::ensure!(market::engine_compatible(engine), "Incompatible VS Code engine: {engine}");
        let target = semver::Version::parse(&version)?;
        anyhow::ensure!(target.pre.is_empty() && target.cmp_precedence(&semver::Version::parse(previous)?).is_gt(), "Update is not a newer stable version");
    }
    fs::create_dir_all(extensions_root)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let staging_dir = extensions_root.join(format!(".nakroth-staging-{id}-{nonce}"));
    let backup_dir = extensions_root.join(format!(".nakroth-backup-{id}-{nonce}"));
    fs::create_dir(&staging_dir)?;

    let extraction = (|| -> Result<File> {
        let mut total = 0u64;
        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            total = total.saturating_add(file.size());
            anyhow::ensure!(total <= 2 * 1024 * 1024 * 1024, "VSIX exceeds 2 GiB unpacked");
            let Some(rel) = file.name().strip_prefix("extension/") else {
                continue;
            };
            if rel.is_empty()
                || !Path::new(rel).components().all(|part| matches!(part, std::path::Component::Normal(_)))
            {
                continue;
            }
            let target = staging_dir.join(rel);
            if file.is_dir() {
                fs::create_dir_all(&target)?;
            } else {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut out = File::create_new(&target)?;
                std::io::copy(&mut file, &mut out)?;
            }
        }
        let origin = match expected {
            Some((_, _, true)) => "marketplace",
            Some(_) => "other",
            None => "local",
        };
        fs::write(staging_dir.join(".nakroth-source"), origin)?;
        if let Some(main) = pkg_json.get("main") {
            let entry = main.as_str().context("Invalid JS entry point")?;
            anyhow::ensure!(resolve_main(&staging_dir, entry).is_some(), "Missing or invalid JS entry point: {entry}");
        }
        let lock = lock_extension_changes(extensions_root)?;
        if let Some((previous, require_marketplace)) = previous {
            let folder = format!("{id}-{previous}");
            let dir = installed_extension_dirs(extensions_root).into_iter().find(|dir| {
                dir.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(&folder))
            }).context("Installed version changed, check for updates again")?;
            let current: Value = serde_json::from_slice(&fs::read(dir.join("package.json"))?)?;
            let source = market::marketplace_source(&dir);
            anyhow::ensure!(current["version"] == previous
                && current["publisher"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(&publisher))
                && current["name"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(&name))
                && source == Some(require_marketplace)
                && !install_dir.try_exists()?, "Installation changed, check for updates again");
        }
        Ok(lock)
    })();
    let _lock = extraction.inspect_err(|_| {
        let _ = fs::remove_dir_all(&staging_dir);
    })?;
    let had_previous = previous.is_none() && install_dir.exists();
    if had_previous {
        if let Err(error) = fs::rename(&install_dir, &backup_dir) {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(error.into());
        }
    }
    if let Err(error) = fs::rename(&staging_dir, &install_dir) {
        if had_previous {
            if let Err(restore) = fs::rename(&backup_dir, &install_dir) {
                let _ = fs::remove_dir_all(&staging_dir);
                anyhow::bail!("Install failed: {error}. Could not restore {}: {restore}", backup_dir.display());
            }
        }
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(error.into());
    }
    if had_previous {
        let _ = fs::remove_dir_all(&backup_dir);
    }

    let mut contributions = VsixContributions::default();
    if let Some(c) = pkg_json.get("contributes") {
        if let Some(arr) = c.get("themes").and_then(|v| v.as_array()) {
            for t in arr {
                if let Some(p) = t.get("path").and_then(|v| v.as_str()) {
                    contributions.themes.push(p.to_string());
                }
            }
        }
        if let Some(arr) = c.get("iconThemes").and_then(|v| v.as_array()) {
            for t in arr {
                if let Some(p) = t.get("path").and_then(|v| v.as_str()) {
                    contributions.icon_themes.push(p.to_string());
                }
            }
        }
        if let Some(arr) = c.get("snippets").and_then(|v| v.as_array()) {
            for s in arr {
                if let Some(p) = s.get("path").and_then(|v| v.as_str()) {
                    contributions.snippets.push(p.to_string());
                }
            }
        }
        if let Some(arr) = c.get("grammars").and_then(|v| v.as_array()) {
            for g in arr {
                if let Some(p) = g.get("path").and_then(|v| v.as_str()) {
                    contributions.grammars.push(p.to_string());
                }
            }
        }
    }

    Ok(InstalledVsixExtension {
        id,
        name,
        publisher,
        version,
        install_dir,
        enabled: true,
        contributions,
    })
}

pub fn remove_installed_versions(root: &Path, id: &str) -> Result<()> {
    let _lock = lock_extension_changes(root)?;
    let mut found = false;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() || entry.file_name().to_string_lossy().starts_with(".nakroth-") { continue; }
        let path = entry.path();
        let Ok(bytes) = fs::read(path.join("package.json")) else { continue };
        let Ok(manifest) = serde_json::from_slice::<Value>(&bytes) else { continue };
        let Some(name) = manifest["name"].as_str() else { continue };
        let publisher = manifest["publisher"].as_str().unwrap_or("local");
        if format!("{publisher}.{name}").eq_ignore_ascii_case(id) {
            fs::remove_dir_all(path)?;
            found = true;
        }
    }
    anyhow::ensure!(found, "No installed extension matches {id}");
    Ok(())
}

pub fn uninstall_extension(ext: &InstalledVsixExtension) -> Result<()> {
    if ext.install_dir.exists() {
        let root = ext.install_dir.parent().context("Missing extension root")?;
        let _lock = lock_extension_changes(root)?;
        fs::remove_dir_all(&ext.install_dir)?;
    }
    Ok(())
}

/// Koma Native Extension Manifest (`nakroth-extension.json` — oneshot / daemon JSON-RPC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NativeExtensionRuntime {
    Oneshot,
    Daemon,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KomaExtensionManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub runtime: NativeExtensionRuntime,
    pub command: String,
    pub permissions: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn update_preserves_previous_files_and_rejects_stale_or_incompatible_packages() {
        let root = tempfile::tempdir().unwrap();
        let previous = root.path().join("demo.tool-1.0.0");
        fs::create_dir(&previous).unwrap();
        fs::write(previous.join("package.json"), br#"{"publisher":"demo","name":"tool","version":"1.0.0"}"#).unwrap();
        fs::write(previous.join("data"), "preserved").unwrap();
        let archive_path = root.path().join("update.vsix");
        let install = |engine: &str, from: &str| {
            let mut archive = zip::ZipWriter::new(File::create(&archive_path).unwrap());
            archive.start_file("extension/package.json", zip::write::SimpleFileOptions::default()).unwrap();
            archive.write_all(json!({"publisher":"demo","name":"tool","version":"1.1.0","engines":{"vscode":engine}}).to_string().as_bytes()).unwrap();
            archive.finish().unwrap();
            install_checked_vsix(&archive_path, root.path(), Some(("demo.tool", "1.1.0", true)), Some((from, true)))
        };
        assert!(install("^1.999.0", "1.0.0").is_err());
        assert!(install("*", "0.9.0").is_err());
        assert!(install("*", "1.0.0").is_err());
        fs::write(previous.join(".nakroth-source"), "local").unwrap();
        assert!(install("*", "1.0.0").is_err());
        fs::write(previous.join(".nakroth-source"), "marketplace").unwrap();
        let updated = install("*", "1.0.0").unwrap();
        assert_eq!(fs::read_to_string(previous.join("data")).unwrap(), "preserved");
        assert_eq!(fs::read_to_string(updated.install_dir.join(".nakroth-source")).unwrap(), "marketplace");
        assert_eq!(installed_extension_dirs(root.path()), vec![updated.install_dir]);
    }

    #[test]
    fn update_rejects_changed_source_and_invalid_identity_before_publish() {
        let root = tempfile::tempdir().unwrap();
        let previous = root.path().join("demo.tool-1.0.0");
        fs::create_dir(&previous).unwrap();
        fs::write(previous.join("package.json"), br#"{"publisher":"demo","name":"tool","version":"1.0.0"}"#).unwrap();
        fs::write(previous.join(".nakroth-source"), "marketplace").unwrap();
        let archive_path = root.path().join("update.vsix");
        let install = |manifest: Value, verified: bool| {
            let mut zip = zip::ZipWriter::new(File::create(&archive_path).unwrap());
            zip.start_file("extension/package.json", zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(manifest.to_string().as_bytes()).unwrap();
            zip.finish().unwrap();
            install_checked_vsix(&archive_path, root.path(), Some(("demo.tool", "1.1.0", true)), Some(("1.0.0", verified)))
        };
        let valid = json!({"publisher":"Demo","name":"Tool","version":"1.1.0","engines":{"vscode":"*"}});
        assert!(install(valid.clone(), false).is_err());
        for (key, value) in [("publisher", "other"), ("name", "tool-alt"), ("version", "1.2.0"), ("main", "./missing.js")] {
            let mut broken = valid.clone();
            broken[key] = json!(value);
            assert!(install(broken, true).is_err());
        }
        let lock = lock_extension_changes(root.path()).unwrap();
        assert!(install(valid.clone(), true).is_err());
        drop(lock);
        assert_eq!(installed_extension_dirs(root.path()), vec![previous]);
        assert!(!fs::read_dir(root.path()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".nakroth-staging-")));
        assert!(install(valid, true).is_ok());
    }

    #[test]
    fn broken_js_installation_never_replaces_the_previous_version() {
        let root = std::env::temp_dir().join(format!("nk-rollback-{}", std::process::id()));
        let installed = root.join("test.editor-1.0.0");
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join("main.js"), "existing").unwrap();
        let path = root.join("incomplete.vsix");
        let mut archive = zip::ZipWriter::new(File::create(&path).unwrap());
        archive.start_file("extension/package.json", zip::write::SimpleFileOptions::default()).unwrap();
        archive.write_all(br#"{"publisher":"test","name":"editor","version":"1.0.0","main":"./missing.js"}"#).unwrap();
        archive.finish().unwrap();
        let result = install_local_vsix(&path, &root);
        let preserved = fs::read_to_string(installed.join("main.js")).ok();
        let _ = fs::remove_dir_all(root);
        assert!(result.is_err(), "missing entry point accepted");
        assert_eq!(preserved.as_deref(), Some("existing"));
    }

    #[test]
    fn uninstall_matches_manifest_id_instead_of_folder_prefix() {
        let root = std::env::temp_dir().join(format!("nk-ext-id-{}", std::process::id()));
        for name in ["code", "code-tools"] {
            let dir = root.join(format!("test.{name}-1.0.0"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("package.json"), json!({"publisher":"test", "name":name}).to_string()).unwrap();
        }
        remove_installed_versions(&root, "test.code").unwrap();
        assert!(!root.join("test.code-1.0.0").exists());
        assert!(root.join("test.code-tools-1.0.0").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_manifest_path_components_before_install() {
        for bad in ["", ".", "..", "../elsewhere", "nested/name", "C:\\evil", "name:version"] {
            assert!(!valid_vsix_manifest_component(bad), "accepted {bad:?}");
        }
        for good in ["rust-lang", "rust-analyzer", "1.2.0-beta+1"] {
            assert!(valid_vsix_manifest_component(good), "rejected {good:?}");
        }
    }

    #[test]
    fn installs_local_vsix_parses_contributes_and_uninstalls_cleanly() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let tmp = std::env::temp_dir().join(format!("nakroth-vsix-{nanos}"));
        fs::create_dir_all(&tmp).unwrap();
        let vsix = tmp.join("crimson.vsix");
        {
            let f = File::create(&vsix).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("extension/package.json", opts).unwrap();
            zw.write_all(
                br#"{
                    "name": "abyssal-pack",
                    "publisher": "nakroth",
                    "version": "1.2.0",
                    "contributes": {
                        "themes": [{"label": "Crimson", "path": "./themes/crimson.json"}],
                        "snippets": [{"language": "rust", "path": "./snippets/rs.json"}]
                    }
                }"#,
            )
            .unwrap();
            zw.start_file("extension/themes/crimson.json", opts).unwrap();
            zw.write_all(br##"{"name":"Crimson","colors":{"editor.background":"#121216"}}"##)
                .unwrap();
            zw.finish().unwrap();
        }

        let ext_root = tmp.join("vscode-extensions");
        let installed = install_local_vsix(&vsix, &ext_root).unwrap();
        assert_eq!(installed.id, "nakroth.abyssal-pack");
        assert_eq!(installed.contributions.themes, vec!["./themes/crimson.json"]);
        assert_eq!(installed.contributions.snippets, vec!["./snippets/rs.json"]);
        assert!(installed.install_dir.join("themes/crimson.json").is_file());

        // Installing a replacement of the same version must not retain deleted files.
        let replacement = tmp.join("replacement.vsix");
        {
            let f = File::create(&replacement).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file("extension/package.json", zip::write::SimpleFileOptions::default()).unwrap();
            zw.write_all(br#"{"name":"abyssal-pack","publisher":"nakroth","version":"1.2.0"}"#).unwrap();
            zw.finish().unwrap();
        }
        install_local_vsix(&replacement, &ext_root).unwrap();
        assert!(!installed.install_dir.join("themes/crimson.json").exists());

        uninstall_extension(&installed).unwrap();
        assert!(!installed.install_dir.exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn builds_marketplace_gallery_query_payload() {
        let q = build_marketplace_query_payload("Gruvbox", 1, 25, MarketplaceSortBy::InstallCount);
        assert_eq!(q["filters"][0]["sortBy"], 4);
        assert_eq!(q["filters"][0]["criteria"][1]["value"], "Gruvbox");
    }

    #[test]
    fn test_explorer_discovers_rust_python_ts_and_go_tests() {
        use test_explorer::*;
        let rs = "#[test]\nfn my_rust_test() {}\n#[tokio::test]\nasync fn async_ok() {}\n";
        let found = discover_tests_in_source("lib.rs".into(), "rs", rs);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "my_rust_test");
        let cmd = exact_run_command(&found[0], Some("vsix_ext"));
        assert!(cmd.contains(&"--exact".to_string()));
    }

    #[test]
    fn dap_debugger_breakpoints_and_rustc_problem_matcher_work() {
        use debugger::*;
        use tasks_runner::*;

        let mut dap = DapDebugSession::default();
        let file = PathBuf::from("src/main.rs");
        assert!(dap.toggle_breakpoint(file.clone(), 42));
        assert!(dap.set_condition(&file, 42, Some("x > 10".into())));
        assert_eq!(dap.breakpoints[0].condition.as_deref(), Some("x > 10"));

        dap.stack_frames.push(StackFrameItem {
            id: 1,
            name: "nakroth::main".into(),
            file: file.clone(),
            line: 42,
            column: 5,
        });
        dap.locals.push(DebugVariable {
            name: "x".into(),
            value: "15".into(),
            type_name: Some("i32".into()),
        });
        let ai_ctx = dap.format_crash_state_for_ai();
        assert!(ai_ctx.contains("nakroth::main") && ai_ctx.contains("`x` = `15`"));

        let rustc_out = "error[E0425]: cannot find value `foo`\n --> crates/app/src/lib.rs:19:9\n";
        let probs = run_rustc_problem_matcher(rustc_out);
        assert_eq!(probs.len(), 1);
        assert_eq!(probs[0].line, 19);
        assert_eq!(probs[0].severity, "error");
    }
}
