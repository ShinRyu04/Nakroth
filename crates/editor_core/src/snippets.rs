use std::collections::HashMap;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnippetTabStop {
    pub index: u32,
    pub ranges: Vec<Range<usize>>,
    pub default_text: String,
}

#[derive(Debug, Clone)]
pub struct ExpandedSnippet {
    pub text: String,
    pub tab_stops: Vec<SnippetTabStop>,
    pub active_stop_idx: usize,
}

impl ExpandedSnippet {
    pub fn next_stop(&mut self) -> Option<&SnippetTabStop> {
        if self.tab_stops.is_empty() {
            return None;
        }
        self.active_stop_idx = (self.active_stop_idx + 1).min(self.tab_stops.len() - 1);
        self.tab_stops.get(self.active_stop_idx)
    }

    pub fn prev_stop(&mut self) -> Option<&SnippetTabStop> {
        if self.tab_stops.is_empty() {
            return None;
        }
        self.active_stop_idx = self.active_stop_idx.saturating_sub(1);
        self.tab_stops.get(self.active_stop_idx)
    }
}

/// Expands VS Code / LSP snippet templates (`$1`, `${1:name}`, `$TM_FILENAME`, `$CLIPBOARD`, etc.)
/// tracking mirrored tab-stops so multi-cursor editing updates all occurrences simultaneously.
pub fn expand_snippet(template: &str, vars: &HashMap<&str, String>) -> ExpandedSnippet {
    let mut out = String::new();
    let mut stops: HashMap<u32, (Vec<Range<usize>>, String)> = HashMap::new();
    let chars: Vec<char> = template.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() {
            if chars[i + 1] == '{' {
                if let Some(close) = chars[i + 2..].iter().position(|&c| c == '}') {
                    let inner: String = chars[i + 2..i + 2 + close].iter().collect();
                    if let Some((num_str, default_val)) = inner.split_once(':') {
                        if let Ok(idx) = num_str.parse::<u32>() {
                            let start = out.len();
                            out.push_str(default_val);
                            let end = out.len();
                            let entry = stops.entry(idx).or_insert_with(|| (Vec::new(), default_val.to_string()));
                            entry.0.push(start..end);
                            i += close + 3;
                            continue;
                        }
                    } else if let Some((num_str, choices)) = inner.split_once('|') {
                        if let Ok(idx) = num_str.parse::<u32>() {
                            let first_choice = choices.trim_end_matches('|').split(',').next().unwrap_or("");
                            let start = out.len();
                            out.push_str(first_choice);
                            let end = out.len();
                            let entry = stops.entry(idx).or_insert_with(|| (Vec::new(), first_choice.to_string()));
                            entry.0.push(start..end);
                            i += close + 3;
                            continue;
                        }
                    } else if let Some(val) = vars.get(inner.as_str()) {
                        out.push_str(val);
                        i += close + 3;
                        continue;
                    }
                }
            } else if chars[i + 1].is_ascii_digit() {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                let num_str: String = chars[i + 1..j].iter().collect();
                if let Ok(idx) = num_str.parse::<u32>() {
                    let pos = out.len();
                    let entry = stops.entry(idx).or_insert_with(|| (Vec::new(), String::new()));
                    entry.0.push(pos..pos);
                    i = j;
                    continue;
                }
            } else if chars[i + 1].is_ascii_uppercase() {
                let mut j = i + 1;
                while j < chars.len() && (chars[j].is_ascii_uppercase() || chars[j] == '_') {
                    j += 1;
                }
                let var_name: String = chars[i + 1..j].iter().collect();
                if let Some(val) = vars.get(var_name.as_str()) {
                    out.push_str(val);
                    i = j;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }

    // Order tab stops: 1, 2, 3, ..., then 0 at the end (VS Code spec)
    let mut ordered: Vec<SnippetTabStop> = stops
        .into_iter()
        .map(|(index, (ranges, default_text))| SnippetTabStop {
            index,
            ranges,
            default_text,
        })
        .collect();
    ordered.sort_by_key(|s| if s.index == 0 { u32::MAX } else { s.index });

    ExpandedSnippet {
        text: out,
        tab_stops: ordered,
        active_stop_idx: 0,
    }
}
