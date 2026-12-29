//! Local declarative Zed packages. Adapted from rokartur/rscode cee4dce,
//! native/crates/exthost/src/zed_manifest/contributes.rs (Apache-2.0).
use serde_json::{json, Value};
use std::fs;
use std::path::{Component, Path, PathBuf};

fn inside(root: &Path, relative: &Path) -> Option<PathBuf> {
    if relative.as_os_str().is_empty() || !relative.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        return None;
    }
    let path = root.join(relative).canonicalize().ok()?;
    path.starts_with(root).then_some(path)
}

fn read_config(root: &Path, relative: &Path) -> Option<Value> {
    let path = inside(root, relative)?;
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > 1024 * 1024 { return None; }
    let table = toml::from_str::<toml::Table>(&fs::read_to_string(path).ok()?).ok()?;
    serde_json::to_value(table).ok()
}

pub(crate) fn language_id(name: &str) -> String {
    match name.to_lowercase().as_str() {
        "plain text" => "plaintext".into(),
        "c++" => "cpp".into(),
        "c#" => "csharp".into(),
        "shell script" | "bash" => "shellscript".into(),
        "tsx" => "typescriptreact".into(),
        "jsx" => "javascriptreact".into(),
        id => id.to_owned(),
    }
}

fn language(config: &Value) -> Option<Value> {
    let name = config["name"].as_str()?.trim();
    if name.is_empty() { return None; }
    let suffixes: Vec<_> = config["path_suffixes"].as_array().into_iter().flatten()
        .filter_map(Value::as_str).filter(|s| !s.is_empty()).collect();
    let extensions: Vec<_> = suffixes.iter().map(|s| format!(".{}", s.trim_start_matches('.'))).collect();
    let line_comment = config["line_comments"][0].as_str().map(str::trim_end).filter(|s| !s.is_empty());
    let pairs: Vec<_> = config["brackets"].as_array().into_iter().flatten()
        .filter(|pair| pair["close"] == true)
        .filter_map(|pair| Some([pair["start"].as_str()?, pair["end"].as_str()?]))
        .filter(|pair| pair.iter().all(|part| !part.is_empty())).collect();
    let pairs = config["brackets"].as_array().map(|_| pairs);
    let block = &config["block_comment"];
    let block = if block.is_object() { json!([block["start"], block["end"]]) } else { block.clone() };
    Some(json!({
        "id": language_id(name), "zedName": name, "filenames": suffixes, "extensions": extensions,
        "zedConfiguration": {"comments":{"lineComment":line_comment,"blockComment":block}, "autoClosingPairs": pairs,
            "autoCloseBefore":config["autoclose_before"]}
    }))
}

fn language_dirs(root: &Path, listed: &Value) -> Vec<PathBuf> {
    if let Some(dirs) = listed.as_array().filter(|dirs| !dirs.is_empty()) {
        return dirs.iter().filter_map(Value::as_str).take(256).map(PathBuf::from).collect();
    }
    let Some(path) = inside(root, Path::new("languages")) else { return Vec::new() };
    let Ok(entries) = fs::read_dir(path) else { return Vec::new() };
    let mut dirs: Vec<_> = entries.flatten().filter(|entry| entry.file_type().is_ok_and(|ty| ty.is_dir()))
        .take(256).map(|entry| Path::new("languages").join(entry.file_name())).collect();
    dirs.sort();
    dirs
}

fn component_metadata(root: &Path, pkg: &mut Value) {
    let version = inside(root, Path::new("extension.wasm")).and_then(|path| {
        let meta = path.metadata().ok()?;
        if !meta.is_file() || meta.len() > 32 * 1024 * 1024 { return None; }
        crate::zed::component_version(&fs::read(path).ok()?)
    });
    pkg["zedCode"] = json!(version.is_some());
    pkg["zedApiVersion"] = json!(version);
}

