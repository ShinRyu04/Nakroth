use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FluxBlock {
    Heading {
        level: u8,
        text: String,
        source_line: usize,
    },
    Paragraph {
        text: String,
        source_line: usize,
    },
    CodeFence {
        language: String,
        code: String,
        source_line: usize,
    },
    EmbeddedFlowchart {
        mermaid_source: String,
        source_line: usize,
    },
    Alert {
        kind: AlertKind,
        body: String,
        source_line: usize,
    },
    TaskItem {
        checked: bool,
        text: String,
        source_line: usize,
    },
    MultiColumn {
        columns: Vec<String>,
        source_line: usize,
    },
    LanguageSection {
        lang_code: String,
        body: String,
        source_line: usize,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
        source_line: usize,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FluxDocument {
    pub blocks: Vec<FluxBlock>,
    pub available_languages: Vec<String>,
}

/// Parses both `.flux` rich documents (columns, `[lang:id]`, embedded flowcharts)
/// and standard GitHub Flavored Markdown (`.md`).
pub fn parse_fluxdoc(source: &str) -> FluxDocument {
    let mut blocks = Vec::new();
    let mut langs = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Multi-language section `[lang:id]`
        if let Some(rest) = trimmed.strip_prefix("[lang:") {
            if let Some(code) = rest.strip_suffix(']') {
                let lang_code = code.trim().to_string();
                if !langs.contains(&lang_code) {
                    langs.push(lang_code.clone());
                }
                let start = i;
                i += 1;
                let mut body = Vec::new();
                while i < lines.len() && !lines[i].trim().starts_with("[lang:") {
                    body.push(lines[i]);
                    i += 1;
                }
                blocks.push(FluxBlock::LanguageSection {
                    lang_code,
                    body: body.join("\n").trim().to_string(),
                    source_line: start + 1,
                });
                continue;
            }
        }

        // Single-line Flux multi-column block: `::: col1 | col2 | col3`
        if let Some(rest) = trimmed.strip_prefix(":::") {
            let cols: Vec<String> = rest
                .split('|')
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect();
            if cols.len() >= 2 {
                blocks.push(FluxBlock::MultiColumn {
                    columns: cols,
                    source_line: i + 1,
                });
                i += 1;
                continue;
            }
        }

        // Fenced code block or embedded Mermaid flowchart
        if let Some(lang_tag) = trimmed.strip_prefix("```") {
            let lang = lang_tag.trim().to_string();
            let start = i;
            i += 1;
            let mut code = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            let content = code.join("\n");
            if lang.eq_ignore_ascii_case("mermaid") || lang.eq_ignore_ascii_case("flow") {
                blocks.push(FluxBlock::EmbeddedFlowchart {
                    mermaid_source: content,
                    source_line: start + 1,
                });
            } else {
                blocks.push(FluxBlock::CodeFence {
                    language: lang,
                    code: content,
                    source_line: start + 1,
                });
            }
            continue;
        }

        // GitHub Alert `> [!IMPORTANT]`
        if let Some(rest) = trimmed.strip_prefix("> [!") {
            let kind = if rest.starts_with("NOTE]") {
                Some(AlertKind::Note)
            } else if rest.starts_with("TIP]") {
                Some(AlertKind::Tip)
            } else if rest.starts_with("IMPORTANT]") {
                Some(AlertKind::Important)
            } else if rest.starts_with("WARNING]") {
                Some(AlertKind::Warning)
            } else if rest.starts_with("CAUTION]") {
                Some(AlertKind::Caution)
            } else {
                None
            };
            if let Some(alert_kind) = kind {
                let start = i;
                i += 1;
                let mut body = Vec::new();
                while i < lines.len() && lines[i].trim_start().starts_with('>') {
                    body.push(lines[i].trim_start().trim_start_matches('>').trim());
                    i += 1;
                }
                blocks.push(FluxBlock::Alert {
                    kind: alert_kind,
                    body: body.join("\n"),
                    source_line: start + 1,
                });
                continue;
            }
        }

        // Headings `#`..`######`
        if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|&c| c == '#').count().min(6) as u8;
            let text = trimmed[level as usize..].trim().to_string();
            blocks.push(FluxBlock::Heading {
                level,
                text,
                source_line: i + 1,
            });
            i += 1;
            continue;
        }

        // Task list item `- [x]` / `- [ ]`
        if let Some(rest) = trimmed.strip_prefix("- [x] ").or_else(|| trimmed.strip_prefix("- [X] ")) {
            blocks.push(FluxBlock::TaskItem {
                checked: true,
                text: rest.to_string(),
                source_line: i + 1,
            });
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            blocks.push(FluxBlock::TaskItem {
                checked: false,
                text: rest.to_string(),
                source_line: i + 1,
            });
            i += 1;
            continue;
        }

        // GFM Table
        if trimmed.starts_with('|') && i + 1 < lines.len() && lines[i + 1].trim().starts_with('|') && lines[i + 1].contains("---") {
            let start = i;
            let split_row = |r: &str| -> Vec<String> {
                r.trim()
                    .trim_matches('|')
                    .split('|')
                    .map(|c| c.trim().to_string())
                    .collect()
            };
            let headers = split_row(lines[i]);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('|') {
                rows.push(split_row(lines[i]));
                i += 1;
            }
            blocks.push(FluxBlock::Table {
                headers,
                rows,
                source_line: start + 1,
            });
            continue;
        }

        blocks.push(FluxBlock::Paragraph {
            text: trimmed.to_string(),
            source_line: i + 1,
        });
        i += 1;
    }

    FluxDocument {
        blocks,
        available_languages: langs,
    }
}
