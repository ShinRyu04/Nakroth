use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SastSeverity {
    Critical,
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SastFinding {
    pub rule_id: String,
    pub title: String,
    pub severity: SastSeverity,
    pub cwe: String,
    pub file: String,
    pub line_no: usize,
    pub snippet: String,
    pub remediation: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Cvss31Input {
    pub av: f64, // N=0.85, A=0.62, L=0.55, P=0.20
    pub ac: f64, // L=0.77, H=0.44
    pub pr: f64, // N=0.85, L=0.62, H=0.27
    pub ui: f64, // N=0.85, R=0.62
    pub scope_changed: bool,
    pub c: f64,  // H=0.56, L=0.22, N=0.0
    pub i: f64,
    pub a: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cvss31Score {
    pub base_score: f64,
    pub rating: String,
}

/// Computes an official CVSS v3.1 Base Score (0.0–10.0) and severity rating (Fase 74).
pub fn calculate_cvss_31(inp: Cvss31Input) -> Cvss31Score {
    let iss = 1.0 - ((1.0 - inp.c) * (1.0 - inp.i) * (1.0 - inp.a));
    if iss <= 0.0 {
        return Cvss31Score {
            base_score: 0.0,
            rating: "None".into(),
        };
    }
    let impact = if inp.scope_changed {
        7.52 * (iss - 0.029) - 3.25 * (iss - 0.02).powf(15.0)
    } else {
        6.42 * iss
    };
    let exploitability = 8.22 * inp.av * inp.ac * inp.pr * inp.ui;
    let raw = if inp.scope_changed {
        (1.08 * (impact + exploitability)).min(10.0)
    } else {
        (impact + exploitability).min(10.0)
    };
    let score = (raw * 10.0).ceil() / 10.0;
    let rating = match score {
        s if s >= 9.0 => "Critical",
        s if s >= 7.0 => "High",
        s if s >= 4.0 => "Medium",
        s if s > 0.0 => "Low",
        _ => "None",
    }
    .to_string();
    Cvss31Score {
        base_score: score,
        rating,
    }
}

/// Runs multi-language SAST static vulnerability checks across a workspace directory (Fase 74).
pub fn scan_workspace_sast(root: &Path, max_files: usize) -> Vec<SastFinding> {
    let rules: Vec<(&str, &str, SastSeverity, &str, &str, Regex)> = [
        (
            "SAST-SQLI-01",
            "Potential SQL Injection via string interpolation",
            SastSeverity::High,
            "CWE-89",
            "Use parameterized queries / bound placeholders instead of formatting SQL strings.",
            r#"(?:SELECT|INSERT|UPDATE|DELETE)\s+.{0,60}(?:\{\}|\$\{|\+\s*[a-zA-Z_])"#,
        ),
        (
            "SAST-XSS-01",
            "Unsafe DOM HTML injection sink",
            SastSeverity::High,
            "CWE-79",
            "Sanitize untrusted HTML with DOMPurify or use safe textContent bindings.",
            r"(?:dangerouslySetInnerHTML|\.innerHTML\s*=|document\.write\()",
        ),
        (
            "SAST-CMDI-01",
            "Dynamic eval / shell execution sink",
            SastSeverity::Critical,
            "CWE-78",
            "Avoid eval()/shell strings with user input; pass explicit argv arrays.",
            r"(?:\beval\(|child_process\.exec\(|os\.system\()",
        ),
        (
            "SAST-CRYPTO-01",
            "Weak cryptographic hash (MD5/SHA1)",
            SastSeverity::Medium,
            "CWE-328",
            "Upgrade to SHA-256, BLAKE3, or Argon2id for passwords.",
            r"\b(?:md5::compute|hashlib\.md5|createHash\(['\x22](?:md5|sha1)['\x22]\))",
        ),
        (
            "SAST-CORS-01",
            "Wildcard CORS Access-Control-Allow-Origin",
            SastSeverity::Medium,
            "CWE-942",
            "Restrict allowed origins to an explicit allowlist when credentials are enabled.",
            r"Access-Control-Allow-Origin['\x22]?\s*[:,]\s*['\x22]\*['\x22]",
        ),
        (
            "SAST-RUST-UNSAFE",
            "Rust `unsafe` block requiring manual memory-safety review",
            SastSeverity::Low,
            "CWE-119",
            "Document SAFETY invariants and keep unsafe surface minimal.",
            r"\bunsafe\s*\{",
        ),
    ]
    .into_iter()
    .filter_map(|(id, title, sev, cwe, rem, pat)| {
        Regex::new(pat)
            .ok()
            .map(|rx| (id, title, sev, cwe, rem, rx))
    })
    .collect();

    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut scanned = 0usize;

    while let Some(dir) = stack.pop() {
        if scanned >= max_files || out.len() >= 120 {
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
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(ext, "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "php") {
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
            for (ln, line) in text.lines().enumerate() {
                for (id, title, sev, cwe, rem, rx) in &rules {
                    if rx.is_match(line) {
                        out.push(SastFinding {
                            rule_id: (*id).to_string(),
                            title: (*title).to_string(),
                            severity: *sev,
                            cwe: (*cwe).to_string(),
                            file: rel.clone(),
                            line_no: ln + 1,
                            snippet: line.trim().chars().take(100).collect(),
                            remediation: (*rem).to_string(),
                        });
                        if out.len() >= 120 {
                            return out;
                        }
                    }
                }
            }
        }
    }
    out
}
