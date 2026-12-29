//! Adapted from rokartur/rscode 01d0bc7, zed_extensions/engine.rs and workbench/zed_code.rs (Apache-2.0).
use crate::zed_manifest::language_id;
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Map, Value};
use std::path::Path;

const COMPONENT: &[u8] = b"\0asm\x0d\0\x01\0";
const MODULE: &[u8] = b"\0asm\x01\0\0\0";

fn read_size(bytes: &mut &[u8]) -> Option<usize> {
    let mut size = 0;
    for shift in (0..=28).step_by(7) {
        let (&byte, rest) = bytes.split_first()?;
        if shift == 28 && byte > 15 { return None; }
        *bytes = rest;
        size |= usize::from(byte & 127) << shift;
        if byte < 128 { return Some(size); }
    }
    None
}

// Only inspect the API marker. Component validation and execution require Wasmtime.
pub(crate) fn component_version(bytes: &[u8]) -> Option<String> {
    fn sections(mut bytes: &[u8], component: bool, depth: usize) -> Option<String> {
        if depth > 16 { return None; }
        while let Some((&id, mut rest)) = bytes.split_first() {
            let size = read_size(&mut rest)?;
            let (mut body, tail) = rest.split_at_checked(size)?;
            bytes = tail;
            if id == 0 {
                let len = read_size(&mut body)?;
                let (name, data) = body.split_at_checked(len)?;
                if name == b"zed:api-version" {
                    let [a, b, c, d, e, f] = *data else { return None };
                    return Some(format!("{}.{}.{}", u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]), u16::from_be_bytes([e, f])));
                }
            } else if component && matches!(id, 1 | 4) {
                let nested = body.strip_prefix(if id == 1 { MODULE } else { COMPONENT })?;
                if let Some(version) = sections(nested, id == 4, depth + 1) { return Some(version); }
            }
        }
        None
    }
    sections(bytes.strip_prefix(COMPONENT)?, true, 0)
}

#[derive(Debug, Default, Clone)]
pub struct Catalog {
    servers: Vec<Value>,
    adapters: Vec<Value>,
}

impl Catalog {
    pub(crate) fn register(&mut self, id: &str, name: &str, pkg: &Value) {
        if pkg["zedCode"] != true || !pkg["zedManifest"].is_object() { return; }
        for (server, entry) in pkg["zedManifest"]["language_servers"].as_object().into_iter().flatten().take(256) {
            if server.is_empty() || !server.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) { continue; }
            let opt_in: Vec<_> = entry["opt_in_languages"].as_array().into_iter().flatten()
                .filter_map(Value::as_str).map(language_id).collect();
            let names = entry["languages"].as_array().map(Vec::as_slice)
                .unwrap_or_else(|| std::slice::from_ref(&entry["language"]));
            let mut language_ids = Map::new();
            let mut languages = Vec::new();
            for language in names.iter().filter_map(Value::as_str) {
                let key = language_id(language);
                let lsp_id = entry["language_ids"][language].as_str().unwrap_or(&key);
                language_ids.insert(key.clone(), json!(lsp_id));
                if !opt_in.contains(&key) { languages.push(key); }
            }
            self.servers.push(json!({"extensionId":id, "extensionName":name, "server":server,
                "name":entry["name"].as_str().unwrap_or(server), "languages":languages,
                "languageIds":language_ids, "optInLanguages":opt_in, "codeActionKinds":entry["code_action_kinds"]}));
        }
        for debugger in pkg["contributes"]["debuggers"].as_array().into_iter().flatten() {
            if let Some(adapter) = debugger["type"].as_str() {
                self.adapters.push(json!({"adapter":adapter, "extensionId":id, "extensionName":name}));
            }
        }
    }

    pub(crate) fn request(&self, command: &str, request: &Value, trusted: bool, root: &Path, settings: impl FnOnce() -> Value) -> Result<Value> {
        match command {
            "_zed.languageServers" => {
                let language = request.as_str();
                return Ok(Value::Array(self.servers.iter().filter(|server| language.is_none_or(|id| {
                    server["languages"].as_array().is_some_and(|ids| ids.iter().any(|lang| lang == id))
                })).cloned().collect()));
            }
            "_zed.debugAdapters" => return Ok(json!(self.adapters)),
            _ => ensure!(trusted, "Trust the workspace to use Zed language servers and debug adapters"),
        }
        if !request["folder"].is_null() {
            let folder = Path::new(request["folder"].as_str().context("invalid Zed workspace folder")?);
            ensure!(folder.is_absolute() && folder.canonicalize()? == root.canonicalize()?, "untrusted Zed workspace folder");
        }
        match command {
            "_zed.languageServerCommand" | "_zed.languageServerStatus" | "_zed.languageServerInitializationOptions" | "_zed.languageServerWorkspaceConfiguration" => {}
            _ => bail!("{command} requires the Zed WASI component host"),
        }
        let server = request["server"].as_str().context("missing Zed server")?;
        ensure!(self.servers.iter().any(|entry| entry["extensionId"] == request["extensionId"] && entry["server"] == server), "unknown or disabled Zed server");
        let config = settings();
        let setting = |key: &str| {
            let workspace = &config["workspace"]["contents"][server];
            workspace.get(key).unwrap_or(&config["userLocal"]["contents"][server][key])
        };
        let binary = setting("binary");
        let resolved = server_command(server, binary);
        if command == "_zed.languageServerStatus" {
            return Ok(match resolved {
                Ok(_) => json!({"status":"none"}),
                Err(err) => json!({"status":"failed","message":err.to_string()}),
            });
        }
        let resolved = resolved?;
        if command == "_zed.languageServerCommand" { return Ok(resolved); }
        let options = setting(if command == "_zed.languageServerInitializationOptions" { "initializationOptions" } else { "settings" });
        ensure!(options.is_null() || options.is_object(), "invalid Zed server settings");
        Ok(options.clone())
    }
}