pub(super) fn manifest(dir: &Path, include_files: bool) -> Option<Value> {
    let json_path = dir.join("package.json");
    if json_path.is_file() {
        let mut pkg: Value = serde_json::from_slice(&fs::read(json_path).ok()?).ok()?;
        if pkg["publisher"] == "rscode" && pkg["name"] == "zed-support" {
            // The bundled JS client requires both WASI Preview 2 and vscode-languageclient 11.
            let fields = pkg.as_object_mut()?;
            for key in ["main", "browser", "activationEvents", "contributes"] {
                fields.remove(key);
            }
            pkg["description"] = json!("Inactive. Requires a Zed WASI component host and vscode-languageclient 11.0.0.");
        }
        if include_files && pkg["zedManifest"].is_object() {
            component_metadata(&dir.canonicalize().ok()?, &mut pkg);
        }
        return Some(pkg);
    }
    if !dir.join("extension.toml").is_file() { return None; }
    let root = dir.canonicalize().ok()?;
    let manifest = read_config(&root, Path::new("extension.toml"))?;
    let id = manifest["id"].as_str()?;
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')) { return None; }
    let version = manifest["version"].as_str()?;
    semver::Version::parse(version).ok()?;
    let mut pkg = json!({"publisher":"zed", "name":id, "version":version,
        "displayName":manifest["name"].as_str().unwrap_or(id),
        "description":manifest["description"].as_str().unwrap_or("Zed extension"),
        "zedManifest":true});
    if !include_files { return Some(pkg); }
    let languages: Vec<_> = language_dirs(&root, &manifest["languages"]).into_iter()
        .filter_map(|path| read_config(&root, &path.join("config.toml")))
        .filter_map(|config| language(&config)).collect();
    let listed: Vec<_> = match &manifest["snippets"] {
        Value::String(s) => vec![s.as_str()],
        Value::Array(list) => list.iter().filter_map(Value::as_str).take(256).collect(),
        _ => vec!["snippets.json"],
    };
    let snippets: Vec<_> = listed.into_iter().filter_map(|file| {
        let path = inside(&root, Path::new(file))?;
        let meta = path.metadata().ok()?;
        if !meta.is_file() || meta.len() > 4 * 1024 * 1024 { return None; }
        let stem = path.file_stem()?.to_str()?;
        let scope = if stem == "snippets" { "*".to_owned() } else { language_id(stem) };
        Some(json!({"language":scope,"path":file}))
    }).collect();
    let debuggers: Vec<_> = manifest["debug_adapters"].as_object().into_iter().flatten().take(256)
        .filter_map(|(name, entry)| {
            let default = format!("debug_adapter_schemas/{name}.json");
            let schema = entry["schema_path"].as_str().unwrap_or(&default);
            let path = inside(&root, Path::new(schema))?;
            let meta = path.metadata().ok()?;
            if !meta.is_file() || meta.len() > 1024 * 1024 { return None; }
            let schema: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
            schema.is_object().then(|| json!({"type":name,"label":name,
                "configurationAttributes":{"attach":schema,"launch":schema}}))
        }).collect();
    pkg["contributes"] = json!({"languages":languages, "snippets":snippets,"debuggers":debuggers});
    pkg["zedManifest"] = manifest;
    component_metadata(&root, &mut pkg);
    Some(pkg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_stays_inactive_and_blood_keeps_its_component_metadata() {
        let root = crate::builtin_root().unwrap();
        let bridge = manifest(&root.join("zed-support"), true).unwrap();
        assert!(bridge.get("main").is_none());
        assert!(bridge.get("activationEvents").is_none());
        assert!(bridge["contributes"]["commands"].is_null());
        let blood = manifest(&root.join("blood"), true).unwrap();
        assert_eq!(blood["zedApiVersion"], "0.7.0");
        assert_eq!(blood["zedManifest"]["language_servers"]["blood"]["languages"][0], "Blood");
        assert_eq!(blood["contributes"]["configuration"]["properties"]["blood.binary.path"]["restricted"], true);
    }

    #[test]
    fn local_zed_metadata_requires_a_component_for_code() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("extension.toml"), "id='sample'\nversion='1.0.0'\n[language_servers.demo]\nlanguages=['C++','C#']\nopt_in_languages=['C#']\n[debug_adapters.demo]\nschema_path='../invalid.json'").unwrap();
        fs::write(root.path().join("extension.wasm"), b"not a component").unwrap();
        let pkg = manifest(root.path(), true).unwrap();
        assert_eq!(pkg["zedManifest"]["language_servers"]["demo"]["languages"][0], "C++");
        assert_ne!(pkg["zedCode"], true);
        assert!(pkg["contributes"]["debuggers"][0].is_null());
    }
}
