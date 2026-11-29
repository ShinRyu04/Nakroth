use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BisectSession {
    pub good_rev: String,
    pub bad_rev: String,
    pub remaining_commits: usize,
    pub estimated_steps: usize,
    pub current_commit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarEntrySummary {
    pub method: String,
    pub url: String,
    pub status: u16,
    pub time_ms: f64,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskHygieneItem {
    pub path: String,
    pub size_mb: f64,
    pub category: String,
    pub cleanable: bool,
}

/// Estimates remaining Git Bisect binary search steps `ceil(log2(N))` (Fase 101).
pub fn plan_git_bisect(good_rev: &str, bad_rev: &str, commit_count: usize) -> BisectSession {
    let steps = if commit_count <= 1 {
        0
    } else {
        (commit_count as f64).log2().ceil() as usize
    };
    BisectSession {
        good_rev: good_rev.to_string(),
        bad_rev: bad_rev.to_string(),
        remaining_commits: commit_count,
        estimated_steps: steps,
        current_commit: bad_rev.to_string(),
    }
}

/// Structural Search & Replace (SSR) with `$IDENT` / `$A` / `$B` metavariables (Fase 102).
pub fn structural_search_replace(source: &str, pattern: &str, replacement: &str) -> Result<(String, usize), String> {
    let meta_rx = Regex::new(r"\$([A-Z][A-Z0-9_]*)").map_err(|e| e.to_string())?;
    let mut regex_pat = String::new();
    let mut last = 0usize;
    let mut names = Vec::new();
    for cap in meta_rx.captures_iter(pattern) {
        let m = cap.get(0).unwrap();
        regex_pat.push_str(&regex::escape(&pattern[last..m.start()]));
        let var_name = cap.get(1).unwrap().as_str().to_string();
        names.push(var_name.clone());
        regex_pat.push_str(&format!(r"(?P<{var_name}>[^,;\)\(\n]+)"));
        last = m.end();
    }
    regex_pat.push_str(&regex::escape(&pattern[last..]));

    let compiled = Regex::new(&regex_pat).map_err(|e| e.to_string())?;
    let count = compiled.find_iter(source).count();
    let mut rep = replacement.to_string();
    for n in &names {
        rep = rep.replace(&format!("${n}"), &format!("${{{n}}}"));
    }
    let out = compiled.replace_all(source, rep.as_str()).into_owned();
    Ok((out, count))
}

/// Parses a `.har` (HTTP Archive JSON) file into waterfall entries (Fase 105).
pub fn parse_har_waterfall(raw_json: &str) -> Result<Vec<HarEntrySummary>, String> {
    let val: Value = serde_json::from_str(raw_json).map_err(|e| e.to_string())?;
    let entries = val
        .get("log")
        .and_then(|l| l.get("entries"))
        .and_then(|e| e.as_array())
        .ok_or_else(|| "Missing `log.entries` array in HAR file".to_string())?;
    let mut out = Vec::new();
    for e in entries.iter().take(200) {
        let method = e
            .pointer("/request/method")
            .and_then(|v| v.as_str())
            .unwrap_or("GET")
            .to_string();
        let url = e
            .pointer("/request/url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let status = e
            .pointer("/response/status")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u16;
        let time_ms = e.get("time").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let size_bytes = e
            .pointer("/response/bodySize")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        out.push(HarEntrySummary {
            method,
            url,
            status,
            time_ms,
            size_bytes,
        });
    }
    Ok(out)
}

/// Inspects a `.pcap` binary magic header & counts packet records (Fase 105).
pub fn inspect_pcap_header(bytes: &[u8]) -> Result<(String, usize), String> {
    if bytes.len() < 24 {
        return Err("File too short for PCAP header".into());
    }
    let le = match &bytes[0..4] {
        [0xD4, 0xC3, 0xB2, 0xA1] => true,
        [0xA1, 0xB2, 0xC3, 0xD4] => false,
        [0x0A, 0x0D, 0x0D, 0x0A] => return Ok(("PCAPNG".into(), 1)),
        _ => return Err("Unrecognized PCAP magic bytes".into()),
    };
    let mut pos = 24usize;
    let mut pkt_count = 0usize;
    while pos + 16 <= bytes.len() {
        let incl_len = if le {
            u32::from_le_bytes([bytes[pos + 8], bytes[pos + 9], bytes[pos + 10], bytes[pos + 11]])
        } else {
            u32::from_be_bytes([bytes[pos + 8], bytes[pos + 9], bytes[pos + 10], bytes[pos + 11]])
        } as usize;
        pos = pos.saturating_add(16).saturating_add(incl_len);
        pkt_count += 1;
        if pkt_count > 100_000 {
            break;
        }
    }
    Ok(("Libpcap 2.4".into(), pkt_count))
}

/// Evaluates a standard 5-field cron expression (`min hour dom month dow`) against `(min, hour, dom, month, dow)` (Fase 106).
pub fn cron_matches(expr: &str, min: u32, hour: u32, dom: u32, month: u32, dow: u32) -> bool {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return false;
    }
    field_matches(fields[0], min)
        && field_matches(fields[1], hour)
        && field_matches(fields[2], dom)
        && field_matches(fields[3], month)
        && field_matches(fields[4], dow)
}

fn field_matches(pat: &str, val: u32) -> bool {
    if pat == "*" {
        return true;
    }
    for part in pat.split(',') {
        if let Some(step_s) = part.strip_prefix("*/") {
            if let Ok(step) = step_s.parse::<u32>() {
                if step > 0 && val % step == 0 {
                    return true;
                }
            }
        } else if let Some((a, b)) = part.split_once('-') {
            if let (Ok(lo), Ok(hi)) = (a.parse::<u32>(), b.parse::<u32>()) {
                if val >= lo && val <= hi {
                    return true;
                }
            }
        } else if let Ok(exact) = part.parse::<u32>() {
            if val == exact {
                return true;
            }
        }
    }
    false
}

/// Scans top-level workspace folders (`target`, `node_modules`, `dist`, `.git`) for Disk Hygiene (Fase 108).
pub fn analyze_workspace_disk_hygiene(root: &Path) -> Vec<DiskHygieneItem> {
    let candidates = [
        ("target", "Rust Build Cache", true),
        ("node_modules", "Node Dependencies", true),
        ("dist", "Distribution Bundles", true),
        (".git", "Git Object Store", false),
    ];
    let mut out = Vec::new();
    for (dir_name, cat, cleanable) in candidates {
        let p = root.join(dir_name);
        if p.is_dir() {
            let bytes = shallow_dir_bytes(&p, 2500);
            out.push(DiskHygieneItem {
                path: p.display().to_string(),
                size_mb: bytes as f64 / (1024.0 * 1024.0),
                category: cat.to_string(),
                cleanable,
            });
        }
    }
    out
}

fn shallow_dir_bytes(root: &Path, max_entries: usize) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];
    let mut seen = 0usize;
    while let Some(d) = stack.pop() {
        if seen >= max_entries {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            seen += 1;
            if let Ok(m) = e.metadata() {
                if m.is_file() {
                    total = total.saturating_add(m.len());
                } else if m.is_dir() && seen < max_entries {
                    stack.push(e.path());
                }
            }
        }
    }
    total
}

/// Computes a safe topological migration order (leaves first) from `(crate, depends_on)` edges (Fase 109).
pub fn topological_migration_order(nodes: &[String], edges: &[(String, String)]) -> Vec<String> {
    let mut in_deg: HashMap<String, usize> = nodes.iter().map(|n| (n.clone(), 0)).collect();
    let mut dependents: HashMap<String, Vec<String>> = HashMap::new();
    for (pkg, dep) in edges {
        if in_deg.contains_key(pkg) && in_deg.contains_key(dep) && pkg != dep {
            *in_deg.entry(pkg.clone()).or_insert(0) += 1;
            dependents.entry(dep.clone()).or_default().push(pkg.clone());
        }
    }
    let mut q: VecDeque<String> = in_deg
        .iter()
        .filter(|(_, &d)| d == 0)
        .map(|(k, _)| k.clone())
        .collect();
    let mut order = Vec::new();
    while let Some(n) = q.pop_front() {
        order.push(n.clone());
        if let Some(deps) = dependents.get(&n) {
            for d in deps {
                if let Some(deg) = in_deg.get_mut(d) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        q.push_back(d.clone());
                    }
                }
            }
        }
    }
    order
}
