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
            "md" | "mdx" | "markdown" => Self::Markdown,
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
                "public", "private", "protected", "readonly", "default", "as", "of", "in", "instanceof", "typeof", "null", "undefined", "throw", "break", "continue", "yield", "static", "delete", "keyof", "satisfies",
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
                "CREATE", "TABLE", "INDEX", "JOIN", "LEFT", "INNER", "OUTER", "ON", "GROUP", "BY",
                "ORDER", "LIMIT", "PRAGMA", "AND", "OR", "NOT", "NULL", "PRIMARY", "KEY", "AS",
                "ASC", "DESC", "DISTINCT", "HAVING", "UNION", "TRUE", "FALSE", "IN", "IS",
                "LIKE", "BETWEEN", "DEFAULT", "ALTER", "DROP", "ADD", "UNIQUE", "CHECK",
            ],
            Self::Css => &[
                "important", "inherit", "initial", "unset", "revert", "none", "auto", "solid",
                "dashed", "dotted", "block", "flex", "grid", "inline", "absolute", "relative",
                "fixed", "sticky", "hidden", "visible", "center", "transparent", "pointer",
                "wrap", "nowrap", "bold", "normal", "italic", "cover", "contain",
            ],
            Self::C => &["auto","break","case","const","continue","default","do","else","enum","extern","for","goto","if","inline","register","return","sizeof","static","struct","switch","typedef","union","volatile","while"],
            Self::Cpp => &["alignas","auto","break","case","catch","class","const","constexpr","continue","default","delete","do","else","enum","explicit","extern","for","friend","if","inline","namespace","new","noexcept","nullptr","operator","override","private","protected","public","return","sizeof","static","struct","switch","template","this","throw","try","typedef","typename","union","using","virtual","volatile","while"],
            Self::CSharp => &["abstract","as","async","await","base","break","case","catch","class","const","continue","default","delegate","do","else","enum","event","finally","for","foreach","get","if","in","interface","internal","is","namespace","new","null","out","override","private","protected","public","readonly","record","ref","return","sealed","set","static","struct","switch","this","throw","try","using","var","virtual","where","while","yield"],
            Self::Java => &["abstract","break","case","catch","class","continue","default","do","else","enum","extends","final","finally","for","if","implements","import","instanceof","interface","new","null","package","private","protected","public","record","return","static","super","switch","synchronized","this","throw","throws","try","var","while"],
            Self::Kotlin => &["as","break","class","companion","const","continue","data","do","else","for","fun","if","import","in","interface","internal","is","null","object","open","override","package","private","protected","public","return","sealed","super","suspend","this","throw","try","typealias","val","var","when","while"],
            Self::Zig => &["align","allowzero","and","anytype","asm","break","catch","comptime","const","continue","defer","else","enum","errdefer","error","export","extern","fn","for","if","inline","noalias","null","or","orelse","packed","pub","return","struct","switch","test","try","undefined","union","unreachable","usingnamespace","var","while"],
            Self::Lua => &["and","break","do","else","elseif","end","for","function","goto","if","in","local","nil","not","or","repeat","return","then","until","while"],
            Self::Bash => &["if","then","else","elif","fi","for","in","do","done","function","return","export","local","while","until","case","esac","break","continue","declare","readonly","source"],
            Self::PowerShell => &["if","else","elseif","foreach","in","try","catch","finally","param","function","filter","return","for","while","switch","class","throw","begin","process","end","break","continue","do","until"],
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

fn push_span(spans: &mut Vec<HighlightSpan>, range: Range<usize>, capture: CaptureKind, lang: LanguageId) {
    if range.start < range.end {
        spans.push(HighlightSpan { byte_range: range, capture, language: lang });
    }
}

fn skip_quoted(line: &str, start: usize, quote: char) -> usize {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = start + quote.len_utf8();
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
    i
}

