//! Level 1 Native Rust VSIX Engine:
//! Parses installed VS Code `.vsix` packages (`package.json`) for:
//! - TextMate Grammars (`contributes.grammars` -> `.tmLanguage.json` token highlight rules)
//! - Code Snippets (`contributes.snippets` -> Tab-expandable templates per language)
//! - Language Configurations (`language-configuration.json` -> line comments & auto-closing pairs)
//! - JS Extension Host & Webview capability classification (`NativeActive`, `NodeHost`, `WebviewCapable`)

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VsixTokenKind {
    Comment,
    String,
    Keyword,
    Function,
    TypeName,
    Number,
    Operator,
}

#[derive(Debug, Clone)]
pub struct VsixGrammarRule {
    pub kind: VsixTokenKind,
    pub keywords: Vec<String>,
    pub line_comment: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VsixSnippetEntry {
    pub prefix: String,
    pub body: String,
    pub description: String,
    pub source_ext: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VsixLangConfig {
    pub language_id: String,
    pub line_comment: Option<String>,
    #[serde(default)]
    pub block_comment: Option<(String, String)>,
    pub auto_closing_pairs: Vec<(String, String)>,
    #[serde(default)]
    pub auto_close_before: Option<String>,
    #[serde(default)]
    pub has_explicit_pairs: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VsixRuntimeCapability {
    NativeDeclarative,
    NodeExtensionHost,
    WebviewAndNodeHost,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledVsixMeta {
    pub id: String,
    pub display_name: String,
    pub version: String,
    pub install_dir: PathBuf,
    pub main_js: Option<PathBuf>,
    pub js_disabled: bool,
    pub capability: VsixRuntimeCapability,
    pub commands: Vec<(String, String)>,
    #[serde(default)]
    pub hidden_commands: Vec<String>,
    #[serde(default)]
    pub tree_actions: Vec<TreeAction>,
    pub webview_views: Vec<(String, String)>,
    #[serde(default)]
    pub side_views: Vec<SideView>,
    pub grammar_count: usize,
    pub snippet_count: usize,
    pub theme_count: usize,
    pub icon_theme_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeAction {
    #[serde(default)]
    pub inline: bool,
    pub command: String,
    pub title: String,
    pub when: String,
    pub enablement: String,
    pub order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SideView {
    pub container: String,
    pub title: String,
    pub view: String,
    pub label: String,
    pub right: bool,
    #[serde(default)]
    pub bottom: bool,
    pub tree: bool,
    pub icon: Option<PathBuf>,
    pub conditions: [String; 2],
}

pub(crate) fn localize_manifest(pkg:&mut Value, dir:&Path, locale:&str) {
    if !locale.bytes().all(|b|b.is_ascii_alphanumeric() || b==b'-') {return;}
    let mut labels=serde_json::Map::new();
    for file in ["package.nls.json".to_string(),format!("package.nls.{locale}.json")] {
        let path=dir.join(file);
        if !fs::metadata(&path).is_ok_and(|m|m.is_file() && m.len()<4*1024*1024) {continue;}
        let Ok(data)=fs::read_to_string(&path) else {continue};
        if let Ok(Value::Object(map))=serde_json::from_str(&theme_core::strip_jsonc(data.trim_start_matches('\u{feff}'))) {labels.extend(map);}
    }
    if labels.is_empty() {return;}
    fn replace(v:&mut Value, labels:&serde_json::Map<String,Value>){
        match v {
            Value::Object(map)=>for (key,child) in map {
                if matches!(key.as_str(),"label"|"displayName"|"name"|"title"|"description"|"category"|"tooltip"|"markdownDescription") {
                    if let Some(label)=child.as_str().and_then(|s|s.strip_prefix('%')).and_then(|s|s.strip_suffix('%')).and_then(|key|labels.get(key)) {
                        if let Some(text)=label.as_str().or_else(||label["message"].as_str()) {*child=Value::String(text.into());}
                    }
                }
                if child.is_array() || child.is_object() {replace(child,labels);}
            },
            Value::Array(list)=>for child in list {replace(child,labels)},
            _=>{}
        }
    }
    replace(&mut pkg["contributes"],&labels);
    for key in ["displayName","description"] {
        if let Some(text)=pkg[key].as_str().and_then(|s|s.strip_prefix('%')).and_then(|s|s.strip_suffix('%')).and_then(|key|labels.get(key)).and_then(Value::as_str){pkg[key]=Value::String(text.into());}
    }
}

fn scan_side_views(dir: &Path, contributes: &Value) -> Vec<SideView> {
    let mut result = Vec::new();
    for (location, right) in [("activitybar", false), ("secondarySidebar", true), ("panel", false)] {
        for container in contributes["viewsContainers"][location].as_array().into_iter().flatten() {
            let Some(id) = container["id"].as_str().filter(|s| !s.is_empty()) else { continue };
            let icon = container["icon"].as_str().and_then(|name| {
                let rel = Path::new(name);
                if !rel.components().all(|part| matches!(part, std::path::Component::Normal(_) | std::path::Component::CurDir)) {return None;}
                let path = dir.join(rel);
                let metadata = fs::metadata(&path).ok()?;
                (metadata.is_file() && metadata.len() <= 1024 * 1024 && path.canonicalize().ok()?.starts_with(dir.canonicalize().ok()?)).then_some(path)
            });
            for item in contributes["views"][id].as_array().into_iter().flatten() {
                let tree = item["type"] != "webview";
                let Some(view) = item["id"].as_str().filter(|v| !v.is_empty()) else { continue };
                let title = container["title"].as_str().filter(|s| !s.starts_with('%')).unwrap_or(id);
                result.push(SideView {
                    container: id.into(), title: title.into(), view: view.into(), right, tree, bottom:location=="panel",
                    label: item["name"].as_str().filter(|s| !s.starts_with('%')).unwrap_or(title).into(),
                    icon: icon.clone(), conditions: [container, item].map(|c| c["when"].as_str().unwrap_or_default().into()),
                });
            }
        }
    }
    for id in ["explorer", "scm", "debug", "test", "remote", "search"] {
        for v in contributes["views"][id].as_array().into_iter().flatten() {
            let Some(view) = v["id"].as_str().filter(|s| !s.is_empty()) else {continue};
            let name=v["name"].as_str().unwrap_or(view);
            result.push(SideView {container:id.into(),title:name.into(),view:view.into(),label:name.into(),right:false,bottom:false,
                tree:v["type"] != "webview", icon:None, conditions:[String::new(),v["when"].as_str().unwrap_or_default().into()]});
        }
    }
    result
}

// Adapted from rokartur/rscode ca46d3a, native/crates/config/src/debuggers.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
#[derive(Debug, Clone, PartialEq)]
pub struct DebugAdapter {
    pub extension_id: String,
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub languages: Vec<String>,
}

fn debugger_args(value: &Value) -> Option<Vec<String>> {
    if value.is_null() { return Some(Vec::new()); }
    value.as_array()?.iter().map(|v| v.as_str().map(str::to_owned)).collect()
}

fn contributed_adapter(id: &str, dir: &Path, entry: &Value) -> Option<DebugAdapter> {
    let entry = crate::launch::effective_config_for_platform(entry, crate::launch::current_platform_key());
    let local_file = |name: &str| {
        let path = Path::new(name);
        if !path.components().all(|c| matches!(c, std::path::Component::CurDir | std::path::Component::Normal(_))) { return None; }
        let path = dir.join(path);
        (path.is_file() && path.canonicalize().ok()?.starts_with(dir.canonicalize().ok()?)).then_some(path)
    };
    let program = local_file(entry["program"].as_str()?)?;
    let mut args = debugger_args(&entry["runtimeArgs"])?;
    let executable = match entry["runtime"].as_str() {
        None => program,
        Some(runtime) => {
            args.push(program.to_string_lossy().into_owned());
            match runtime {
                "node" | "python" | "python3" | "java" | "dotnet" => PathBuf::from(runtime),
                _ => local_file(runtime)?,
            }
        }
    };
    args.extend(debugger_args(&entry["args"])?);
    Some(DebugAdapter { extension_id: id.to_owned(), executable, args, languages: debugger_args(&entry["languages"])? })
}

#[derive(Debug, Default, Clone)]
pub struct VsixLanguageRuntime {
    pub zed_extensions: crate::zed::Catalog,
    pub debug_adapters: std::collections::BTreeMap<String, DebugAdapter>,
    /// Maps lowercase file extension (without dot, e.g. `"yml"`, `"prisma"`, `"vue"`) -> language id
    pub ext_to_lang: HashMap<String, String>,
    pub filenames: HashMap<String,String>,
    /// Language id -> language configuration (line comment, auto-closing pairs)
    pub lang_configs: HashMap<String, VsixLangConfig>,
    live_configs: std::collections::BTreeMap<u64, (String, Value)>,
    merged_configs: HashMap<String, VsixLangConfig>,
    document_languages: HashMap<PathBuf, String>,
    registered_ids: std::collections::BTreeSet<String>,
    /// Language id -> lightweight keyword/comment/string grammar rules extracted from `.tmLanguage.json`
    pub grammar_rules: HashMap<String, VsixGrammarRule>,
    /// Language id (or `"*"` global) -> VS Code snippets
    pub snippets_by_lang: HashMap<String, Vec<VsixSnippetEntry>>,
    /// All discovered installed `.vsix` metadata including JS entrypoints, commands, and webviews
    pub installed_metas: Vec<InstalledVsixMeta>,
    pub startup_host: bool,
    bundled_triggers: Vec<String>,
    pub use_vscode_host: bool,
    pub any_language_host: bool,
    pub host_languages: std::collections::HashSet<String>,
}

pub fn matches_document_selector(selector: &Value, language: &str, scheme: &str, path: &Path) -> bool {
    let matches = |filter: &Value| {
        if let Some(id) = filter.as_str() { return id == "*" || id == language; }
        if !filter.is_object() || filter["notebookType"].is_string() { return false; }
        if filter["scheme"].as_str().is_some_and(|s| s != "*" && s != scheme)
            || filter["language"].as_str().is_some_and(|s| s != "*" && s != language) { return false; }
        let pattern = &filter["pattern"];
        if pattern.is_null() { return true; }
        let Some(glob) = pattern.as_str().or_else(|| pattern["pattern"].as_str()) else {return false};
        if glob.is_empty() || glob.len() > 2048 { return false; }
        let base = pattern["base"].as_str().or_else(|| pattern["baseUri"]["fsPath"].as_str()).or_else(|| pattern["baseUri"]["path"].as_str());
        let relative = if let Some(base) = base {
            let base = if cfg!(windows) && base.starts_with('/') && base.as_bytes().get(2) == Some(&b':') { &base[1..] } else { base };
            let Ok(relative) = path.strip_prefix(base) else {return false};
            relative
        } else { path };
        globset::GlobBuilder::new(glob).literal_separator(true).case_insensitive(cfg!(windows))
            .build().is_ok_and(|g| g.compile_matcher().is_match(relative))
    };
    match selector {
        Value::Null => true,
        Value::Array(filters) => filters.iter().any(matches),
        filter => matches(filter),
    }
}

impl VsixLanguageRuntime {
    pub fn scan_installed(extensions_root: &Path) -> Self {
        Self::scan_enabled(extensions_root, &[])
    }

    pub fn scan_enabled(extensions_root: &Path, disabled_js_extensions: &[String]) -> Self {
        Self::from_dirs(crate::installed_extension_dirs(extensions_root),disabled_js_extensions,"en")
    }

    pub fn scan_bundled(extensions_root:&Path, disabled_js_extensions:&[String]) -> Self {
        Self::scan_localized(extensions_root,disabled_js_extensions,"en")
    }

    pub fn scan_localized(extensions_root:&Path,disabled_js_extensions:&[String],locale:&str)->Self {
        Self::from_dirs(crate::catalog_dirs(extensions_root),disabled_js_extensions,locale)
    }

    fn from_dirs(dirs:Vec<PathBuf>,disabled_js_extensions:&[String],locale:&str)->Self {
        let mut rt = Self::default();

        for dir in dirs {
            let Some(mut pkg) = crate::zed_manifest::manifest(&dir, true) else { continue };
            localize_manifest(&mut pkg,&dir,locale);

            let publisher = pkg.get("publisher").and_then(|v| v.as_str()).unwrap_or("local");
            let name = pkg.get("name").and_then(|v| v.as_str()).unwrap_or("ext");
            let id = format!("{publisher}.{name}");
            let display_name = pkg
                .get("displayName")
                .and_then(|v| v.as_str())
                .filter(|s| !s.starts_with('%'))
                .unwrap_or(name)
                .to_string();
            let version = pkg.get("version").and_then(|v| v.as_str()).unwrap_or("0.0.0").to_string();

            let main_js = pkg.get("main").and_then(Value::as_str).map(|main| {
                crate::resolve_main(&dir, main).unwrap_or_else(|| {
                    let path = Path::new(main);
                    if path.components().all(|part| matches!(part, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
                        let candidate = dir.join(path);
                        if !candidate.exists() { return candidate; }
                    }
                    dir.clone()
                })
            });

            let disabled = disabled_js_extensions.iter().any(|name| name.eq_ignore_ascii_case(&id));
            if pkg["zedManifest"] == true || pkg["zedManifest"].is_object() {
                if disabled { continue; }
                rt.zed_extensions.register(&id, &display_name, &pkg);
            }
            let js_disabled = main_js.is_some() && disabled;
            if !js_disabled && main_js.as_ref().is_some_and(|entry| entry.is_file()) {
                rt.use_vscode_host |= pkg["engines"]["vscode"].is_string();
                let events = crate::activation_events::read_activation_events(&id, &pkg);
                // Older packages with no declarations are activated by the host at startup.
                rt.startup_host |= events.is_empty();
                for event in events {
                    if event == "onLanguage" {
                        rt.any_language_host = true;
                    } else if let Some(id) = event.strip_prefix("onLanguage:") {
                        rt.host_languages.insert(id.to_owned());
                    } else if crate::is_builtin(&dir) && event.starts_with("workspaceContains:") {
                        rt.bundled_triggers.push(event["workspaceContains:".len()..].to_owned());
                    } else if matches!(event.as_str(), "*" | "onStartupFinished") || event.starts_with("workspaceContains:") {
                        rt.startup_host = true;
                    }
                }
            }
            let contributes = pkg.get("contributes");
            let mut commands = Vec::new();
            let mut tree_actions = Vec::new();
            let mut hidden_commands = Vec::new();
            let mut webview_views = Vec::new();
            let mut grammar_count = 0usize;
            let mut snippet_count = 0usize;
            let mut theme_count = 0usize;
            let mut icon_theme_count = 0usize;

            if let Some(c) = contributes {
                if !disabled_js_extensions.iter().any(|name| name.eq_ignore_ascii_case(&id)) {
                    for entry in c["debuggers"].as_array().into_iter().flatten() {
                        let Some(kind) = entry["type"].as_str().filter(|kind| !kind.is_empty() && *kind != "*") else { continue };
                        if let Some(adapter) = contributed_adapter(&id, &dir, entry) {
                            rt.debug_adapters.entry(kind.into()).or_insert(adapter);
                        }
                    }
                }
                theme_count = c.get("themes").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                icon_theme_count = c
                    .get("iconThemes")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);

                // 1. Languages & language-configuration.json
                if let Some(langs) = c.get("languages").and_then(|v| v.as_array()) {
                    for l in langs {
                        let Some(lang_id) = l.get("id").and_then(|v| v.as_str()) else {
                            continue;
                        };
                        let lid = lang_id.to_ascii_lowercase();
                        rt.registered_ids.insert(lid.clone());
                        for name in l["filenames"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                            rt.filenames.insert(name.to_ascii_lowercase(),lid.clone());
                        }
                        if let Some(exts) = l.get("extensions").and_then(|v| v.as_array()) {
                            for ext in exts {
                                if let Some(es) = ext.as_str() {
                                    let clean = es.trim_start_matches('.').to_ascii_lowercase();
                                    if !clean.is_empty() {
                                        rt.ext_to_lang.insert(clean, lid.clone());
                                    }
                                }
                            }
                        }
                        if let Some(cfg) = l.get("zedConfiguration").filter(|v| v.is_object()) {
                            if let Some(parsed) = language_config(&lid, cfg) {
                                rt.lang_configs.insert(lid.clone(), parsed);
                            }
                        } else if let Some(cfg_rel) = l.get("configuration").and_then(|v| v.as_str()) {
                            let cfg_path = dir.join(cfg_rel.trim_start_matches("./"));
                            if let Ok(cfg_raw) = fs::read_to_string(&cfg_path) {
                                if let Some(parsed_cfg) = parse_language_config(&lid, &cfg_raw) {
                                    rt.lang_configs.insert(lid.clone(), parsed_cfg);
                                }
                            }
                        }
                    }
                }

                // 2. TextMate Grammars (.tmLanguage.json)
                if let Some(grammars) = c.get("grammars").and_then(|v| v.as_array()) {
                    for g in grammars {
                        let lang_id = g
                            .get("language")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        let Some(rel_p) = g.get("path").and_then(|v| v.as_str()) else {
                            continue;
                        };
                        let g_path = dir.join(rel_p.trim_start_matches("./"));
                        if g_path.is_file() {
                            grammar_count += 1;
                            if !lang_id.is_empty() {
                                if let Ok(g_raw) = fs::read_to_string(&g_path) {
                                    let line_c = rt
                                        .lang_configs
                                        .get(&lang_id)
                                        .and_then(|cfg| cfg.line_comment.clone());
                                    if let Some(rule) = extract_tm_grammar_keywords(&g_raw, line_c) {
                                        rt.grammar_rules.insert(lang_id, rule);
                                    }
                                }
                            }
                        }
                    }
                }

                // 3. Snippets
                if let Some(snips) = c.get("snippets").and_then(|v| v.as_array()) {
                    for s in snips {
                        let lang_id = s
                            .get("language")
                            .and_then(|v| v.as_str())
                            .unwrap_or("*")
                            .to_ascii_lowercase();
                        let Some(rel_p) = s.get("path").and_then(|v| v.as_str()) else {
                            continue;
                        };
                        let s_path = dir.join(rel_p.trim_start_matches("./"));
                        if let Ok(s_raw) = fs::read_to_string(&s_path) {
                            for (scope, snippet) in scoped_snippets(&s_raw, &display_name, &lang_id) {
                                rt.snippets_by_lang.entry(scope).or_default().push(snippet);
                                snippet_count += 1;
                            }
                        }
                    }
                }

                // 4. Commands
                if let Some(cmds) = c.get("commands").and_then(|v| v.as_array()) {
                    for cmd in cmds {
                        let Some(cid) = cmd.get("command").and_then(|v| v.as_str()) else {
                            continue;
                        };
                        let title = cmd
                            .get("title")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.starts_with('%'))
                            .unwrap_or(cid);
                        let cat = cmd
                            .get("category")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.starts_with('%'));
                        let full_title = match cat {
                            Some(c_str) => format!("{c_str}: {title}"),
                            None => format!("{display_name}: {title}"),
                        };
                        let menus = &c["menus"];
                        for entry in menus["view/item/context"].as_array().into_iter().flatten()
                            .filter(|item| item["command"] == cid)
                        {
                            let group = entry["group"].as_str().unwrap_or_default();
                            let (name, order) = group.split_once('@').unwrap_or((group, "0"));
                            tree_actions.push(TreeAction {
                                inline: name == "inline",
                                command: cid.to_owned(), title: title.to_owned(),
                                when: entry["when"].as_str().unwrap_or_default().to_owned(),
                                enablement: cmd["enablement"].as_str().unwrap_or_default().to_owned(),
                                order: order.parse().unwrap_or_default(),
                            });
                        }
                        let mut palette = menus["commandPalette"].as_array().into_iter().flatten()
                            .filter(|item| item["command"] == cid).peekable();
                        if palette.peek().is_some() && palette.all(|entry| entry["when"] == "false" || entry["when"] == false) {
                            hidden_commands.push(cid.to_owned());
                        } else {
                            commands.push((cid.to_string(), full_title));
                        }
                    }
                }

                // 5. Webview views / custom editors
                if let Some(views_obj) = c.get("views").and_then(|v| v.as_object()) {
                    for (_container, arr) in views_obj {
                        if let Some(list) = arr.as_array() {
                            for v in list {
                                let vtype = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
                                if vtype == "webview" || v.get("id").is_some() {
                                    if let Some(vid) = v.get("id").and_then(|x| x.as_str()) {
                                        let vname = v
                                            .get("name")
                                            .and_then(|x| x.as_str())
                                            .unwrap_or(vid)
                                            .to_string();
                                        if vtype == "webview" {
                                            webview_views.push((vid.to_string(), vname));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(custom_eds) = c.get("customEditors").and_then(|v| v.as_array()) {
                    for ce in custom_eds {
                        if let Some(vid) = ce.get("viewType").and_then(|x| x.as_str()) {
                            let vname = ce
                                .get("displayName")
                                .and_then(|x| x.as_str())
                                .unwrap_or(vid)
                                .to_string();
                            webview_views.push((vid.to_string(), vname));
                        }
                    }
                }
            }

            let capability = if main_js.is_some() && !webview_views.is_empty() {
                VsixRuntimeCapability::WebviewAndNodeHost
            } else if main_js.is_some() {
                VsixRuntimeCapability::NodeExtensionHost
            } else {
                VsixRuntimeCapability::NativeDeclarative
            };

            rt.installed_metas.push(InstalledVsixMeta {
                id,
                display_name,
                version,
                side_views: if !js_disabled && main_js.as_ref().is_some_and(|p| p.is_file()) {
                    contributes.map(|c| scan_side_views(&dir, c)).unwrap_or_default()
                } else { Vec::new() },
                install_dir: dir,
                main_js,
                js_disabled,
                capability,
                commands,
                hidden_commands,
                tree_actions,
                webview_views,
                grammar_count,
                snippet_count,
                theme_count,
                icon_theme_count,
            });
        }

        rt
    }

    pub fn language_for_ext(&self, ext: &str) -> Option<&str> {
        let lower = ext.to_ascii_lowercase();
        if let Some(id) = self.ext_to_lang.get(&lower) { return Some(id); }
        Some(match lower.as_str() {
            "rs" => "rust", "ts" | "cts" | "mts" => "typescript", "tsx" => "typescriptreact",
            "js" | "cjs" | "mjs" => "javascript", "jsx" => "javascriptreact",
            "py" | "pyi" | "pyw" => "python", "md" => "markdown", "mdx" => "mdx", "rb" => "ruby",
            "cs" => "csharp", "h" | "cc" | "cxx" | "hpp" => "cpp", "kt" | "kts" => "kotlin",
            "yml" => "yaml", "htm" => "html", "ps1" | "psm1" => "powershell",
            "sh" | "bash" | "zsh" => "shellscript", "txt" | "" => "plaintext",
            _ => return None,
        })
    }

    pub fn language_ids(&self) -> Vec<String> {
        let mut ids = self.registered_ids.clone();
        ids.extend("plaintext rust javascript javascriptreact typescript typescriptreact json jsonc html css scss less markdown mdx xml yaml toml ini sql lua python java ruby c cpp csharp go php kotlin swift shellscript powershell dockerfile bat fsharp dart vue svelte diff git-commit git-rebase".split_whitespace().map(str::to_owned));
        ids.into_iter().collect()
    }

    pub fn set_document_language(&mut self, path: PathBuf, language: String) {
        self.document_languages.insert(path, language);
    }

    pub fn document_language(&self, path: &Path) -> Option<&str> {
        self.document_languages.get(path).map(String::as_str)
    }

    pub fn close_document(&mut self, path: &Path) {
        self.document_languages.remove(path);
    }

    pub fn reset_host_languages(&mut self) {
        self.document_languages.clear();
        self.live_configs.clear();
        self.merged_configs.clear();
    }

    pub fn set_live_config(&mut self, handle: u64, language: String, config: Value) {
        let old = self.live_configs.remove(&handle);
        if !language.is_empty() && config.is_object() {
            self.live_configs.insert(handle, (language.clone(), config));
        }
        for id in old.into_iter().map(|(id, _)| id).chain(std::iter::once(language)).filter(|id| !id.is_empty()) {
            self.merged_configs.remove(&id);
            let mut merged = self.lang_configs.get(&id).cloned();
            for (key, value) in self.live_configs.values().filter(|(key, _)| key == &id) {
                let Some(mut current) = language_config(key, value) else { continue };
                if let Some(previous) = merged {
                    if current.line_comment.is_none() { current.line_comment = previous.line_comment; }
                    if current.block_comment.is_none() { current.block_comment = previous.block_comment; }
                    if !current.has_explicit_pairs {
                        current.auto_closing_pairs = previous.auto_closing_pairs;
                        current.has_explicit_pairs = previous.has_explicit_pairs;
                    }
                    if current.auto_close_before.is_none() { current.auto_close_before = previous.auto_close_before; }
                }
                merged = Some(current);
            }
            if let Some(config) = merged { self.merged_configs.insert(id, config); }
        }
    }

    pub fn language_for_path(&self, path:&Path) -> Option<&str> {
        if let Some(id) = self.document_languages.get(path) { return Some(id); }
        let name=path.file_name()?.to_str()?.to_ascii_lowercase();
        if let Some(id)=self.filenames.get(&name) {return Some(id);}
        if name==".env" || name.starts_with(".env.") {return Some("dotenv");}
        for (index, _) in name.match_indices('.') {
            if let Some(id) = self.ext_to_lang.get(&name[index + 1..]) { return Some(id); }
        }
        self.language_for_ext(path.extension().and_then(|s|s.to_str()).unwrap_or_default())
    }

    pub fn needs_host_at_start(&self, project:&Path) -> bool {
        self.startup_host || self.bundled_triggers.iter().any(|name|project.join(name).is_file())
    }

    pub fn needs_host_for_document(&self, path: &Path) -> bool {
        if self.any_language_host { return true; }
        if self.host_languages.is_empty() { return false; }
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
        self.host_languages.contains(self.language_for_path(path).unwrap_or(&ext))
    }

    pub fn config_for_path(&self, path: &Path) -> Option<&VsixLangConfig> {
        let id = self.language_for_path(path)?;
        self.merged_configs.get(id).or_else(|| self.lang_configs.get(id))
    }

    pub fn closing_pair_for(&self, path: &Path, open: &str) -> Option<&str> {
        if let Some(config) = self.config_for_path(path).filter(|cfg| cfg.has_explicit_pairs || !cfg.auto_closing_pairs.is_empty()) {
            return config.auto_closing_pairs.iter().find(|(left, right)| left == open && !right.is_empty())
                .map(|(_, right)| right.as_str());
        }
        match open {
            "(" => Some(")"), "[" => Some("]"), "{" => Some("}"), "\"" => Some("\""), "'" => Some("'"),
            _ => None,
        }
    }

    pub fn is_closing_pair(&self, path: &Path, close: &str) -> bool {
        match self.config_for_path(path).filter(|cfg| cfg.has_explicit_pairs || !cfg.auto_closing_pairs.is_empty()) {
            Some(cfg) => cfg.auto_closing_pairs.iter().any(|(_, right)| right == close),
            None => matches!(close, ")" | "]" | "}" | "\"" | "'"),
        }
    }

    pub fn block_comment_for_path(&self, path: &Path) -> Option<(&str, &str)> {
        if let Some((open, close)) = self.config_for_path(path).and_then(|c| c.block_comment.as_ref()) {
            return Some((open.as_str(), close.as_str()));
        }
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
        match self.language_for_path(path).unwrap_or(&ext) {
            "html" | "xml" | "svg" | "markdown" | "vue" | "svelte" => Some(("<!--", "-->")),
            "lua" => Some(("--[[", "]]")),
            "powershell" => Some(("<#", "#>")),
            "rust" | "javascript" | "javascriptreact" | "typescript" | "typescriptreact" | "css" | "scss" | "less"
            | "c" | "cpp" | "csharp" | "java" | "kotlin" | "go" | "dart" | "sql" | "jsonc" | "php" | "swift" => Some(("/*", "*/")),
            _ => None,
        }
    }

    pub fn line_comment_for_path(&self, path: &Path) -> String {
        self.config_for_path(path).and_then(|cfg| cfg.line_comment.clone())
            .unwrap_or_else(|| self.line_comment_for_ext(path.extension().and_then(|e| e.to_str()).unwrap_or_default()))
    }

    pub fn line_comment_for_ext(&self, ext: &str) -> String {
        let low = ext.to_ascii_lowercase();
        if let Some(lid) = self.ext_to_lang.get(&low) {
            if let Some(cfg) = self.lang_configs.get(lid) {
                if let Some(lc) = &cfg.line_comment {
                    return lc.clone();
                }
            }
        }
        match low.as_str() {
            "py" | "sh" | "bash" | "zsh" | "yaml" | "yml" | "toml" | "rb" | "ps1" | "dockerfile" => {
                "#".to_string()
            }
            "sql" | "lua" | "hs" => "--".to_string(),
            "html" | "xml" | "svg" => "<!--".to_string(),
            _ => "//".to_string(),
        }
    }

    /// Expands a VS Code snippet matching `prefix` for file extension `ext`.
    pub fn expand_snippet(&self, ext: &str, prefix: &str) -> Option<String> {
        self.snippet_template(ext,prefix).map(clean_snippet_tabstops)
    }

    pub fn snippet_template_for_path(&self, path: &Path, prefix: &str) -> Option<&str> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
        self.snippet_for_language(self.language_for_path(path), ext, prefix)
    }

    pub fn snippet_template(&self, ext: &str, prefix: &str) -> Option<&str> {
        self.snippet_for_language(self.language_for_ext(ext), ext, prefix)
    }

    fn snippet_for_language(&self, language: Option<&str>, ext: &str, prefix: &str) -> Option<&str> {
        let prefix = prefix.trim();
        if prefix.is_empty() { return None; }
        let extension = ext.to_ascii_lowercase();
        for key in language.into_iter().chain([extension.as_str(), "*"]) {
            if let Some(entry) = self.snippets_by_lang.get(key)
                .and_then(|list| list.iter().find(|entry| entry.prefix == prefix)) {
                return Some(entry.body.as_str());
            }
        }
        None
    }

    /// Highlights a line using extracted TextMate grammar keywords/comments/strings for any
    /// installed `.vsix` language (YAML, Prisma, Svelte, Vue, Solidity, GraphQL, etc.).
    pub fn highlight_line(&self, ext: &str, line: &str) -> Vec<(std::ops::Range<usize>, VsixTokenKind)> {
        let low = ext.to_ascii_lowercase();
        let Some(lid) = self.ext_to_lang.get(&low) else {
            return Vec::new();
        };
        let Some(rule) = self.grammar_rules.get(lid) else {
            return Vec::new();
        };
        let mut spans = Vec::new();
        let bytes = line.as_bytes();
        let len = bytes.len();
        let mut i = 0usize;
        let lc_bytes = rule.line_comment.as_deref().map(|s| s.as_bytes());

        while i < len {
            if let Some(lc) = lc_bytes {
                if !lc.is_empty() && bytes[i..].starts_with(lc) {
                    spans.push((i..len, VsixTokenKind::Comment));
                    break;
                }
            }
            let b = bytes[i];
            if b == b'"' || b == b'\'' || b == b'`' {
                let quote = b;
                let start = i;
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' && i + 1 < len {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                spans.push((start..i, VsixTokenKind::String));
                continue;
            }
            if b.is_ascii_digit() {
                let start = i;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_') {
                    i += 1;
                }
                spans.push((start..i, VsixTokenKind::Number));
                continue;
            }
            if b.is_ascii_alphabetic() || b == b'_' || b == b'@' || b == b'$' {
                let start = i;
                i += 1;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-') {
                    i += 1;
                }
                let word = &line[start..i];
                if rule.keywords.iter().any(|kw| kw == word) {
                    spans.push((start..i, VsixTokenKind::Keyword));
                } else if i < len && bytes[i] == b'(' {
                    spans.push((start..i, VsixTokenKind::Function));
                } else if word.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false) {
                    spans.push((start..i, VsixTokenKind::TypeName));
                }
                continue;
            }
            i += 1;
        }
        spans
    }

    pub fn js_extensions(&self) -> Vec<&InstalledVsixMeta> {
        self.installed_metas
            .iter()
            .filter(|m| !m.js_disabled && m.main_js.is_some())
            .collect()
    }
}

fn strip_json_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_str = false;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            in_str = !in_str;
            out.push(c);
        } else if !in_str && c == '/' && chars.peek() == Some(&'/') {
            while let Some(nc) = chars.next() {
                if nc == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else if !in_str && c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            while let Some(nc) = chars.next() {
                if nc == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_language_config(lang_id: &str, raw: &str) -> Option<VsixLangConfig> {
    let clean = strip_json_comments(raw);
    let val: Value = serde_json::from_str(&clean).ok()?;
    language_config(lang_id, &val)
}

fn language_config(lang_id: &str, val: &Value) -> Option<VsixLangConfig> {
    let line_comment = val
        .get("comments")
        .and_then(|c| c.get("lineComment"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let mut auto_closing_pairs = Vec::new();
    let pairs = val["autoClosingPairs"].as_array().or_else(|| val["brackets"].as_array());
    if let Some(arr) = pairs {
        for item in arr {
            if let Some(pair) = item.as_array() {
                if pair.len() == 2 {
                    if let (Some(a), Some(b)) = (pair[0].as_str(), pair[1].as_str()) {
                        auto_closing_pairs.push((a.to_string(), b.to_string()));
                    }
                }
            } else if let (Some(a), Some(b)) = (
                item.get("open").and_then(|v| v.as_str()),
                item.get("close").and_then(|v| v.as_str()),
            ) {
                auto_closing_pairs.push((a.to_string(), b.to_string()));
            }
        }
    }
    Some(VsixLangConfig {
        language_id: lang_id.to_string(),
        line_comment: line_comment.filter(|s| !s.is_empty()),
        block_comment: val["comments"]["blockComment"].as_array().and_then(|parts| {
            let open = parts.first()?.as_str()?.trim();
            let close = parts.get(1)?.as_str()?.trim();
            (!open.is_empty() && !close.is_empty() && !open.contains(['\r','\n']) && !close.contains(['\r','\n']))
                .then(|| (open.to_owned(), close.to_owned()))
        }),
        auto_closing_pairs,
        has_explicit_pairs: pairs.is_some(),
        auto_close_before: val["autoCloseBefore"].as_str().map(str::to_owned),
    })
}

fn extract_tm_grammar_keywords(raw: &str, line_comment: Option<String>) -> Option<VsixGrammarRule> {
    let val: Value = serde_json::from_str(raw).ok()?;
    let mut kws: Vec<String> = Vec::new();
    fn walk(v: &Value, out: &mut Vec<String>) {
        if out.len() > 180 {
            return;
        }
        match v {
            Value::Object(map) => {
                let name = map.get("name").and_then(|x| x.as_str()).unwrap_or("");
                if name.contains("keyword") || name.contains("storage") || name.contains("constant.language") {
                    if let Some(pat) = map.get("match").and_then(|x| x.as_str()) {
                        // Extract plain word alternatives like `\b(if|else|return|fn)\b`
                        let cleaned = pat
                            .replace("\\b", " ")
                            .replace("(?:", " ")
                            .replace(['(', ')', '|', '^', '$', '?', '*', '+'], " ");
                        for tok in cleaned.split_whitespace() {
                            if tok.len() >= 2
                                && tok.len() <= 24
                                && tok.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                                && !out.iter().any(|e| e == tok)
                            {
                                out.push(tok.to_string());
                            }
                        }
                    }
                }
                for child in map.values() {
                    walk(child, out);
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    walk(item, out);
                }
            }
            _ => {}
        }
    }
    walk(&val, &mut kws);
    Some(VsixGrammarRule {
        kind: VsixTokenKind::Keyword,
        keywords: kws,
        line_comment,
    })
}

#[cfg(test)]
fn parse_vscode_snippets(raw: &str, source_ext: &str) -> Vec<VsixSnippetEntry> {
    scoped_snippets(raw, source_ext, "*").into_iter().map(|(_, snippet)| snippet).collect()
}

fn scoped_snippets(raw: &str, source_ext: &str, default_scope: &str) -> Vec<(String, VsixSnippetEntry)> {
    let clean = strip_json_comments(raw);
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&clean) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (_name, entry) in map {
        let body = match entry.get("body") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(arr)) => arr
                .iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            _ => continue,
        };
        let desc = entry
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let scopes = entry.get("scope").and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty()).unwrap_or(default_scope);
        let prefixes = entry["prefix"].as_str().into_iter()
            .chain(entry["prefix"].as_array().into_iter().flatten().filter_map(Value::as_str));
        for prefix in prefixes.filter(|s| !s.is_empty()) {
            for scope in scopes.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                out.push((scope.to_ascii_lowercase(), VsixSnippetEntry {
                    prefix: prefix.into(), body: body.clone(), description: desc.clone(),
                    source_ext: source_ext.into(),
                }));
            }
        }
    }
    out
}

fn clean_snippet_tabstops(raw:&str) -> String {
    crate::snippet::for_file(raw, "").text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_skips_transaction_dirs_and_duplicate_versions() {
        let root = std::env::temp_dir().join(format!("nakroth-runtime-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        for (folder, version, main) in [
            ("demo.tool-1.0.0", "1.0.0", "./missing.js"),
            ("demo.tool-2.0.0-beta", "2.0.0-beta", "./missing.js"),
            ("demo.tool-2.0.0", "2.0.0", "./main.js"),
            (".nakroth-staging-demo-3", "3.0.0", "./main.js"),
            (".nakroth-backup-demo-4", "4.0.0", "./main.js"),
        ] {
            let dir = root.join(folder);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("package.json"), format!(r#"{{"publisher":"demo","name":"tool","version":"{version}","main":"{main}"}}"#)).unwrap();
            if main == "./main.js" { fs::write(dir.join("main.js"), "module.exports = {};").unwrap(); }
        }
        let scan = VsixLanguageRuntime::scan_installed(&root);
        assert_eq!(scan.installed_metas.len(), 1);
        assert_eq!(scan.installed_metas[0].version, "2.0.0");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sidebar_manifest_keeps_locations_and_limits_icons_to_the_extension() {
        let root = tempfile::tempdir().unwrap();
        let meta = serde_json::json!({"viewsContainers":{"activitybar":[{"id":"a","icon":"../escape.svg"}],
            "secondarySidebar":[{"id":"b","when":"!compact"}],"panel":[{"id":"c","title":"Tools"}]},"views":{"c":[{"id":"cc"}],"a":[{"id":"aa","type":"webview"}],
            "b":[{"id":"bb","type":"webview","name":"Assistant"}]}});
        let sides=scan_side_views(root.path(), &meta);
        assert_eq!(sides.len(),3);
        assert!(sides[2].bottom && sides[2].tree && sides[2].view=="cc");
        assert!(sides[0].icon.is_none() && !sides[0].right);
        assert!(sides[1].right && sides[1].conditions[0] == "!compact");
    }

    #[test]
    fn missing_declared_main_is_not_classified_as_declarative() {
        let root = std::env::temp_dir().join(format!("nakroth-missing-main-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("demo.tool-1.0.0");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("package.json"), r#"{"publisher":"demo","name":"tool","version":"1.0.0","main":"./missing.js"}"#).unwrap();
        let scan = VsixLanguageRuntime::scan_installed(&root);
        assert_eq!(scan.installed_metas[0].capability, VsixRuntimeCapability::NodeExtensionHost);
        assert_eq!(scan.installed_metas[0].main_js.as_ref(), Some(&dir.join("missing.js")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn installed_debugger_resolves_runtime_arguments_and_rejects_escaping_paths() {
        let root = std::env::temp_dir().join(format!("nk-dap-pack-{}", std::process::id()));
        let dir = root.join("test.debug-1.0.0");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("adapter.js"), "").unwrap();
        fs::write(root.join("outside.js"), "").unwrap();
        fs::write(dir.join("package.json"), r#"{"publisher":"test","name":"debug","contributes":{"debuggers":[
            {"type":"demo","runtime":"node","runtimeArgs":["--no-warnings"],"program":"./adapter.js","args":["--stdio"],"windows":{"args":["--windows"]},"languages":["sample"]},
            {"type":"escape","program":"../outside.js"}, {"type":"factoryOnly"}]}}"#).unwrap();
        let rt = VsixLanguageRuntime::scan_installed(&root);
        assert_eq!(rt.debug_adapters.len(), 1);
        let adapter = &rt.debug_adapters["demo"];
        assert_eq!(adapter.executable, Path::new("node"));
        assert_eq!(adapter.args[0], "--no-warnings");
        assert_eq!(Path::new(&adapter.args[1]), dir.join("adapter.js"));
        assert_eq!(adapter.args[2], if cfg!(windows) { "--windows" } else { "--stdio" });
        assert!(VsixLanguageRuntime::scan_enabled(&root, &["test.debug".to_owned()]).debug_adapters.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn disabling_js_preserves_native_contributions_and_reenables_without_reinstall() {
        let root = std::env::temp_dir().join(format!("nk-toggle-{}", std::process::id()));
        let dir = root.join("test.pack-1.0.0");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("entry.mjs"), "").unwrap();
        fs::write(dir.join("package.json"), r#"{"publisher":"Test","name":"pack","main":"./entry",
            "activationEvents":["*","onLanguage:rust"],"contributes":{"languages":[{"id":"sample","extensions":[".sample"]}]}}"#).unwrap();
        let rt = VsixLanguageRuntime::scan_enabled(&root, &["test.PACK".into()]);
        assert!(rt.js_extensions().is_empty());
        assert!(!rt.startup_host && !rt.needs_host_for_document(Path::new("main.rs")));
        assert_eq!(rt.language_for_ext("sample"), Some("sample"));
        let enabled = VsixLanguageRuntime::scan_installed(&root);
        assert!(enabled.startup_host && enabled.needs_host_for_document(Path::new("main.rs")));
        assert_eq!(enabled.js_extensions().len(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn extension_host_only_starts_for_matching_events() {
        let root = std::env::temp_dir().join(format!("nk-demand-{}", std::process::id()));
        let dir = root.join("test.editor-1.0.0");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("main.js"), "").unwrap();
        for (event, startup, rust, python) in [
            ("onCommand:test.edit", false, false, false), ("onView:test", false, false, false),
            ("onLanguage:rust", false, true, false), ("onLanguage", false, true, true),
            ("onStartupFinished", true, false, false), ("*", true, false, false),
            ("workspaceContains:Cargo.toml", true, false, false),
        ] {
            let manifest = serde_json::json!({"publisher":"test", "name":"editor", "main":"./main.js", "activationEvents":[event]});
            fs::write(dir.join("package.json"), manifest.to_string()).unwrap();
            let rt = VsixLanguageRuntime::scan_installed(&root);
            assert_eq!(rt.startup_host, startup, "{event}");
            assert_eq!(rt.needs_host_for_document(Path::new("main.rs")), rust, "{event}");
            assert_eq!(rt.needs_host_for_document(Path::new("main.py")), python, "{event}");
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn bundled_extensions_are_read_only_and_user_copies_take_precedence() {
        let root=tempfile::tempdir().unwrap();
        let rt=VsixLanguageRuntime::scan_bundled(root.path(),&[]);
        assert_eq!(rt.installed_metas.len(),10);
        assert!(rt.installed_metas.iter().any(|m| m.id == "rscode.zed-support" && m.main_js.is_none() && m.commands.is_empty()));
        assert!(!rt.needs_host_at_start(root.path()));
        fs::write(root.path().join(".env.example"),"").unwrap();
        assert!(rt.needs_host_at_start(root.path()));
        assert_eq!(rt.language_for_path(Path::new("httpd.conf")),Some("apacheconf"));
        assert_eq!(rt.language_for_path(Path::new("main.blood")),Some("blood"));
        let user=root.path().join("rscode.apache-2.0.0");
        fs::create_dir(&user).unwrap();
        fs::write(user.join("package.json"),r#"{"publisher":"rscode","name":"apache","version":"2.0.0"}"#).unwrap();
        let rt=VsixLanguageRuntime::scan_bundled(root.path(),&[]);
        assert_eq!(rt.installed_metas.len(),10);
        assert!(rt.installed_metas.iter().any(|m| m.id == "rscode.zed-support" && m.main_js.is_none() && m.commands.is_empty()));
        assert!(rt.installed_metas.iter().any(|m|m.install_dir==user));
    }

    #[test]
    fn builtin_language_ids_work_without_language_packs() {
        let mut rt = VsixLanguageRuntime::default();
        assert_eq!(rt.language_for_ext("RS"), Some("rust"));
        assert_eq!(rt.language_for_ext("tsx"), Some("typescriptreact"));
        rt.ext_to_lang.insert("rs".into(), "custom".into());
        assert_eq!(rt.language_for_ext("rs"), Some("custom"));
    }

    #[test]
    fn parses_language_config_comments_and_pairs() {
        let raw = r##"{
            // comment inside jsonc
            "comments": { "lineComment": "#" },
            "autoClosingPairs": [["(", ")"], { "open": "{", "close": "}" }]
        }"##;
        let cfg = parse_language_config("python", raw).expect("parse cfg");
        assert_eq!(cfg.line_comment.as_deref(), Some("#"));
        assert_eq!(cfg.auto_closing_pairs.len(), 2);
    }

    #[test]
    fn snippet_references_choices_and_nested_placeholders() {
        assert_eq!(clean_snippet_tabstops(r"${1:hello} $1 ${2|red,blue|} ${3:${4:name}} \$5$0"), "hello hello red name $5");
    }

    #[test]
    fn parses_snippets_and_strips_tabstops() {
        let raw = r#"{
            "Log": {
                "prefix": ["clg", "log"],
                "body": ["console.log(${1:value});$0"],
                "description": "Console log"
            }
        }"#;
        let list = parse_vscode_snippets(raw, "TestExt");
        assert_eq!(list.len(), 2);
        assert_eq!(clean_snippet_tabstops(&list[0].body), "console.log(value);");
    }

    #[test]
    fn extracts_tm_grammar_keywords_and_highlights() {
        let grammar = r#"{
            "patterns": [
                { "name": "keyword.control.demo", "match": "\\b(model|enum|datasource)\\b" }
            ]
        }"#;
        let rule = extract_tm_grammar_keywords(grammar, Some("//".into())).expect("rule");
        assert!(rule.keywords.iter().any(|k| k == "model"));
        let mut rt = VsixLanguageRuntime::default();
        rt.ext_to_lang.insert("prisma".into(), "prisma".into());
        rt.grammar_rules.insert("prisma".into(), rule);
        let spans = rt.highlight_line("prisma", "model User \u{00e9} // note");
        assert!(spans.iter().any(|(_, k)| *k == VsixTokenKind::Keyword));
        assert!(spans.iter().any(|(_, k)| *k == VsixTokenKind::Comment));
    }
}
