pub mod inline_completion;
pub mod intelligence;
pub mod lsp;

use gpui::Rgba;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::path::Path;
use theme_core::SyntaxTheme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LanguageId {
    Rust,
    TypeScript,
    Tsx,
    JavaScript,
    Jsx,
    Python,
    Go,
    C,
    Cpp,
    CSharp,
    Java,
    Kotlin,
    Zig,
    Lua,
    Html,
    Css,
    Json,
    Yaml,
    Toml,
    Sql,
    Bash,
    PowerShell,
    Markdown,
    Flux,
    PlainText,
}

impl LanguageId {
    pub fn from_path(path: &Path) -> Self {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        Self::from_ext(&ext)
    }

    pub fn from_ext(ext: &str) -> Self {
        match ext.trim().to_ascii_lowercase().as_str() {
            "rs" | "rust" => Self::Rust,
            "ts" | "mts" | "cts" | "typescript" => Self::TypeScript,
            "tsx" => Self::Tsx,
            "js" | "mjs" | "cjs" | "javascript" => Self::JavaScript,
            "jsx" => Self::Jsx,
            "py" | "pyi" | "python" => Self::Python,
            "go" | "golang" => Self::Go,
            "c" | "h" => Self::C,
            "cpp" | "cc" | "cxx" | "hpp" | "c++" => Self::Cpp,
            "cs" | "csharp" => Self::CSharp,
            "java" => Self::Java,
            "kt" | "kts" | "kotlin" => Self::Kotlin,
            "zig" => Self::Zig,
            "lua" => Self::Lua,
            "html" | "htm" | "vue" | "svelte" => Self::Html,
            "css" | "scss" | "sass" => Self::Css,
            "json" | "jsonc" => Self::Json,
            "yml" | "yaml" => Self::Yaml,
            "toml" => Self::Toml,
            "sql" => Self::Sql,
            "sh" | "bash" | "zsh" => Self::Bash,
            "ps1" | "psm1" | "powershell" => Self::PowerShell,
            "md" | "markdown" => Self::Markdown,
            "flux" => Self::Flux,
            _ => Self::PlainText,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::TypeScript => "TypeScript",
            Self::Tsx => "TSX",
            Self::JavaScript => "JavaScript",
            Self::Jsx => "JSX",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::CSharp => "C#",
            Self::Java => "Java",
            Self::Kotlin => "Kotlin",
            Self::Zig => "Zig",
            Self::Lua => "Lua",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Json => "JSON",
            Self::Yaml => "YAML",
            Self::Toml => "TOML",
            Self::Sql => "SQL",
            Self::Bash => "Shell",
            Self::PowerShell => "PowerShell",
            Self::Markdown => "Markdown",
            Self::Flux => "FluxDoc",
            Self::PlainText => "Plain Text",
        }
    }

    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &[
                "fn", "pub", "let", "mut", "struct", "enum", "impl", "trait", "for", "while",
                "loop", "if", "else", "match", "return", "async", "await", "use", "mod", "crate",
                "where", "const", "static", "type", "unsafe", "move", "ref", "in", "as", "break",
                "continue", "self", "Self", "super",
            ],
            Self::TypeScript | Self::Tsx | Self::JavaScript | Self::Jsx => &[
                "function", "const", "let", "var", "class", "interface", "type", "enum", "export",
                "import", "from", "return", "async", "await", "if", "else", "switch", "case",
                "for", "while", "try", "catch", "finally", "new", "this", "extends", "implements",
                "public", "private", "protected", "readonly",
            ],
            Self::Python => &[
                "def", "class", "return", "if", "elif", "else", "for", "while", "in", "import",
                "from", "as", "async", "await", "with", "try", "except", "finally", "raise",
                "yield", "lambda", "pass", "break", "continue", "and", "or", "not", "is", "None",
                "True", "False",
            ],
            Self::Go => &[
                "func", "package", "import", "type", "struct", "interface", "var", "const", "if",
                "else", "for", "range", "switch", "case", "return", "go", "defer", "select",
                "chan", "map",
            ],
            Self::Sql => &[
                "SELECT", "FROM", "WHERE", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE",
                "CREATE", "TABLE", "INDEX", "JOIN", "LEFT", "INNER", "ON", "GROUP", "BY", "ORDER",
                "LIMIT", "PRAGMA", "AND", "OR", "NOT", "NULL", "PRIMARY", "KEY",
            ],
            Self::C | Self::Cpp | Self::CSharp | Self::Java | Self::Kotlin | Self::Zig | Self::Lua => &[
                "fn", "func", "function", "struct", "class", "enum", "if", "else", "for", "while",
                "return", "const", "var", "let", "public", "private", "static", "void", "int",
                "pub", "comptime", "local", "end", "then", "do",
            ],
            Self::Bash | Self::PowerShell => &[
                "if", "then", "else", "fi", "for", "in", "do", "done", "function", "return",
                "export", "local", "param", "foreach", "while",
            ],
            _ => &[],
        }
    }

    pub fn line_comment_marker(self) -> Option<&'static str> {
        match self {
            Self::Python | Self::Yaml | Self::Toml | Self::Bash | Self::PowerShell => Some("#"),
            Self::Sql | Self::Lua => Some("--"),
            Self::Json | Self::PlainText | Self::Markdown | Self::Flux | Self::Html => None,
            _ => Some("//"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptureKind {
    Keyword,
    Function,
    TypeName,
    String,
    Number,
    Variable,
    Property,
    Operator,
    MacroName,
    Comment,
    Punctuation,
    Tag,
    Attribute,
    Lifetime,
}

impl CaptureKind {
    pub fn color(self, syntax: &SyntaxTheme) -> Rgba {
        match self {
            Self::Keyword => syntax.keyword,
            Self::Function => syntax.function,
            Self::TypeName => syntax.type_name,
            Self::String => syntax.string,
            Self::Number => syntax.number,
            Self::Variable => syntax.variable,
            Self::Property => syntax.property,
            Self::Operator => syntax.operator,
            Self::MacroName => syntax.macro_name,
            Self::Comment => syntax.comment,
            Self::Punctuation => syntax.punctuation,
            Self::Tag => syntax.tag,
            Self::Attribute => syntax.attribute,
            Self::Lifetime => syntax.lifetime,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub byte_range: Range<usize>,
    pub capture: CaptureKind,
    pub language: LanguageId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AstFoldRange {
    pub start_row: usize,
    pub end_row: usize,
}

pub fn highlight_line(line: &str, lang: LanguageId) -> Vec<HighlightSpan> {
    let mut spans = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    // Markdown heading fast path
    if matches!(lang, LanguageId::Markdown | LanguageId::Flux) && line.trim_start().starts_with('#') {
        spans.push(HighlightSpan {
            byte_range: 0..len,
            capture: CaptureKind::Keyword,
            language: lang,
        });
        return spans;
    }

    while i < len {
        // Line comment
        if let Some(cm) = lang.line_comment_marker() {
            if line[i..].starts_with(cm) {
                spans.push(HighlightSpan {
                    byte_range: i..len,
                    capture: CaptureKind::Comment,
                    language: lang,
                });
                break;
            }
        }

        let ch = line[i..].chars().next().unwrap();

        // String literal
        if ch == '"' || ch == '\'' || ch == '`' {
            // Rust lifetime `'a`
            if lang == LanguageId::Rust && ch == '\'' {
                let rest = &line[i + 1..];
                if let Some(first) = rest.chars().next() {
                    if first.is_alphabetic() || first == '_' {
                        let mut end = i + 1;
                        for (rel, c) in rest.char_indices() {
                            if c.is_alphanumeric() || c == '_' {
                                end = i + 1 + rel + c.len_utf8();
                            } else {
                                break;
                            }
                        }
                        if !line[end..].starts_with('\'') {
                            spans.push(HighlightSpan {
                                byte_range: i..end,
                                capture: CaptureKind::Lifetime,
                                language: lang,
                            });
                            i = end;
                            continue;
                        }
                    }
                }
            }
            let quote = ch;
            let start = i;
            i += quote.len_utf8();
            let mut esc = false;
            while i < len {
                let c = line[i..].chars().next().unwrap();
                i += c.len_utf8();
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == quote {
                    break;
                }
            }
            spans.push(HighlightSpan {
                byte_range: start..i,
                capture: CaptureKind::String,
                language: lang,
            });
            continue;
        }

        // Number literal
        if ch.is_ascii_digit() {
            let start = i;
            while i < len {
                let c = bytes[i] as char;
                if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
                    i += 1;
                } else {
                    break;
                }
            }
            spans.push(HighlightSpan {
                byte_range: start..i,
                capture: CaptureKind::Number,
                language: lang,
            });
            continue;
        }

        // Identifier / Keyword / Type / Function / Macro
        if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < len {
                let c = line[i..].chars().next().unwrap();
                if c.is_alphanumeric() || c == '_' {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            let word = &line[start..i];
            let next_char = line[i..].chars().next();
            let capture = if next_char == Some('!') && lang == LanguageId::Rust {
                i += 1;
                CaptureKind::MacroName
            } else if lang.keywords().contains(&word)
                || (lang == LanguageId::Sql && lang.keywords().contains(&word.to_ascii_uppercase().as_str()))
            {
                CaptureKind::Keyword
            } else if next_char == Some('(')
                || (lang == LanguageId::Rust
                    && next_char == Some('<')
                    && word.chars().next().is_some_and(|c| c.is_lowercase()))
            {
                CaptureKind::Function
            } else if word.chars().next().is_some_and(|c| c.is_uppercase()) {
                CaptureKind::TypeName
            } else {
                CaptureKind::Variable
            };
            spans.push(HighlightSpan {
                byte_range: start..i,
                capture,
                language: lang,
            });
            continue;
        }

        // Operators
        if matches!(ch, '=' | '+' | '-' | '*' | '/' | '!' | '<' | '>' | '&' | '|' | '?' | ':') {
            let start = i;
            i += ch.len_utf8();
            spans.push(HighlightSpan {
                byte_range: start..i,
                capture: CaptureKind::Operator,
                language: lang,
            });
            continue;
        }

        i += ch.len_utf8();
    }
    spans
}

/// Highlights a multi-line document with fenced code block language injection
/// for Markdown and `.flux` documents (e.g. ```rust ... ```).
pub fn highlight_document_with_injections(lines: &[&str], root_lang: LanguageId) -> Vec<Vec<HighlightSpan>> {
    let mut result = Vec::with_capacity(lines.len());
    let mut active_injected: Option<LanguageId> = None;

    for &line in lines {
        let trimmed = line.trim_start();
        if matches!(root_lang, LanguageId::Markdown | LanguageId::Flux) && trimmed.starts_with("```") {
            let tag = trimmed.trim_start_matches('`').trim();
            if active_injected.is_some() {
                active_injected = None;
            } else if !tag.is_empty() {
                let injected = LanguageId::from_ext(tag);
                if injected != LanguageId::PlainText {
                    active_injected = Some(injected);
                }
            }
            result.push(vec![HighlightSpan {
                byte_range: 0..line.len(),
                capture: CaptureKind::Attribute,
                language: root_lang,
            }]);
            continue;
        }
        let effective = active_injected.unwrap_or(root_lang);
        result.push(highlight_line(line, effective));
    }
    result
}

/// Computes smart next-line indentation after `{`, `(`, `[`, or Python `:`.
pub fn compute_next_line_indent(prev_line: &str, tab_size: usize) -> String {
    let leading_spaces = prev_line.len() - prev_line.trim_start().len();
    let trimmed = prev_line.trim_end();
    let extra = if trimmed.ends_with('{')
        || trimmed.ends_with('(')
        || trimmed.ends_with('[')
        || trimmed.ends_with(':')
    {
        tab_size
    } else {
        0
    };
    " ".repeat(leading_spaces + extra)
}

pub fn extract_fold_ranges(lines: &[&str]) -> Vec<AstFoldRange> {
    let mut folds = Vec::new();
    let mut stack = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        for ch in line.chars() {
            if ch == '{' {
                stack.push(row);
            } else if ch == '}' {
                if let Some(start) = stack.pop() {
                    if row > start {
                        folds.push(AstFoldRange {
                            start_row: start,
                            end_row: row,
                        });
                    }
                }
            }
        }
    }
    folds.sort_by_key(|f| f.start_row);
    folds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_rust_and_maps_to_zero_blue_syntax_palette() {
        let line = r#"pub fn strike<'a>(blade: &Blade) { println!("crimson"); }"#;
        let spans = highlight_line(line, LanguageId::Rust);
        assert!(spans.iter().any(|s| s.capture == CaptureKind::Keyword));
        assert!(spans.iter().any(|s| s.capture == CaptureKind::Function));
        assert!(spans.iter().any(|s| s.capture == CaptureKind::Lifetime));
        assert!(spans.iter().any(|s| s.capture == CaptureKind::MacroName));
        assert!(spans.iter().any(|s| s.capture == CaptureKind::String));

        let syn = SyntaxTheme::default();
        let kw_col = CaptureKind::Keyword.color(&syn);
        assert!(kw_col.r > kw_col.b, "keyword must be Crimson Rose, never blue");
    }

    #[test]
    fn markdown_fenced_blocks_inject_rust_and_python() {
        let doc = vec![
            "# Title",
            "```rust",
            "pub fn run() {}",
            "```",
            "```python",
            "def attack(): pass",
            "```",
        ];
        let highlighted = highlight_document_with_injections(&doc, LanguageId::Markdown);
        assert_eq!(highlighted[2][0].language, LanguageId::Rust);
        assert_eq!(highlighted[2][0].capture, CaptureKind::Keyword);
        assert_eq!(highlighted[5][0].language, LanguageId::Python);
        assert_eq!(highlighted[5][0].capture, CaptureKind::Keyword);
    }

    #[test]
    fn smart_indent_increases_after_brace_or_colon() {
        assert_eq!(compute_next_line_indent("    fn foo() {", 4), "        ");
        assert_eq!(compute_next_line_indent("  def bar():", 4), "      ");
    }

    #[test]
    fn lsp_jsonrpc_framing_diagnostics_and_idle_reaper_work() {
        let payload = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"});
        let framed = lsp::encode_lsp_message(&payload);
        let (decoded, consumed) = lsp::decode_lsp_message(&framed).unwrap().unwrap();
        assert_eq!(consumed, framed.len());
        assert_eq!(decoded["method"], "initialize");

        let mut sup = lsp::LspSupervisor::default();
        sup.idle_shutdown_after = std::time::Duration::from_millis(0);
        let root = std::path::PathBuf::from(r"D:\Nakroth\App");
        assert!(sup.on_document_open(LanguageId::Rust, root.clone()).is_some());
        sup.diagnostics.publish(
            root.join("src/main.rs"),
            vec![lsp::LspDiagnostic {
                file: root.join("src/main.rs"),
                range: lsp::LspRange {
                    start: lsp::LspPosition { line: 4, character: 2 },
                    end: lsp::LspPosition { line: 4, character: 10 },
                },
                severity: lsp::DiagnosticSeverity::Error,
                code: Some("E0425".into()),
                source: Some("rust-analyzer".into()),
                message: "cannot find value `x`".into(),
            }],
        );
        assert_eq!(sup.diagnostics.counts(), (1, 0));
        sup.on_document_close(LanguageId::Rust, &root);
        let reaped = sup.reap_idle_sessions();
        assert_eq!(reaped.len(), 1);
    }

    #[test]
    fn completion_filter_nav_backstack_and_code_actions_work() {
        use intelligence::*;
        let menu = CompletionMenuState {
            open: true,
            prefix: "Hash".into(),
            candidates: vec![
                CompletionCandidate {
                    label: "HashMap".into(),
                    kind: CompletionKind::Struct,
                    detail: Some("std::collections::HashMap".into()),
                    documentation: None,
                    insert_text: "HashMap".into(),
                    is_snippet: false,
                    additional_imports: vec!["use std::collections::HashMap;".into()],
                },
                CompletionCandidate {
                    label: "BTreeMap".into(),
                    kind: CompletionKind::Struct,
                    detail: None,
                    documentation: None,
                    insert_text: "BTreeMap".into(),
                    is_snippet: false,
                    additional_imports: vec![],
                },
            ],
            selected_idx: 0,
        };
        let filtered = menu.filtered();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].label, "HashMap");
        assert_eq!(CompletionKind::Struct.badge().1, "#fb923c");

        let mut nav = NavigationBackstack::default();
        let a = NavLocation { file: "a.rs".into(), position: lsp::LspPosition { line: 10, character: 2 } };
        let b = NavLocation { file: "b.rs".into(), position: lsp::LspPosition { line: 1, character: 0 } };
        nav.record_jump(a.clone());
        assert_eq!(nav.go_back(b.clone()), Some(a.clone()));
        assert_eq!(nav.go_forward(a), Some(b));

        let actions = build_code_actions_with_ai_fallback(vec![]);
        assert!(actions.last().unwrap().is_ai_refactor);
    }

    #[test]
    fn json_formatter_and_ghost_text_word_and_full_accept_work() {
        let formatted = inline_completion::format_document(LanguageId::Json, r#"{"a":1,"b":2}"#).unwrap();
        assert!(formatted.contains("\n  \"a\": 1"));

        let mut ghost = inline_completion::GhostTextSuggestion {
            anchor_offset: 0,
            text: "abyssal_crimson_blade()".into(),
            provider: "ollama-fim".into(),
        };
        assert_eq!(ghost.accept_next_word(), "abyssal_crimson_blade");
        assert_eq!(ghost.accept_all(), "()");
        assert!(ghost.text.is_empty());
    }
}
