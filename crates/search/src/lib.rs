pub mod ripgrep;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaletteMode {
    Files,
    Commands,
    FileSymbols,
    WorkspaceSymbols,
    GoToLine,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPaletteQuery {
    pub mode: PaletteMode,
    pub pattern: String,
    pub target_line: Option<usize>,
    pub target_col: Option<usize>,
}

/// Parses palette prefixes (`>`, `@`, `#`, `:`, `?`) and `file.rs:42:8` line/col suffixes.
pub fn parse_palette_query(raw: &str) -> ParsedPaletteQuery {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('>') {
        return ParsedPaletteQuery {
            mode: PaletteMode::Commands,
            pattern: rest.trim().to_string(),
            target_line: None,
            target_col: None,
        };
    }
    if let Some(rest) = trimmed.strip_prefix('@') {
        return ParsedPaletteQuery {
            mode: PaletteMode::FileSymbols,
            pattern: rest.trim().to_string(),
            target_line: None,
            target_col: None,
        };
    }
    if let Some(rest) = trimmed.strip_prefix('#') {
        return ParsedPaletteQuery {
            mode: PaletteMode::WorkspaceSymbols,
            pattern: rest.trim().to_string(),
            target_line: None,
            target_col: None,
        };
    }
    if let Some(rest) = trimmed.strip_prefix(':') {
        let line = rest.trim().parse::<usize>().ok();
        return ParsedPaletteQuery {
            mode: PaletteMode::GoToLine,
            pattern: rest.trim().to_string(),
            target_line: line,
            target_col: None,
        };
    }
    if trimmed.starts_with('?') {
        return ParsedPaletteQuery {
            mode: PaletteMode::Help,
            pattern: String::new(),
            target_line: None,
            target_col: None,
        };
    }

    // Parse `path:line[:col]`
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() >= 2 {
        if let Ok(line) = parts[1].parse::<usize>() {
            let col = parts.get(2).and_then(|c| c.parse::<usize>().ok());
            return ParsedPaletteQuery {
                mode: PaletteMode::Files,
                pattern: parts[0].to_string(),
                target_line: Some(line),
                target_col: col,
            };
        }
    }

    ParsedPaletteQuery {
        mode: PaletteMode::Files,
        pattern: trimmed.to_string(),
        target_line: None,
        target_col: None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzyMatch {
    pub index: usize,
    pub score: i32,
    pub matched_indices: Vec<usize>,
}

/// Fast subsequence fuzzy scorer with boundary, consecutive, and filename bonuses.
pub fn fuzzy_score(needle: &str, haystack: &str) -> Option<(i32, Vec<usize>)> {
    if needle.is_empty() {
        return Some((0, Vec::new()));
    }
    let n_chars: Vec<char> = needle.to_ascii_lowercase().chars().collect();
    let h_chars: Vec<char> = haystack.chars().collect();
    let mut ni = 0usize;
    let mut score = 0i32;
    let mut indices = Vec::with_capacity(n_chars.len());
    let mut last_match: Option<usize> = None;

    for (hi, &hc) in h_chars.iter().enumerate() {
        if ni < n_chars.len() && hc.to_ascii_lowercase() == n_chars[ni] {
            let mut bonus = 10;
            if hi == 0 || matches!(h_chars[hi - 1], '/' | '\\' | '_' | '-' | '.' | ' ') {
                bonus += 15;
            }
            if last_match == Some(hi.saturating_sub(1)) {
                bonus += 12;
            }
            if hc.is_uppercase() {
                bonus += 4;
            }
            score += bonus;
            indices.push(hi);
            last_match = Some(hi);
            ni += 1;
        }
    }
    if ni == n_chars.len() {
        score -= (h_chars.len() as i32) / 4;
        Some((score, indices))
    } else {
        None
    }
}

pub fn fuzzy_filter_paths(pattern: &str, paths: &[String], limit: usize) -> Vec<FuzzyMatch> {
    let mut results = Vec::new();
    for (idx, p) in paths.iter().enumerate() {
        if let Some((score, matched_indices)) = fuzzy_score(pattern, p) {
            results.push(FuzzyMatch {
                index: idx,
                score,
                matched_indices,
            });
        }
    }
    results.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.index.cmp(&b.index)));
    results.truncate(limit);
    results
}

pub fn collect_workspace_files(root: &std::path::Path, max_files: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .build();
    for entry in walker.flatten() {
        if entry.file_type().is_some_and(|ft| ft.is_file()) {
            out.push(entry.into_path());
            if out.len() >= max_files {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_file_line_col_and_command_prefixes() {
        let q = parse_palette_query("edvw:25:8");
        assert_eq!(q.mode, PaletteMode::Files);
        assert_eq!(q.pattern, "edvw");
        assert_eq!(q.target_line, Some(25));
        assert_eq!(q.target_col, Some(8));

        let cmd = parse_palette_query("> Switch Theme");
        assert_eq!(cmd.mode, PaletteMode::Commands);
        assert_eq!(cmd.pattern, "Switch Theme");
    }

    #[test]
    fn fuzzy_matches_editor_view_with_highlight_indices() {
        let paths = vec![
            "crates/workspace/src/lib.rs".to_string(),
            "crates/editor_view/src/editor_view.rs".to_string(),
            "crates/theme_core/src/lib.rs".to_string(),
        ];
        let matches = fuzzy_filter_paths("edvw", &paths, 10);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].index, 1);
        assert_eq!(matches[0].matched_indices.len(), 4);
    }

    #[test]
    fn global_ripgrep_search_and_atomic_replace_with_undo() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("nakroth-rg-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        let f1 = dir.join("alpha.rs");
        let f2 = dir.join("bin.dat");
        std::fs::write(&f1, "pub enum WorkspaceMode { Editor }\n// WorkspaceMode test\n").unwrap();
        std::fs::write(&f2, [0u8, 1, 2, 0, b'W']).unwrap(); // binary skipped

        let q = ripgrep::GlobalSearchQuery {
            pattern: "WorkspaceMode".to_string(),
            include_globs: vec!["*.rs".to_string()],
            ..Default::default()
        };
        let report = ripgrep::run_global_search(&dir, &q, None).unwrap();
        assert_eq!(report.files.len(), 1);
        assert_eq!(report.total_matches, 2);

        let (count, snaps) = ripgrep::replace_across_files(&q, "NakrothMode", &[f1.clone()]).unwrap();
        assert_eq!(count, 2);
        assert!(std::fs::read_to_string(&f1).unwrap().contains("NakrothMode"));

        ripgrep::undo_project_replace(&snaps).unwrap();
        assert!(std::fs::read_to_string(&f1).unwrap().contains("WorkspaceMode"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