fn highlight_css_line(line: &str, lang: LanguageId) -> Vec<HighlightSpan> {
    use CaptureKind::*;
    let mut spans = Vec::new();
    let mut value = false;
    let mut property = false;
    let mut i = 0;
    while i < line.len() {
        let start = i;
        let rest = &line[i..];
        let ch = rest.chars().next().unwrap();
        i += ch.len_utf8();
        let ident = |c:char| c.is_alphanumeric() || matches!(c, '-' | '_');
        let kind = match ch {
            _ if ch.is_whitespace() => continue,
            '/' if rest.starts_with("/*") => {
                i = rest[2..].find("*/").map_or(line.len(), |n| start+4+n);
                Comment
            }
            '/' if rest.starts_with("//") && !value => { i = line.len(); Comment }
            '\'' | '"' => {i = skip_quoted(line,start,ch); String}
            '{' | '}' | ';' => {value=false; property=false; Punctuation}
            ':' if property => {value=true; property=false; Operator}
            ':' if !value => {
                if line[i..].starts_with(':') {i+=1;}
                i+=line[i..].find(|c:char| !ident(c)).unwrap_or(line.len()-i);
                Attribute
            }
            '#' if value => {
                i+=line[i..].bytes().take_while(u8::is_ascii_hexdigit).count();
                Number
            }
            '@' | '$' | '#' | '.' if ch!='.' || !line[i..].starts_with(|c:char| c.is_ascii_digit()) => {
                i+=line[i..].find(|c:char| !ident(c)).unwrap_or(line.len()-i);
                if ch=='$' { property=line[i..].trim_start().starts_with(':'); Attribute }
                else if ch=='@' { Keyword } else { Tag }
            }
            _ if ch.is_ascii_digit() || ch=='.' || (ch=='-' && line[i..].starts_with(|c:char| c.is_ascii_digit())) => {
                i+=line[i..].bytes().take_while(|b| b.is_ascii_alphanumeric() || matches!(b,b'.'|b'%')).count();
                Number
            }
            _ if ident(ch) => {
                i+=line[i..].find(|c:char| !ident(c)).unwrap_or(line.len()-i);
                let word = &line[start..i];
                let next = line[i..].trim_start();
                let pseudo = next.strip_prefix(':').is_some_and(|suffix| {
                    let name = suffix.split(|c:char| !ident(c)).next().unwrap_or_default();
                    suffix.starts_with(':') || matches!(name,"hover"|"focus"|"active"|"link"|"visited"|"not"|"is"|"has"|"where"|"root"|"before"|"after"|"checked"|"disabled"|"first-child"|"last-child"|"nth-child"|"focus-visible"|"focus-within")
                    || suffix.find(['{',';','}']).is_some_and(|at| suffix.as_bytes()[at]==b'{')
                });
                property = !value && next.starts_with(':') && !pseudo;
                if property { Property } else if word.starts_with("--") { Attribute }
                else if next.starts_with('(') { Function }
                else if !value { Tag }
                else if lang.keywords().contains(&word) { Keyword } else { String }
            }
            '+'|'>'|'~'|'*'|'='|'!'|'&' => Operator,
            _ => Punctuation,
        };
        push_span(&mut spans,start..i,kind,lang);
    }
    spans
}

