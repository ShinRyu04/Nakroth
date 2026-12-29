use anyhow::{ensure, Result};
use lang::{CaptureKind, LanguageId};
use serde_json::{json, Value};
use theme_core::NakrothTheme;

const KINDS: [CaptureKind; 14] = {
    use CaptureKind::*;
    [Keyword, Function, TypeName, String, Number, Variable, Property, Operator,
        MacroName, Comment, Punctuation, Tag, Attribute, Lifetime]
};

pub(crate) fn palette(theme: &NakrothTheme) -> Value {
    let channel = |n: f32| (n.clamp(0., 1.) * 255.).round() as u8;
    let colors = std::iter::once(theme.text_primary)
        .chain(KINDS.iter().map(|kind| kind.color(&theme.syntax)))
        .map(|c| {
            let mut color = format!("#{:02X}{:02X}{:02X}", channel(c.r), channel(c.g), channel(c.b));
            if channel(c.a) != 255 { color.push_str(&format!("{:02X}", channel(c.a))); }
            Value::String(color)
        }).collect();
    Value::Array(colors)
}

#[test]
fn extension_syntax_spans_cover_utf16_without_duplicate_runs() {
    let colors = palette(&NakrothTheme::default());
    for (source, lang) in [("", "rust"), ("🙂\r\n", "unknown-language"), ("fn main() {\r\n  // 🙂\r\n}\n", "rust"), ("```rust\nfn main() {}\n```", "markdown")] {
        let result = highlight(source, lang, &colors).unwrap();
        let tokens = result["tokens"].as_array().unwrap();
        assert_eq!(result["colorMap"], colors);
        assert_eq!(tokens.iter().map(|t| t["length"].as_u64().unwrap()).sum::<u64>(), source.encode_utf16().count() as u64);
        assert!(tokens.windows(2).all(|w| w[0]["foreground"] != w[1]["foreground"]), "{tokens:?}");
        if !source.is_empty() && lang == "rust" { assert!(tokens.iter().any(|t| t["foreground"] != 0)); }
    }
    let flat = json!(vec!["#BB4422"; KINDS.len() + 1]);
    let result = highlight("fn a()\n{}", "rust", &flat).unwrap();
    assert_eq!(result["tokens"], json!([{"length":9,"foreground":0,"fontStyle":0}]));
    assert_eq!(result["colorMap"], flat);
}

pub(crate) fn highlight(source: &str, language: &str, colors: &Value) -> Result<Value> {
    ensure!(source.len() <= 4 * 1024 * 1024, "Source exceeds highlighting limit");
    let lang = match language.to_ascii_lowercase().as_str() {
        "javascriptreact" => LanguageId::Jsx,
        "typescriptreact" => LanguageId::Tsx,
        "shellscript" | "shell" => LanguageId::Bash,
        "c#" => LanguageId::CSharp,
        id => LanguageId::from_ext(id),
    };
    let palette = if colors.as_array().is_some_and(|a| a.len() == KINDS.len() + 1 && a.iter().all(Value::is_string)) {
        colors.clone()
    } else {
        palette(&NakrothTheme::default())
    };
    let token = |length: usize, foreground: usize| json!({"length":length,"foreground":foreground,"fontStyle":0});
    let mut tokens = Vec::new();
    if lang == LanguageId::PlainText || source.is_empty() {
        if !source.is_empty() { tokens.push(token(source.encode_utf16().count(), 0)); }
        return Ok(json!({"tokens":tokens,"colorMap":palette}));
    }
    let indices = KINDS.map(|kind| {
        let i = kind as usize + 1;
        (0..i).find(|&other| palette[other] == palette[i]).unwrap_or(i)
    });
    let mut lines = Vec::new();
    for line in source.split('\n') {
        ensure!(lines.len() < 100_000 && line.len() <= 256 * 1024, "Highlighting limit exceeded");
        lines.push(line);
    }
    let highlights = lang::highlight_document_with_injections(&lines, lang);
    let mut run = (0, 0);
    let mut append = |text: &str, color: usize| -> Result<()> {
        if text.is_empty() { return Ok(()); }
        if color != run.1 && run.0 != 0 {
            ensure!(tokens.len() < 100_000, "Too many syntax tokens");
            tokens.push(token(run.0, run.1));
            run.0 = 0;
        }
        run.0 += text.encode_utf16().count();
        run.1 = color;
        Ok(())
    };
    for (number, (line, spans)) in lines.into_iter().zip(highlights).enumerate() {
        if number > 0 { append("\n", 0)?; }
        let mut end = 0;
        for span in spans {
            let start = span.byte_range.start.max(end);
            let Some(text) = line.get(start..span.byte_range.end) else { continue };
            append(&line[end..start], 0)?;
            append(text, indices[span.capture as usize])?;
            end = span.byte_range.end;
        }
        append(&line[end..], 0)?;
    }
    if run.0 != 0 {
        ensure!(tokens.len() < 100_000, "Too many syntax tokens");
        tokens.push(token(run.0, run.1));
    }
    Ok(json!({"tokens":tokens,"colorMap":palette}))
}
