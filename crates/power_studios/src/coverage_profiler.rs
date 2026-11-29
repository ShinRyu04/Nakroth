use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileCoverageReport {
    pub path: String,
    pub hit_lines: Vec<usize>,
    pub missed_lines: Vec<usize>,
    pub coverage_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlamegraphSpan {
    pub stack: String,
    pub leaf_fn: String,
    pub samples: u64,
    pub share_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchComparison {
    pub name: String,
    pub baseline_ns: f64,
    pub current_ns: f64,
    pub delta_pct: f64,
    pub regressed: bool,
}

/// Parses an LCOV (`lcov.info`) coverage report into per-file hit/miss line maps (Fase 80).
pub fn parse_lcov_report(raw: &str) -> Vec<FileCoverageReport> {
    let mut out = Vec::new();
    let mut cur_path = String::new();
    let mut hit = Vec::new();
    let mut missed = Vec::new();

    for line in raw.lines() {
        let t = line.trim();
        if let Some(p) = t.strip_prefix("SF:") {
            cur_path = p.trim().to_string();
            hit.clear();
            missed.clear();
        } else if let Some(da) = t.strip_prefix("DA:") {
            let mut parts = da.split(',');
            if let (Some(ln_s), Some(cnt_s)) = (parts.next(), parts.next()) {
                if let (Ok(ln), Ok(cnt)) = (ln_s.parse::<usize>(), cnt_s.parse::<u64>()) {
                    if cnt > 0 {
                        hit.push(ln);
                    } else {
                        missed.push(ln);
                    }
                }
            }
        } else if t == "end_of_record" && !cur_path.is_empty() {
            let total = hit.len() + missed.len();
            let pct = if total == 0 {
                100.0
            } else {
                (hit.len() as f64 / total as f64) * 100.0
            };
            out.push(FileCoverageReport {
                path: std::mem::take(&mut cur_path),
                hit_lines: std::mem::take(&mut hit),
                missed_lines: std::mem::take(&mut missed),
                coverage_pct: pct,
            });
        }
    }
    out
}

/// Parses Brendan Gregg `.folded` stack files into ranked flamegraph spans (Fase 81).
pub fn parse_folded_flamegraph(raw: &str, top_n: usize) -> Vec<FlamegraphSpan> {
    let mut rows: Vec<(String, u64)> = Vec::new();
    let mut total = 0u64;
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some((stack, count_s)) = t.rsplit_once(' ') {
            if let Ok(samples) = count_s.trim().parse::<u64>() {
                total = total.saturating_add(samples);
                rows.push((stack.to_string(), samples));
            }
        }
    }
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    let denom = total.max(1) as f64;
    rows.into_iter()
        .take(top_n)
        .map(|(stack, samples)| {
            let leaf_fn = stack.rsplit(';').next().unwrap_or(&stack).to_string();
            FlamegraphSpan {
                stack,
                leaf_fn,
                samples,
                share_pct: (samples as f64 / denom) * 100.0,
            }
        })
        .collect()
}

/// Compares baseline vs current benchmark nanosecond timings and flags >5% regressions (Fase 82).
pub fn compare_benchmarks(
    baseline: &HashMap<String, f64>,
    current: &HashMap<String, f64>,
    regression_threshold_pct: f64,
) -> Vec<BenchComparison> {
    let mut out = Vec::new();
    for (name, &cur_ns) in current {
        let base_ns = *baseline.get(name).unwrap_or(&cur_ns);
        let delta_pct = if base_ns > 0.0 {
            ((cur_ns - base_ns) / base_ns) * 100.0
        } else {
            0.0
        };
        out.push(BenchComparison {
            name: name.clone(),
            baseline_ns: base_ns,
            current_ns: cur_ns,
            delta_pct,
            regressed: delta_pct > regression_threshold_pct,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}