fn highlight_html_line(line: &str, lang: LanguageId) -> Vec<HighlightSpan> {
    let mut spans = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_tag = false;

    while i < len {
        if line[i..].starts_with("<!--") {
            let end = line[i + 4..].find("-->").map(|p| i + 4 + p + 3).unwrap_or(len);
            push_span(&mut spans, i..end, CaptureKind::Comment, lang);
            i = end;
            continue;
        }
        if bytes[i] as char == '<' {
            in_tag = true;
            push_span(&mut spans, i..i + 1, CaptureKind::Punctuation, lang);
            i += 1;
            if i < len && (bytes[i] as char == '/' || bytes[i] as char == '!') {
                push_span(&mut spans, i..i + 1, CaptureKind::Punctuation, lang);
                i += 1;
            }
            let start = i;
            while i < len {
                let c = line[i..].chars().next().unwrap();
                if c.is_alphanumeric() || c == '_' || c == '-' || c == ':' {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            push_span(&mut spans, start..i, CaptureKind::Tag, lang);
            continue;
        }
        if in_tag && bytes[i] as char == '>' {
            in_tag = false;
            push_span(&mut spans, i..i + 1, CaptureKind::Punctuation, lang);
            i += 1;
            continue;
        }
        let ch = line[i..].chars().next().unwrap();
        if in_tag {
            if ch.is_whitespace() { i+=ch.len_utf8(); continue; }
            if ch == '"' || ch == '\'' {
                let end = skip_quoted(line, i, ch);
                push_span(&mut spans, i..end, CaptureKind::String, lang);
                i = end;
                continue;
            }
            if ch.is_alphabetic() || ch == '_' || ch == ':' {
                let start = i;
                while i < len {
                    let c = line[i..].chars().next().unwrap();
                    if c.is_alphanumeric() || c == '_' || c == '-' || c == ':' {
                        i += c.len_utf8();
                    } else {
                        break;
                    }
                }
                push_span(&mut spans, start..i, CaptureKind::Attribute, lang);
                continue;
            }
            if ch == '=' {
                push_span(&mut spans, i..i + 1, CaptureKind::Operator, lang);
                i += 1;
                continue;
            }
            push_span(&mut spans, i..i + ch.len_utf8(), CaptureKind::Punctuation, lang);
            i += ch.len_utf8();
        } else {
            i += ch.len_utf8();
        }
    }
    spans
}

fn highlight_json_line(line: &str, lang: LanguageId) -> Vec<HighlightSpan> {
    let mut spans = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        let ch = line[i..].chars().next().unwrap();
        if line[i..].starts_with("//") { push_span(&mut spans,i..len,CaptureKind::Comment,lang); break; }
        if line[i..].starts_with("/*") {
            let end = line[i+2..].find("*/").map_or(len, |pos| i+4+pos);
            push_span(&mut spans,i..end,CaptureKind::Comment,lang);
            i=end; continue;
        }
        if ch == '"' {
            let end = skip_quoted(line, i, '"');
            let mut j = end;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let capture = if j < len && bytes[j] as char == ':' {
                CaptureKind::Property
            } else {
                CaptureKind::String
            };
            push_span(&mut spans, i..end, capture, lang);
            i = end;
            continue;
        }
        if ch.is_ascii_digit() || ch == '-' {
            let start = i;
            i += 1;
            while i < len {
                let c = bytes[i] as char;
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E' {
                    i += 1;
                } else {
                    break;
                }
            }
            push_span(&mut spans, start..i, CaptureKind::Number, lang);
            continue;
        }
        if line[i..].starts_with("true") || line[i..].starts_with("false") || line[i..].starts_with("null") {
            let word = if line[i..].starts_with("true") { "true" } else if line[i..].starts_with("false") { "false" } else { "null" };
            push_span(&mut spans, i..i + word.len(), CaptureKind::Keyword, lang);
            i += word.len();
            continue;
        }
        if matches!(ch, ':' | ',' | '{' | '}' | '[' | ']') {
            push_span(&mut spans, i..i + 1, CaptureKind::Punctuation, lang);
            i += 1;
            continue;
        }
        i += ch.len_utf8();
    }
    spans
}

