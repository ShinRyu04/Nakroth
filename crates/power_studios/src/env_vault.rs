use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvEntry {
    pub key: String,
    pub value: String,
    pub line_no: usize,
    pub is_sensitive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvDiffReport {
    pub missing_in_env: Vec<String>,
    pub extra_in_env: Vec<String>,
    pub empty_values: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretLeakFinding {
    pub file: String,
    pub line_no: usize,
    pub rule: String,
    pub masked_snippet: String,
}

pub fn parse_env_text(content: &str) -> Vec<EnvEntry> {
    let mut entries = Vec::new();
    for (idx, raw) in content.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cleaned = trimmed.strip_prefix("export ").unwrap_or(trimmed);
        if let Some((k, v)) = cleaned.split_once('=') {
            let key = k.trim().to_string();
            let val = v
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string();
            let up = key.to_ascii_uppercase();
            let is_sensitive = up.contains("SECRET")
                || up.contains("KEY")
                || up.contains("TOKEN")
                || up.contains("PASSWORD")
                || up.contains("PASS")
                || up.contains("PRIVATE")
                || up.contains("AUTH");
            entries.push(EnvEntry {
                key,
                value: val,
                line_no: idx + 1,
                is_sensitive,
            });
        }
    }
    entries
}

pub fn mask_secret_value(val: &str) -> String {
    let chars: Vec<char> = val.chars().collect();
    if chars.is_empty() {
        return "<empty>".into();
    }
    if chars.len() <= 6 {
        return "••••••".into();
    }
    let prefix: String = chars.iter().take(4).collect();
    let suffix: String = chars.iter().skip(chars.len() - 2).collect();
    format!("{prefix}••••••••{suffix}")
}

pub fn diff_env_against_example(env_entries: &[EnvEntry], example_entries: &[EnvEntry]) -> EnvDiffReport {
    let env_keys: HashSet<&str> = env_entries.iter().map(|e| e.key.as_str()).collect();
    let ex_keys: HashSet<&str> = example_entries.iter().map(|e| e.key.as_str()).collect();
    let missing_in_env = ex_keys
        .difference(&env_keys)
        .map(|s| (*s).to_string())
        .collect();
    let extra_in_env = env_keys
        .difference(&ex_keys)
        .map(|s| (*s).to_string())
        .collect();
    let empty_values = env_entries
        .iter()
        .filter(|e| e.value.trim().is_empty())
        .map(|e| e.key.clone())
        .collect();
    EnvDiffReport {
        missing_in_env,
        extra_in_env,
        empty_values,
    }
}

/// Scans source files under `root` for accidentally committed API keys, private keys, or live tokens.
pub fn scan_workspace_secret_leaks(root: &Path, max_files: usize) -> Vec<SecretLeakFinding> {
    let rules: Vec<(&str, Regex)> = [
        ("OpenAI API Key", r"sk-(?:proj-)?[A-Za-z0-9_-]{20,}"),
        ("Anthropic API Key", r"sk-ant-[A-Za-z0-9_-]{20,}"),
        ("AWS Access Key ID", r"AKIA[0-9A-Z]{16}"),
        ("GitHub Personal Token", r"(?:ghp_|github_pat_)[A-Za-z0-9_]{20,}"),
        ("Stripe Live Secret", r"sk_live_[A-Za-z0-9]{16,}"),
        ("Private Key Header", r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----"),
    ]
    .into_iter()
    .filter_map(|(name, pat)| Regex::new(pat).ok().map(|r| (name, r)))
    .collect();

    let mut findings = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut scanned = 0usize;

    while let Some(dir) = stack.pop() {
        if scanned >= max_files {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !matches!(name.as_str(), ".git" | "target" | "node_modules" | "dist" | "vendor") {
                    stack.push(p);
                }
                continue;
            }
            if scanned >= max_files {
                break;
            }
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(
                ext,
                "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "env" | "json" | "toml" | "yaml" | "yml" | "sh" | "ps1"
            ) && !name.starts_with(".env")
            {
                continue;
            }
            if entry.metadata().map(|m| m.len()).unwrap_or(0) > 256_000 {
                continue;
            }
            scanned += 1;
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            let rel = p.strip_prefix(root).unwrap_or(&p).display().to_string();
            for (ln_idx, line) in text.lines().enumerate() {
                for (rule_name, rx) in &rules {
                    if let Some(m) = rx.find(line) {
                        findings.push(SecretLeakFinding {
                            file: rel.clone(),
                            line_no: ln_idx + 1,
                            rule: (*rule_name).to_string(),
                            masked_snippet: mask_secret_value(m.as_str()),
                        });
                    }
                }
            }
        }
    }
    findings
}