fn server_command(server: &str, binary: &Value) -> Result<Value> {
    let fallback = match server {
        "blood" => Some(("blood", "lsp")),
        "mdx" | "mdx-language-server" => Some(("mdx-language-server", "--stdio")),
        _ => None,
    };
    let path = match binary["path"].as_str() {
        Some(value) if !value.is_empty() => Path::new(value).to_owned(),
        _ => {
            ensure!(binary["path"].is_null() || binary["path"] == "", "invalid {server}.binary.path");
            let (name, _) = fallback.context("set the binary path or provide a Zed WASI component host")?;
            lang::lsp::discover_server_binary(name, None).with_context(|| format!("{name} is not on PATH"))?
        }
    };
    ensure!(path.is_absolute() && path.is_file(), "{server}.binary.path must refer to an absolute file");
    let args = match binary.get("arguments") {
        Some(value) => serde_json::from_value::<Vec<String>>(value.clone()).context("invalid language server arguments")?,
        None => fallback.into_iter().map(|(_, arg)| arg.to_owned()).collect(),
    };
    let env = match binary.get("env") {
        Some(value) => serde_json::from_value::<std::collections::BTreeMap<String, String>>(value.clone()).context("invalid language server environment")?,
        None => Default::default(),
    };
    Ok(json!({"command":path, "args":args, "env":env}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::VsixLanguageRuntime;

    #[test]
    fn enabled_only_and_configuration_requires_trust() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("demo");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("extension.toml"), "id='demo'\nversion='1.0.0'\n[language_servers.foo]\nlanguages=['C++','C#']\nopt_in_languages=['C#']\n[language_servers.foo.language_ids]\n'C++'='custom'\n[debug_adapters.dbg]\nschema_path='schema.json'").unwrap();
        std::fs::write(dir.join("schema.json"), "{}").unwrap();
        std::fs::copy(crate::builtin_root().unwrap().join("blood/extension.wasm"), dir.join("extension.wasm")).unwrap();
        let disabled = VsixLanguageRuntime::scan_enabled(temp.path(), &["zed.demo".into()]);
        assert!(disabled.zed_extensions.servers.is_empty());
        let catalog = VsixLanguageRuntime::scan_installed(temp.path()).zed_extensions;
        let query = |command, request: Value, trusted| catalog.request(command, &request, trusted, temp.path(), || {
            assert!(trusted);
            json!({"userLocal":{"contents":{"foo":{"binary":{"path":dir.join("fixture"),"arguments":["--stdio"]}}}}})
        });
        let servers = query("_zed.languageServers", json!("cpp"), false).unwrap();
        assert_eq!(servers[0]["languageIds"]["cpp"], "custom");
        assert_eq!(query("_zed.languageServers", json!("csharp"), false).unwrap(), json!([]));
        assert_eq!(query("_zed.debugAdapters", Value::Null, false).unwrap()[0]["adapter"], "dbg");
        let req = json!({"extensionId":"zed.demo", "server":"foo"});
        assert!(query("_zed.languageServerCommand", req.clone(), false).is_err());
        assert_eq!(query("_zed.languageServerStatus", req.clone(), true).unwrap()["status"], "failed");
        std::fs::write(dir.join("fixture"), "").unwrap();
        let value = query("_zed.languageServerCommand", req.clone(), true).unwrap();
        assert_eq!(value["args"], json!(["--stdio"]));
        assert_eq!(value["command"], json!(dir.join("fixture")));
        assert!(query("_zed.completionLabels", req.clone(), true).is_err());
        let mut outside = req;
        outside["folder"] = json!(temp.path().parent());
        assert!(query("_zed.languageServerCommand", outside, true).is_err());
    }
}