fn highlight_key_value_line(line: &str, colon: char, hash_comment: bool, lang: LanguageId) -> Vec<HighlightSpan> {
    use CaptureKind::*;
    let mut spans = Vec::new();
    let mut i = line.len()-line.trim_start().len();
    if colon==':' && line[i..].starts_with("- ") {
        push_span(&mut spans,i..i+1,Punctuation,lang);
        i = line.len()-line[i+1..].trim_start().len();
    }
    let start = i;
    let mut key = None;
    while i<line.len() {
        let c = line[i..].chars().next().unwrap();
        if matches!(c, '"'|'\'') {i=skip_quoted(line,i,c);continue;}
        if hash_comment && c=='#' && (i==start || line[..i].ends_with(char::is_whitespace)) {break;}
        if key.is_none() && c==colon && (c=='=' || i+1==line.len() || line[i+1..].starts_with(char::is_whitespace)) {key=Some(i);}
        i+=c.len_utf8();
    }
    let from = if let Some(pos) = key {
        push_span(&mut spans,start..start+line[start..pos].trim_end().len(),Property,lang);
        push_span(&mut spans,pos..pos+1,Operator,lang);
        pos+1
    } else {start};
    let val = line[from..i].trim();
    let offset = i-line[from..i].trim_start().len();
    let kind = if val.starts_with(['"','\'']) { String }
        else if val.starts_with('[') && colon=='=' && key.is_none() { Tag }
        else if matches!(val,"true"|"false"|"null"|"True"|"False"|"None") { Keyword }
        else if val.parse::<f64>().is_ok() { Number } else { Variable };
    push_span(&mut spans,offset..offset+val.len(),kind,lang);
    push_span(&mut spans,i..line.len(),Comment,lang);
    spans
}

fn highlight_markdown_line(line: &str, lang: LanguageId) -> Vec<HighlightSpan> {
    let mut spans = Vec::new();
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') || trimmed.starts_with("```") {
        push_span(&mut spans, 0..line.len(), if trimmed.starts_with('#') { CaptureKind::Keyword } else { CaptureKind::Attribute }, lang);
        return spans;
    }
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        let ch = bytes[i] as char;
        if ch == '`' {
            let end = skip_quoted(line, i, '`');
            push_span(&mut spans, i..end, CaptureKind::String, lang);
            i = end;
            continue;
        }
        if ch == '*' || ch == '_' {
            let start = i;
            i += 1;
            while i < len && bytes[i] as char != ch {
                i += 1;
            }
            if i < len {
                i += 1;
                push_span(&mut spans, start..i, CaptureKind::Attribute, lang);
                continue;
            }
            i = start + 1;
            continue;
        }
        if matches!(ch, '[' | ']' | '(' | ')') {
            push_span(&mut spans, i..i + 1, CaptureKind::Punctuation, lang);
            i += 1;
            continue;
        }
        i += 1;
    }
    spans
}

fn highlight_sql_line(line: &str, lang: LanguageId) -> Vec<HighlightSpan> {
    let mut spans = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if line[i..].starts_with("--") {
            push_span(&mut spans, i..len, CaptureKind::Comment, lang);
            break;
        }
        if line[i..].starts_with("/*") {
            let end = line[i + 2..].find("*/").map(|p| i + 2 + p + 2).unwrap_or(len);
            push_span(&mut spans, i..end, CaptureKind::Comment, lang);
            i = end;
            continue;
        }
        let ch = line[i..].chars().next().unwrap();
        if ch == '\'' {
            let end = skip_quoted(line, i, '\'');
            push_span(&mut spans, i..end, CaptureKind::String, lang);
            i = end;
            continue;
        }
        if ch.is_ascii_digit() {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] as char == '.') {
                i += 1;
            }
            push_span(&mut spans, start..i, CaptureKind::Number, lang);
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let start = i;
            i += line[i..].find(|c:char| !c.is_alphanumeric() && c!='_').unwrap_or(len-i);
            let word = &line[start..i];
            let upper = word.to_ascii_uppercase();
            let capture = if lang.keywords().contains(&upper.as_str()) {
                CaptureKind::Keyword
            } else if line[i..].trim_start().starts_with('(') {
                CaptureKind::Function
            } else {
                CaptureKind::Variable
            };
            push_span(&mut spans, start..i, capture, lang);
            continue;
        }
        if matches!(ch, '=' | '<' | '>' | '+' | '-' | '*' | '/' | '!') {
            push_span(&mut spans, i..i + 1, CaptureKind::Operator, lang);
            i += 1;
            continue;
        }
        if matches!(ch, ',' | ';' | '(' | ')' | '.' | ':' | '[' | ']') {
            push_span(&mut spans, i..i + 1, CaptureKind::Punctuation, lang);
            i += 1;
            continue;
        }
        i += ch.len_utf8();
    }
    spans
}

