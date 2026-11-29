use anyhow::Result;
use ignore::WalkBuilder;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

const MAX_SEARCH_FILE_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalSearchQuery {
    pub pattern: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub include_ignored: bool,
    pub include_globs: Vec<String>,
    pub exclude_globs: Vec<String>,
}

impl Default for GlobalSearchQuery {
    fn default() -> Self {
        Self {
            pattern: String::new(),
            case_sensitive: false,
            whole_word: false,
            use_regex: false,
            include_ignored: false,
            include_globs: Vec::new(),
            exclude_globs: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchLineMatch {
    pub line_number: usize,
    pub column: usize,
    pub match_len: usize,
    pub line_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchFileResult {
    pub path: PathBuf,
    pub matches: Vec<SearchLineMatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalSearchReport {
    pub files: Vec<SearchFileResult>,
    pub total_matches: usize,
    pub elapsed_ms: u128,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplaceUndoSnapshot {
    pub path: PathBuf,
    pub original_bytes: Vec<u8>,
}

pub fn run_global_search(
    root: &Path,
    query: &GlobalSearchQuery,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<GlobalSearchReport> {
    let t0 = Instant::now();
    if query.pattern.is_empty() {
        return Ok(GlobalSearchReport {
            files: Vec::new(),
            total_matches: 0,
            elapsed_ms: 0,
            cancelled: false,
        });
    }

    let mut pat = if query.use_regex {
        query.pattern.clone()
    } else {
        regex::escape(&query.pattern)
    };
    if query.whole_word {
        pat = format!(r"\b(?:{pat})\b");
    }
    let re = RegexBuilder::new(&pat)
        .case_insensitive(!query.case_sensitive)
        .build()?;

    let walker = WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(!query.include_ignored)
        .build();

    let mut files = Vec::new();
    let mut total_matches = 0usize;
    let mut cancelled = false;

    for entry in walker.flatten() {
        if let Some(flag) = &cancel {
            if flag.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
        }
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let path = entry.into_path();
        if !matches_globs(&path, &query.include_globs, &query.exclude_globs) {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_SEARCH_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        // Skip binary files (NUL byte in first 8KB)
        let probe = &bytes[..bytes.len().min(8192)];
        if probe.contains(&0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let mut line_matches = Vec::new();
        for (idx, line) in text.lines().enumerate() {
            for m in re.find_iter(line) {
                line_matches.push(SearchLineMatch {
                    line_number: idx + 1,
                    column: m.start() + 1,
                    match_len: m.end() - m.start(),
                    line_text: line.to_string(),
                });
            }
        }
        if !line_matches.is_empty() {
            total_matches += line_matches.len();
            files.push(SearchFileResult {
                path,
                matches: line_matches,
            });
        }
    }

    Ok(GlobalSearchReport {
        files,
        total_matches,
        elapsed_ms: t0.elapsed().as_millis(),
        cancelled,
    })
}

/// Atomically replaces matches across `target_files`, returning undo snapshots.
pub fn replace_across_files(
    query: &GlobalSearchQuery,
    replacement: &str,
    target_files: &[PathBuf],
) -> Result<(usize, Vec<ReplaceUndoSnapshot>)> {
    let mut pat = if query.use_regex {
        query.pattern.clone()
    } else {
        regex::escape(&query.pattern)
    };
    if query.whole_word {
        pat = format!(r"\b(?:{pat})\b");
    }
    let re = RegexBuilder::new(&pat)
        .case_insensitive(!query.case_sensitive)
        .build()?;

    let mut replaced_count = 0usize;
    let mut snapshots = Vec::new();

    for path in target_files {
        let orig = fs::read(path)?;
        let text = String::from_utf8_lossy(&orig);
        let count = re.find_iter(&text).count();
        if count == 0 {
            continue;
        }
        let updated = re.replace_all(&text, replacement).into_owned();
        snapshots.push(ReplaceUndoSnapshot {
            path: path.clone(),
            original_bytes: orig,
        });
        let tmp = path.with_extension("nakroth_tmp");
        fs::write(&tmp, updated.as_bytes())?;
        fs::rename(&tmp, path)?;
        replaced_count += count;
    }
    Ok((replaced_count, snapshots))
}

pub fn undo_project_replace(snapshots: &[ReplaceUndoSnapshot]) -> Result<()> {
    for snap in snapshots {
        fs::write(&snap.path, &snap.original_bytes)?;
    }
    Ok(())
}

fn matches_globs(path: &Path, includes: &[String], excludes: &[String]) -> bool {
    let s = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    for ex in excludes {
        let needle = ex.trim().trim_matches('*').to_ascii_lowercase();
        if !needle.is_empty() && s.contains(&needle) {
            return false;
        }
    }
    if includes.is_empty() {
        return true;
    }
    includes.iter().any(|inc| {
        let needle = inc.trim().trim_matches('*').to_ascii_lowercase();
        needle.is_empty() || s.contains(&needle)
    })
}
