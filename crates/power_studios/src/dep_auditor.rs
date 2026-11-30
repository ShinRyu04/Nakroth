use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyRecord {
    pub name: String,
    pub version: String,
    pub ecosystem: String,
    pub source: String,
    pub license_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyAuditReport {
    pub total_packages: usize,
    pub duplicate_versions: Vec<(String, Vec<String>)>,
    pub copyleft_warnings: Vec<String>,
    pub packages: Vec<DependencyRecord>,
}

/// Parses `Cargo.lock`, `Cargo.toml`, and/or `package.json` under `root` to audit dependencies & licenses.
pub fn audit_workspace_dependencies(root: &Path) -> DependencyAuditReport {
    let mut packages = Vec::new();
    let workspace_license = read_cargo_toml_license(&root.join("Cargo.toml"));
    let mut crate_licenses: HashMap<String, String> = HashMap::new();
    if let Ok(rd) = std::fs::read_dir(root.join("crates")) {
        for ent in rd.flatten() {
            let toml = ent.path().join("Cargo.toml");
            if let Ok(raw) = std::fs::read_to_string(&toml) {
                let mut nm = String::new();
                let mut lic = String::new();
                for line in raw.lines() {
                    let t = line.trim();
                    if nm.is_empty() {
                        if let Some(v) = t.strip_prefix("name = ") {
                            nm = v.trim_matches('"').to_string();
                        }
                    }
                    if lic.is_empty() {
                        if let Some(v) = t.strip_prefix("license = ") {
                            lic = v.trim_matches('"').to_string();
                        } else if t.starts_with("license.workspace") {
                            if let Some(ref wl) = workspace_license {
                                lic = wl.clone();
                            }
                        }
                    }
                }
                if !nm.is_empty() && !lic.is_empty() {
                    crate_licenses.insert(nm, lic);
                }
            }
        }
    }
    let cargo_lock = root.join("Cargo.lock");
    if let Ok(raw) = std::fs::read_to_string(&cargo_lock) {
        for mut rec in parse_cargo_lock(&raw) {
            if let Some(lic) = crate_licenses.get(&rec.name) {
                rec.license_hint = lic.clone();
            } else if rec.source == "workspace" {
                if let Some(ref wl) = workspace_license {
                    rec.license_hint = wl.clone();
                }
            }
            packages.push(rec);
        }
    }
    let pkg_json = root.join("package.json");
    if let Ok(raw) = std::fs::read_to_string(&pkg_json) {
        for mut rec in parse_package_json(&raw) {
            let nm_pkg = root.join("node_modules").join(&rec.name).join("package.json");
            if let Ok(sub_raw) = std::fs::read_to_string(&nm_pkg) {
                if let Ok(sub_val) = serde_json::from_str::<serde_json::Value>(&sub_raw) {
                    if let Some(l) = sub_val.get("license").and_then(|v| v.as_str()) {
                        rec.license_hint = l.to_string();
                    }
                }
            }
            packages.push(rec);
        }
    }

    let mut versions_by_name: HashMap<String, Vec<String>> = HashMap::new();
    for p in &packages {
        let entry = versions_by_name.entry(p.name.clone()).or_default();
        if !entry.contains(&p.version) {
            entry.push(p.version.clone());
        }
    }
    let mut duplicate_versions: Vec<(String, Vec<String>)> = versions_by_name
        .into_iter()
        .filter(|(_, vs)| vs.len() > 1)
        .collect();
    duplicate_versions.sort_by(|a, b| a.0.cmp(&b.0));

    let copyleft_warnings: Vec<String> = packages
        .iter()
        .filter(|p| {
            let l = p.license_hint.to_ascii_uppercase();
            l.contains("GPL") || l.contains("AGPL")
        })
        .map(|p| format!("{} {} ({})", p.name, p.version, p.license_hint))
        .collect();

    DependencyAuditReport {
        total_packages: packages.len(),
        duplicate_versions,
        copyleft_warnings,
        packages,
    }
}

fn read_cargo_toml_license(path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    for line in raw.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("license = ") {
            let cleaned = v.trim_matches('"').trim();
            if !cleaned.is_empty() {
                return Some(cleaned.to_string());
            }
        }
    }
    None
}

pub fn parse_cargo_lock(raw: &str) -> Vec<DependencyRecord> {
    let mut out = Vec::new();
    let mut cur_name = String::new();
    let mut cur_ver = String::new();
    let mut cur_src = String::new();
    let flush = |out: &mut Vec<DependencyRecord>, n: &mut String, v: &mut String, s: &mut String| {
        if !n.is_empty() && !v.is_empty() {
            let is_ws = s.is_empty();
            out.push(DependencyRecord {
                name: std::mem::take(n),
                version: std::mem::take(v),
                ecosystem: "crates.io".into(),
                source: if is_ws { "workspace".into() } else { std::mem::take(s) },
                license_hint: if is_ws { "Workspace".into() } else { "Registry (crates.io)".into() },
            });
        }
        n.clear();
        v.clear();
        s.clear();
    };
    for line in raw.lines() {
        let t = line.trim();
        if t == "[[package]]" {
            flush(&mut out, &mut cur_name, &mut cur_ver, &mut cur_src);
        } else if let Some(v) = t.strip_prefix("name = ") {
            cur_name = v.trim_matches('"').to_string();
        } else if let Some(v) = t.strip_prefix("version = ") {
            cur_ver = v.trim_matches('"').to_string();
        } else if let Some(v) = t.strip_prefix("source = ") {
            cur_src = v.trim_matches('"').to_string();
        }
    }
    flush(&mut out, &mut cur_name, &mut cur_ver, &mut cur_src);
    out
}

pub fn parse_package_json(raw: &str) -> Vec<DependencyRecord> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let root_lic = val
        .get("license")
        .and_then(|v| v.as_str())
        .unwrap_or("See package.json")
        .to_string();
    let mut out = Vec::new();
    for section in ["dependencies", "devDependencies"] {
        if let Some(obj) = val.get(section).and_then(|v| v.as_object()) {
            for (k, v) in obj {
                out.push(DependencyRecord {
                    name: k.clone(),
                    version: v.as_str().unwrap_or("*").to_string(),
                    ecosystem: "npm".into(),
                    source: section.to_string(),
                    license_hint: root_lic.clone(),
                });
            }
        }
    }
    out
}

pub fn generate_third_party_notices(report: &DependencyAuditReport) -> String {
    let mut out = String::from(
        "THIRD-PARTY SOFTWARE NOTICES AND INFORMATION\n============================================\n\n",
    );
    for pkg in &report.packages {
        out.push_str(&format!(
            "- {} v{} [{}] ({})\n",
            pkg.name, pkg.version, pkg.ecosystem, pkg.license_hint
        ));
    }
    out
}