fn primitive(lang: LanguageId, name: &str) -> bool {
    use LanguageId::*;
    match lang {
        Rust | Zig => matches!(name,"usize"|"isize"|"str"|"bool"|"char"|"void"|"anyerror") ||
            (name.starts_with(['i','u','f']) && name[1..].parse::<u16>().is_ok()),
        Go => matches!(name,"bool"|"byte"|"rune"|"string"|"error"|"int"|"int32"|"int64"|"uint"|"uint32"|"uint64"|"float32"|"float64"|"any"),
        TypeScript | Tsx => matches!(name,"number"|"boolean"|"string"|"bigint"|"void"|"never"|"any"|"unknown"|"object"|"symbol"),
        Python => matches!(name,"str"|"int"|"float"|"dict"|"tuple"|"list"|"bytes"|"bool"|"set"),
        C | Cpp | CSharp | Java => matches!(name,"char"|"float"|"int"|"double"|"short"|"long"|"signed"|"unsigned"|"bool"|"boolean"|"byte"|"void"|"string"|"object"|"size_t"),
        _ => false,
    }
}

pub fn highlight_line(line: &str, lang: LanguageId) -> Vec<HighlightSpan> {
    match lang {
        LanguageId::PlainText => return Vec::new(),
        LanguageId::Css => return highlight_css_line(line, lang),
        LanguageId::Html => return highlight_html_line(line, lang),
        LanguageId::Json => return highlight_json_line(line, lang),
        LanguageId::Yaml => return highlight_key_value_line(line, ':', true, lang),
        LanguageId::Toml => return highlight_key_value_line(line, '=', true, lang),
        LanguageId::Sql => return highlight_sql_line(line, lang),
        LanguageId::Markdown | LanguageId::Flux => return highlight_markdown_line(line, lang),
        _ => {}
    }
    let mut spans = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    let shell = matches!(lang,LanguageId::Bash|LanguageId::PowerShell);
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

        if line[i..].starts_with("/*") && !shell && !matches!(lang,LanguageId::Python|LanguageId::Lua) {
            let end = line[i+2..].find("*/").map_or(len, |pos| i+4+pos);
            push_span(&mut spans,i..end,CaptureKind::Comment,lang);
            i=end; continue;
        }
        if ch=='<' && matches!(lang,LanguageId::Jsx|LanguageId::Tsx)
            && line[i+1..].starts_with(|c:char| c.is_alphabetic() || c=='/') {
            if let Some(n) = line[i..].find('>') {
                let end=i+n+1;
                for span in highlight_html_line(&line[i..end],lang) {
                    push_span(&mut spans,i+span.byte_range.start..i+span.byte_range.end,span.capture,lang);
                }
                i=end; continue;
            }
        }
        if (shell && ch=='$') || (ch=='#' && matches!(lang, LanguageId::C | LanguageId::Cpp | LanguageId::CSharp))
            || (ch=='@' && matches!(lang,LanguageId::Java|LanguageId::Kotlin|LanguageId::Python|LanguageId::Zig)) {
            let start=i;
            i+=1;
            i+=line[i..].find(|c:char| !c.is_alphanumeric() && c!='_' && !(shell && c==':')).unwrap_or(len-i);
            push_span(&mut spans,start..i,match ch { '$'=>CaptureKind::Variable,'#'=>CaptureKind::MacroName,_=>CaptureKind::Attribute },lang);
            continue;
        }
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
                if c.is_alphanumeric() || c == '_' || (shell && c=='-') {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            let word = &line[start..i];
            let next_char = line[i..].trim_start().chars().next();
            let member = start>0 && line.as_bytes()[start-1] == b'.';
            let capture = if line[i..].starts_with('!') && !line[i..].starts_with("!=") && lang == LanguageId::Rust {
                i += 1;
                CaptureKind::MacroName
            } else if member && next_char!=Some('(') { CaptureKind::Property }
            else if primitive(lang,word) { CaptureKind::TypeName }
            else if lang.keywords().contains(&word) || matches!(word,"true"|"false"|"nil")
                || (lang == LanguageId::PowerShell && lang.keywords().iter().any(|k|k.eq_ignore_ascii_case(word)))
            {
                CaptureKind::Keyword
            } else if shell && (word.contains('-') || spans.is_empty()) { CaptureKind::Function }
            else if next_char == Some(':') && !line[i..].trim_start().starts_with("::") && matches!(lang,LanguageId::JavaScript|LanguageId::Jsx|LanguageId::TypeScript|LanguageId::Tsx) { CaptureKind::Property }
            else if next_char == Some('(')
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

        if matches!(ch, '('|')'|'['|']'|'{'|'}'|','|';'|'.') {
            push_span(&mut spans,i..i+1,CaptureKind::Punctuation,lang);
            i+=1; continue;
        }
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

    fn slice<'a>(line: &'a str, span: &HighlightSpan) -> &'a str {
        &line[span.byte_range.clone()]
    }

    #[test]
    fn css_highlights_selectors_properties_values_at_rules_and_comments() {
        let line = ".card:hover, #hero::before, body";
        let sel = highlight_line(line, LanguageId::Css);
        assert!(sel.iter().any(|s| s.capture == CaptureKind::Tag && slice(line, s) == ".card"), "class selector");
        assert!(sel.iter().any(|s| s.capture == CaptureKind::Tag && slice(line, s) == "#hero"), "id selector");
        assert!(sel.iter().any(|s| s.capture == CaptureKind::Tag && slice(line, s) == "body"), "element selector");
        assert!(sel.iter().any(|s| s.capture == CaptureKind::Attribute), "pseudo selector");

        let body_line = "  color: #ff1f4b; padding: 12px; background: url('a.png');";
        let body = highlight_line(body_line, LanguageId::Css);
        assert!(body.iter().any(|s| s.capture == CaptureKind::Property && slice(body_line, s) == "color"));
        assert!(body.iter().any(|s| s.capture == CaptureKind::Property && slice(body_line, s) == "padding"));
        assert!(body.iter().any(|s| s.capture == CaptureKind::Number && slice(body_line, s) == "#ff1f4b"));
        assert!(body.iter().any(|s| s.capture == CaptureKind::Number && slice(body_line, s) == "12px"));
        assert!(body.iter().any(|s| s.capture == CaptureKind::String));
        assert!(body.iter().any(|s| s.capture == CaptureKind::Function));

        let at_line = "@media (max-width: 600px) { /* panel */ }";
        let at_rule = highlight_line(at_line, LanguageId::Css);
        assert!(at_rule.iter().any(|s| s.capture == CaptureKind::Keyword && slice(at_line, s) == "@media"));
        assert!(at_rule.iter().any(|s| s.capture == CaptureKind::Comment));

        let syn = SyntaxTheme::default();
        for raw in [
            include_str!("../../../assets/themes/dark-modern-neutral.json"),
            include_str!("../../../assets/themes/nakroth-abyssal-crimson.json"),
            include_str!("../../../assets/themes/nakroth-hellfire-gold.json"),
            include_str!("../../../assets/themes/gruvbox-material-dark.json"),
            include_str!("../../../assets/themes/catppuccin-mocha-warm.json"),
            include_str!("../../../assets/themes/alabaster-warm-light.json"),
        ] {
            let theme = theme_core::NakrothTheme::from_json(raw).unwrap();
            let s = &theme.syntax;
            for c in [s.tag, s.attribute, s.property] {
                assert!(c.r + c.g + c.b < 2.6, "{}: selector/property too close to white: {:?}", theme.id, c);
                assert!(!(c.b > c.r && c.b > c.g && c.b - c.r > 0.08), "{}: blue palette violation: {:?}", theme.id, c);
            }
            assert_ne!(s.tag, s.variable, "{}: selector must differ from variable", theme.id);
            assert_ne!(s.property, s.variable, "{}: property must differ from variable", theme.id);
        }
        assert_ne!(CaptureKind::Tag.color(&syn), CaptureKind::Variable.color(&syn));
        assert_ne!(CaptureKind::Property.color(&syn), CaptureKind::Variable.color(&syn));
        assert_ne!(CaptureKind::Tag.color(&syn), CaptureKind::String.color(&syn));
    }

    #[test]
    fn every_language_recognizes_its_own_tokens() {
        use CaptureKind::*;
        let cases = [
            ("rs", "let n: usize = 42;", "usize", TypeName),
            ("ts", "const n: number = 42;", "number", TypeName),
            ("tsx", "return <Badge title='ok' />", "Badge", Tag),
            ("js", "const src = obj.value;", "value", Property),
            ("jsx", "return <button disabled />", "disabled", Attribute),
            ("py", "def run(x: str):", "str", TypeName),
            ("go", "func test(v string) {}", "string", TypeName),
            ("c", "#include <stddef.h>", "#include", MacroName),
            ("cpp", "namespace demo {}", "namespace", Keyword),
            ("cs", "using System;", "using", Keyword),
            ("java", "package app;", "package", Keyword),
            ("kt", "fun run() = true", "fun", Keyword),
            ("zig", "const x: u32 = 7;", "u32", TypeName),
            ("lua", "local data = nil", "nil", Keyword),
            ("html", "<main class='test'>", "class", Attribute),
            ("css", "a:hover {color:red; font-size:1em;}", "font-size", Property),
            ("json", "{\"name\":true}", "\"name\"", Property),
            ("yaml", "- name: app # note", "name", Property),
            ("toml", "port = 8080 # note", "8080", Number),
            ("sql", "select count(*) from t", "select", Keyword),
            ("sh", "echo $HOME", "$HOME", Variable),
            ("ps1", "Get-ChildItem -Path .", "Get-ChildItem", Function),
            ("md", "# Guide", "# Guide", Keyword),
            ("flux", "# Doc", "# Doc", Keyword),
        ];
        let scss = "$brand: #fff; padding: 10px;";
        let spans = highlight_line(scss,LanguageId::Css);
        assert!(spans.iter().any(|s| slice(scss,s)=="$brand" && s.capture==Attribute));
        let mut missing = Vec::new();
        for (ext, line, token, kind) in cases {
            let lang = LanguageId::from_ext(ext);
            let spans = highlight_line(line, lang);
            if !spans.iter().any(|s| slice(line,s)==token && s.capture==kind) { missing.push(ext); }
        }
        assert!(missing.is_empty(), "missing captures: {missing:?}");
        assert!(highlight_line("plain 123", LanguageId::PlainText).is_empty());
    }

    #[test]
    fn unicode_and_partial_edits_have_ordered_non_overlapping_spans() {
        for ext in ["css", "html", "json", "sql", "yaml", "toml", "tsx", "js", "py", "rs", "go", "ps1"] {
            for text in ["- key: value # comment", "<b données='é'>", "café", "é😀", "x:y; bottom:0;", "/* ... */", "\"😄\""] {
                let mut end=0;
                for span in highlight_line(text, LanguageId::from_ext(ext)) {
                    assert!(span.byte_range.start>=end && text.get(span.byte_range.clone()).is_some(), "{ext}: {text}");
                    end=span.byte_range.end;
                }
            }
        }
    }

    #[test]
    fn highlights_all_language_families_distinctly() {
        let html = highlight_line(r#"<div class="card" id='hero'>Hi</div>"#, LanguageId::Html);
        assert!(html.iter().any(|s| s.capture == CaptureKind::Tag));
        assert!(html.iter().any(|s| s.capture == CaptureKind::Attribute));
        assert!(html.iter().any(|s| s.capture == CaptureKind::String));
        assert!(highlight_line("<!-- note -->", LanguageId::Html).iter().any(|s| s.capture == CaptureKind::Comment));

        let j = r#"  "name": "crimson", "count": 42, "ok": true"#;
        let json = highlight_line(j, LanguageId::Json);
        assert!(json.iter().any(|s| s.capture == CaptureKind::Property && slice(j, s) == "\"name\""));
        assert!(json.iter().any(|s| s.capture == CaptureKind::String && slice(j, s) == "\"crimson\""));
        assert!(json.iter().any(|s| s.capture == CaptureKind::Number));
        assert!(json.iter().any(|s| s.capture == CaptureKind::Keyword));

        let y = "title: Nakroth # note";
        let yaml = highlight_line(y, LanguageId::Yaml);
        assert!(yaml.iter().any(|s| s.capture == CaptureKind::Comment));
        assert!(yaml.iter().any(|s| s.capture == CaptureKind::Variable));
        let y2 = "title: Nakroth";
        let yaml2 = highlight_line(y2, LanguageId::Yaml);
        assert!(yaml2.iter().any(|s| s.capture == CaptureKind::Property && slice(y2, s) == "title"));
        assert!(highlight_line("# comment", LanguageId::Yaml).iter().any(|s| s.capture == CaptureKind::Comment));

        let toml = highlight_line("version = 1", LanguageId::Toml);
        assert!(toml.iter().any(|s| s.capture == CaptureKind::Property));
        assert!(toml.iter().any(|s| s.capture == CaptureKind::Number));

        let sql = highlight_line("SELECT name, age FROM users WHERE age > 18 -- filter", LanguageId::Sql);
        assert!(sql.iter().any(|s| s.capture == CaptureKind::Keyword));
        assert!(sql.iter().any(|s| s.capture == CaptureKind::Number));
        assert!(sql.iter().any(|s| s.capture == CaptureKind::Comment));
        assert!(sql.iter().any(|s| s.capture == CaptureKind::Operator));
        assert!(highlight_line("SELECT 'blade'", LanguageId::Sql).iter().any(|s| s.capture == CaptureKind::String));

        assert!(highlight_line("## Heading", LanguageId::Markdown).iter().any(|s| s.capture == CaptureKind::Keyword));
        let md = highlight_line("*emphasis* `code`", LanguageId::Markdown);
        assert!(md.iter().any(|s| s.capture == CaptureKind::Attribute));
        assert!(md.iter().any(|s| s.capture == CaptureKind::String));
        assert!(highlight_line("```rust", LanguageId::Markdown).iter().any(|s| s.capture == CaptureKind::Attribute));

        let py = highlight_line("def strike(blade): return blade", LanguageId::Python);
        assert!(py.iter().any(|s| s.capture == CaptureKind::Keyword));
        assert!(py.iter().any(|s| s.capture == CaptureKind::Function));

        let rs = highlight_line("pub fn strike() { println!(\"crimson\"); }", LanguageId::Rust);
        assert!(rs.iter().any(|s| s.capture == CaptureKind::Keyword));
        assert!(rs.iter().any(|s| s.capture == CaptureKind::Function));
        assert!(rs.iter().any(|s| s.capture == CaptureKind::MacroName));

        let js = highlight_line("const strike = (n) => 'blade';", LanguageId::JavaScript);
        assert!(js.iter().any(|s| s.capture == CaptureKind::Keyword));
        assert!(js.iter().any(|s| s.capture == CaptureKind::String));
        assert!(js.iter().any(|s| s.capture == CaptureKind::Operator));
    }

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
