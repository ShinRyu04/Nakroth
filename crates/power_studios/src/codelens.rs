use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeLensEntry {
    pub symbol_name: String,
    pub kind: String,
    pub line_no: usize,
    pub cyclomatic_complexity: u32,
    pub rating: String,
    pub actions: Vec<String>,
}

/// Scans Rust, TypeScript/JS, Python, or Go source text and computes real cyclomatic complexity per function (Fase 72).
pub fn analyze_codelens_and_complexity(source: &str) -> Vec<CodeLensEntry> {
    let lines: Vec<&str> = source.lines().collect();
    let mut entries = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        let fn_name = extract_fn_name(trimmed);
        if let Some((name, is_test)) = fn_name {
            let start_line = i + 1;
            let mut brace_depth: i32 = 0;
            let mut started = false;
            let mut complexity: u32 = 1;
            let mut j = i;
            while j < lines.len() && j < i + 250 {
                let l = lines[j];
                complexity += count_branch_tokens(l);
                for ch in l.chars() {
                    if ch == '{' {
                        brace_depth += 1;
                        started = true;
                    } else if ch == '}' {
                        brace_depth -= 1;
                    }
                }
                if started && brace_depth <= 0 {
                    break;
                }
                if !started && j > i + 1 && !l.starts_with(' ') && !l.starts_with('\t') && !l.trim().is_empty() {
                    break;
                }
                j += 1;
            }
            let rating = match complexity {
                1..=5 => "Low",
                6..=10 => "Medium",
                11..=20 => "High",
                _ => "Critical",
            }
            .to_string();
            let mut actions = vec!["Explain".to_string(), "Refactor".to_string()];
            if is_test || (i > 0 && lines[i - 1].contains("#[test]")) {
                actions.insert(0, "▶ Run Test".to_string());
            }
            entries.push(CodeLensEntry {
                symbol_name: name,
                kind: "function".to_string(),
                line_no: start_line,
                cyclomatic_complexity: complexity,
                rating,
                actions,
            });
            i = j.max(i) + 1;
            continue;
        }
        i += 1;
    }
    entries
}

fn extract_fn_name(trimmed: &str) -> Option<(String, bool)> {
    if let Some(rest) = trimmed
        .strip_prefix("pub async fn ")
        .or_else(|| trimmed.strip_prefix("pub fn "))
        .or_else(|| trimmed.strip_prefix("async fn "))
        .or_else(|| trimmed.strip_prefix("fn "))
        .or_else(|| trimmed.strip_prefix("export async function "))
        .or_else(|| trimmed.strip_prefix("export function "))
        .or_else(|| trimmed.strip_prefix("function "))
        .or_else(|| trimmed.strip_prefix("def "))
        .or_else(|| trimmed.strip_prefix("func "))
    {
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            let is_test = name.starts_with("test_");
            return Some((name, is_test));
        }
    }
    None
}

fn count_branch_tokens(line: &str) -> u32 {
    let trimmed = line.trim();
    if trimmed.starts_with("//") || trimmed.starts_with('#') {
        return 0;
    }
    let mut n = 0u32;
    for kw in ["if ", "else if ", "match ", "for ", "while ", "catch ", "case ", "elif "] {
        if trimmed.contains(kw) {
            n += 1;
        }
    }
    n += line.matches("&&").count() as u32;
    n += line.matches("||").count() as u32;
    n
}
