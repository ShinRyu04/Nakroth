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
    pub auto_closing_pairs: Vec<(String, String)>,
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
    pub capability: VsixRuntimeCapability,
    pub commands: Vec<(String, String)>,
    pub webview_views: Vec<(String, String)>,
    pub grammar_count: usize,
    pub snippet_count: usize,
    pub theme_count: usize,
    pub icon_theme_count: usize,
}

#[derive(Debug, Default, Clone)]
pub struct VsixLanguageRuntime {
    /// Maps lowercase file extension (without dot, e.g. `"yml"`, `"prisma"`, `"vue"`) -> language id
    pub ext_to_lang: HashMap<String, String>,
    /// Language id -> language configuration (line comment, auto-closing pairs)
    pub lang_configs: HashMap<String, VsixLangConfig>,
    /// Language id -> lightweight keyword/comment/string grammar rules extracted from `.tmLanguage.json`
    pub grammar_rules: HashMap<String, VsixGrammarRule>,
    /// Language id (or `"*"` global) -> VS Code snippets
    pub snippets_by_lang: HashMap<String, Vec<VsixSnippetEntry>>,
    /// All discovered installed `.vsix` metadata including JS entrypoints, commands, and webviews
    pub installed_metas: Vec<InstalledVsixMeta>,
}

impl VsixLanguageRuntime {
    pub fn scan_installed(extensions_root: &Path) -> Self {
        let mut rt = Self::default();
        let dirs = crate::installed_extension_dirs(extensions_root);

        for dir in dirs {
            let pkg_path = dir.join("package.json");
            let Ok(raw) = fs::read_to_string(&pkg_path) else {
                continue;
            };
            let Ok(pkg) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };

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

            let main_js = pkg
                .get("main")
                .and_then(|v| v.as_str())
                .map(|m| {
                    let clean = m.trim_start_matches("./");
                    let mut p = dir.join(clean);
                    if !p.is_file() && p.extension().is_none() {
                        let js_p = p.with_extension("js");
                        if js_p.is_file() {
                            p = js_p;
                        }
                    }
                    p
                });

            let contributes = pkg.get("contributes");
            let mut commands = Vec::new();
            let mut webview_views = Vec::new();
            let mut grammar_count = 0usize;
            let mut snippet_count = 0usize;
            let mut theme_count = 0usize;
            let mut icon_theme_count = 0usize;

            if let Some(c) = contributes {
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
                        if let Some(cfg_rel) = l.get("configuration").and_then(|v| v.as_str()) {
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
                            let parsed = parse_vscode_snippets(&s_raw, &display_name);
                            snippet_count += parsed.len();
                            rt.snippets_by_lang
                                .entry(lang_id)
                                .or_default()
                                .extend(parsed);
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
                        commands.push((cid.to_string(), full_title));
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
                install_dir: dir,
                main_js,
                capability,
                commands,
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
        self.ext_to_lang.get(&ext.to_ascii_lowercase()).map(|s| s.as_str())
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
        let p = prefix.trim();
        if p.is_empty() {
            return None;
        }
        let mut keys = Vec::new();
        if let Some(lid) = self.language_for_ext(ext) {
            keys.push(lid.to_string());
        }
        keys.push(ext.to_ascii_lowercase());
        keys.push("*".to_string());
        for k in keys {
            if let Some(list) = self.snippets_by_lang.get(&k) {
                if let Some(found) = list.iter().find(|s| s.prefix == p) {
                    return Some(clean_snippet_tabstops(&found.body));
                }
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
                if !lc.is_empty() && line[i..].as_bytes().starts_with(lc) {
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
            .filter(|m| m.main_js.is_some())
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
    let line_comment = val
        .get("comments")
        .and_then(|c| c.get("lineComment"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let mut auto_closing_pairs = Vec::new();
    if let Some(arr) = val.get("autoClosingPairs").and_then(|v| v.as_array()) {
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
        line_comment,
        auto_closing_pairs,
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

fn parse_vscode_snippets(raw: &str, source_ext: &str) -> Vec<VsixSnippetEntry> {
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
        match entry.get("prefix") {
            Some(Value::String(p)) => out.push(VsixSnippetEntry {
                prefix: p.clone(),
                body: body.clone(),
                description: desc.clone(),
                source_ext: source_ext.to_string(),
            }),
            Some(Value::Array(arr)) => {
                for pv in arr {
                    if let Some(p) = pv.as_str() {
                        out.push(VsixSnippetEntry {
                            prefix: p.to_string(),
                            body: body.clone(),
                            description: desc.clone(),
                            source_ext: source_ext.to_string(),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn clean_snippet_tabstops(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() {
            if chars[i + 1] == '{' {
                if let Some(close) = chars[i + 2..].iter().position(|&c| c == '}') {
                    let inner: String = chars[i + 2..i + 2 + close].iter().collect();
                    if let Some((_, def)) = inner.split_once(':') {
                        out.push_str(def);
                    }
                    i += close + 3;
                    continue;
                }
            } else if chars[i + 1].is_ascii_digit() {
                i += 2;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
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
        let spans = rt.highlight_line("prisma", "model User // note");
        assert!(spans.iter().any(|(_, k)| *k == VsixTokenKind::Keyword));
        assert!(spans.iter().any(|(_, k)| *k == VsixTokenKind::Comment));
    }
}
