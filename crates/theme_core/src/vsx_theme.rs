use crate::{parse_hex_rgba, NakrothTheme};
use anyhow::{Context, Result};
use serde_json::Value;

/// Strips `//` line comments, `/* ... */` block comments, and trailing commas
/// from VS Code JSONC theme files.
pub fn strip_jsonc(input: &str) -> String {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;
    let mut in_str = false;
    let mut escaped = false;

    while i < len {
        if !bytes[i].is_ascii() {
            let ch = input[i..].chars().next().expect("valid UTF-8 boundary");
            out.push(ch);
            i += ch.len_utf8();
            escaped = false;
            continue;
        }
        let ch = bytes[i] as char;
        if in_str {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_str = true;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < len && bytes[i + 1] as char == '/' {
            i += 2;
            while i < len && bytes[i] as char != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '/' && i + 1 < len && bytes[i + 1] as char == '*' {
            i += 2;
            while i + 1 < len && !(bytes[i] as char == '*' && bytes[i + 1] as char == '/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        out.push(ch);
        i += 1;
    }

    // Remove trailing commas before `}` or `]`
    let mut cleaned = String::with_capacity(out.len());
    let chars: Vec<char> = out.chars().collect();
    let mut idx = 0;
    let mut in_s = false;
    let mut esc = false;
    while idx < chars.len() {
        let c = chars[idx];
        if in_s {
            cleaned.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_s = false;
            }
            idx += 1;
            continue;
        }
        if c == '"' {
            in_s = true;
            cleaned.push(c);
            idx += 1;
            continue;
        }
        if c == ',' {
            let mut look = idx + 1;
            while look < chars.len() && chars[look].is_whitespace() {
                look += 1;
            }
            if look < chars.len() && (chars[look] == '}' || chars[look] == ']') {
                idx += 1;
                continue;
            }
        }
        cleaned.push(c);
        idx += 1;
    }
    cleaned
}

/// Parses either a VS Code `.json` / `.jsonc` theme (`colors` + `tokenColors`)
/// or a Zed theme (`themes[].style`) into a `NakrothTheme` with Abyssal Crimson fallback.
pub fn parse_external_theme_jsonc(raw: &str) -> Result<NakrothTheme> {
    let clean = strip_jsonc(raw);
    let val: Value = serde_json::from_str(&clean).context("invalid theme JSONC")?;
    let mut theme = NakrothTheme::default();
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in clean.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    theme.id = format!("vsix-theme-{:08x}", (hash & 0xffff_ffff) as u32);
    theme.name = String::new();

    if let Some(name) = val.get("name").and_then(|v| v.as_str()) {
        theme.name = name.to_string();
        let slug: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        let clean_slug = slug.trim_matches('-').to_string();
        if !clean_slug.is_empty() {
            theme.id = format!("vsix-{clean_slug}");
        }
    }
    if let Some(ty) = val.get("type").and_then(|v| v.as_str()) {
        theme.is_light = ty.eq_ignore_ascii_case("light");
    }

    // Zed theme format: { "themes": [ { "name": "...", "style": { ... } } ] }
    if let Some(zed_first) = val
        .get("themes")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
    {
        if let Some(n) = zed_first.get("name").and_then(|v| v.as_str()) {
            theme.name = n.to_string();
            let slug: String = n
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
                .collect();
            let clean_slug = slug.trim_matches('-');
            if !clean_slug.is_empty() {
                theme.id = format!("vsix-zed-{clean_slug}");
            }
        }
        if let Some(style) = zed_first.get("style").and_then(|v| v.as_object()) {
            let pick = |k: &str| style.get(k).and_then(|v| v.as_str()).and_then(parse_hex_rgba);
            if let Some(c) = pick("background") { theme.bg_void = c; }
            if let Some(c) = pick("panel.background") { theme.bg_panel = c; }
            if let Some(c) = pick("editor.background") { theme.bg_editor = c; }
            if let Some(c) = pick("elevated_surface.background") { theme.bg_elevated = c; }
            if let Some(c) = pick("border") { theme.border_hairline = c; }
            if let Some(c) = pick("text") { theme.text_primary = c; }
            if let Some(c) = pick("text.muted") { theme.text_muted = c; }
        }
        return Ok(theme);
    }

    // VS Code theme format: { "colors": { ... }, "tokenColors": [ ... ] }
    if let Some(colors) = val.get("colors").and_then(|v| v.as_object()) {
        let pick = |k: &str| colors.get(k).and_then(|v| v.as_str()).and_then(parse_hex_rgba);
        if let Some(c) = pick("titleBar.activeBackground").or_else(|| pick("activityBar.background")) {
            theme.bg_void = c;
        }
        if let Some(c) = pick("sideBar.background").or_else(|| pick("panel.background")) {
            theme.bg_panel = c;
        }
        if let Some(c) = pick("editor.background") {
            theme.bg_editor = c;
            if colors.get("sideBar.background").is_none() {
                theme.bg_panel = c;
            }
            if colors.get("titleBar.activeBackground").is_none() && colors.get("activityBar.background").is_none() {
                theme.bg_void = c;
            }
        }
        if let Some(c) = pick("tab.activeBackground").or_else(|| pick("editorWidget.background")) {
            theme.bg_elevated = c;
        }
        if let Some(c) = pick("menu.background").or_else(|| pick("editorWidget.background")) {
            theme.bg_popover = c;
        }
        if let Some(c) = pick("panel.border").or_else(|| pick("sideBar.border")) {
            theme.border_hairline = c;
        }
        if let Some(c) = pick("input.border").or_else(|| pick("widget.border")) {
            theme.border_subtle = c;
        }
        if let Some(c) = pick("focusBorder") {
            theme.border_focus = c;
            theme.accent_primary = c;
        }
        if let Some(c) = pick("textLink.foreground").or_else(|| pick("activityBarBadge.background")) {
            theme.accent_primary = c;
            theme.accent_subtle_bg = gpui::Rgba { a: 0.16, ..c };
        }
        if let Some(c) = pick("button.background") {
            theme.accent_button = c;
        }
        if let Some(c) = pick("button.hoverBackground") {
            theme.accent_button_hover = c;
        }
        if let Some(c) = pick("editor.foreground").or_else(|| pick("foreground")) {
            theme.text_primary = c;
        }
        if let Some(c) = pick("sideBar.foreground").or_else(|| pick("descriptionForeground")) {
            theme.text_secondary = c;
        }
        if let Some(c) = pick("editorLineNumber.foreground") {
            theme.text_muted = c;
        }
    }

    if let Some(tokens) = val.get("tokenColors").and_then(|v| v.as_array()) {
        for entry in tokens {
            let fg = entry
                .get("settings")
                .and_then(|s| s.get("foreground"))
                .and_then(|v| v.as_str())
                .and_then(parse_hex_rgba);
            let Some(color) = fg else { continue };
            let scopes: Vec<&str> = match entry.get("scope") {
                Some(Value::String(s)) => s.split(',').map(str::trim).collect(),
                Some(Value::Array(arr)) => arr.iter().filter_map(|v| v.as_str()).collect(),
                _ => Vec::new(),
            };
            for scope in scopes {
                let Some(scope) = scope.split_whitespace().next_back() else { continue };
                if scope.starts_with("support.type.property-name")
                    || scope.starts_with("variable.other.property")
                    || scope.starts_with("meta.object-literal.key")
                {
                    theme.syntax.property = color;
                } else if scope.starts_with("entity.name.tag")
                    || scope.starts_with("entity.other.attribute-name.class")
                    || scope.starts_with("entity.other.attribute-name.id")
                {
                    theme.syntax.tag = color;
                } else if scope.starts_with("entity.other.attribute-name") {
                    theme.syntax.attribute = color;
                } else if scope.starts_with("keyword.operator") {
                    theme.syntax.operator = color;
                } else if scope.starts_with("punctuation") {
                    theme.syntax.punctuation = color;
                } else if scope.starts_with("variable") {
                    theme.syntax.variable = color;
                } else if scope.starts_with("keyword") || scope.starts_with("storage") {
                    theme.syntax.keyword = color;
                } else if scope.starts_with("entity.name.function") || scope.starts_with("support.function") {
                    theme.syntax.function = color;
                } else if scope.starts_with("entity.name.type") || scope.starts_with("support.type") {
                    theme.syntax.type_name = color;
                } else if scope.starts_with("string") {
                    theme.syntax.string = color;
                } else if scope.starts_with("constant.numeric") {
                    theme.syntax.number = color;
                } else if scope.starts_with("comment") {
                    theme.syntax.comment = color;
                }
            }
        }
    }

    Ok(theme)
}
