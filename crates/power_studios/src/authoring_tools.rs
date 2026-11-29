use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptTemplate {
    pub id: String,
    pub title: String,
    pub category: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedlineAnnotation {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WcagContrastResult {
    pub ratio: f64,
    pub passes_aa_normal: bool,
    pub passes_aaa_normal: bool,
    pub passes_aa_large: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct I18nAuditIssue {
    pub key: String,
    pub locale: String,
    pub issue: String,
}

/// Built-in parameterized AI Prompt Library (Fase 91).
pub fn builtin_prompt_library() -> Vec<PromptTemplate> {
    vec![
        PromptTemplate {
            id: "code-review".into(),
            title: "Strict Bug & Security Diff Review".into(),
            category: "Engineering".into(),
            body: "Review {{file}} for correctness bugs, race conditions, and security issues. Focus on {{focus}}.".into(),
        },
        PromptTemplate {
            id: "refactor-rust".into(),
            title: "Zero-Allocation Rust Refactor".into(),
            category: "Performance".into(),
            body: "Refactor {{symbol}} in {{file}} to eliminate unnecessary heap allocations while keeping public APIs unchanged.".into(),
        },
        PromptTemplate {
            id: "unit-tests".into(),
            title: "Edge-Case Unit Test Suite".into(),
            category: "Testing".into(),
            body: "Write deterministic unit tests covering boundary inputs and error paths for {{symbol}}.".into(),
        },
    ]
}

pub fn render_prompt_template(template: &str, params: &HashMap<String, String>) -> String {
    let mut out = template.to_string();
    for (k, v) in params {
        out = out.replace(&format!("{{{{{k}}}}}"), v);
    }
    out
}

/// Formats Visual Redline screen annotations into a crisp structured Vision prompt (Fase 92).
pub fn format_redline_vision_prompt(image_path: &str, annotations: &[RedlineAnnotation]) -> String {
    let mut out = format!("Inspect screenshot `{image_path}` with {} redline callout(s):\n", annotations.len());
    for (i, a) in annotations.iter().enumerate() {
        out.push_str(&format!(
            "{}. Region ({:.0},{:.0} {}x{}px): {}\n",
            i + 1,
            a.x,
            a.y,
            a.w,
            a.h,
            a.note
        ));
    }
    out
}

/// Computes exact WCAG 2.1 contrast ratio from `#RRGGBB` hex colors (Fase 94).
pub fn wcag_contrast_ratio(fg_hex: &str, bg_hex: &str) -> Result<WcagContrastResult, String> {
    let l1 = relative_luminance(parse_hex_rgb(fg_hex)?);
    let l2 = relative_luminance(parse_hex_rgb(bg_hex)?);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    let ratio = (hi + 0.05) / (lo + 0.05);
    Ok(WcagContrastResult {
        ratio,
        passes_aa_normal: ratio >= 4.5,
        passes_aaa_normal: ratio >= 7.0,
        passes_aa_large: ratio >= 3.0,
    })
}

fn parse_hex_rgb(hex_str: &str) -> Result<(u8, u8, u8), String> {
    let h = hex_str.trim().trim_start_matches('#');
    if h.len() < 6 {
        return Err(format!("Invalid hex color: {hex_str}"));
    }
    let r = u8::from_str_radix(&h[0..2], 16).map_err(|e| e.to_string())?;
    let g = u8::from_str_radix(&h[2..4], 16).map_err(|e| e.to_string())?;
    let b = u8::from_str_radix(&h[4..6], 16).map_err(|e| e.to_string())?;
    Ok((r, g, b))
}

fn relative_luminance((r, g, b): (u8, u8, u8)) -> f64 {
    let chan = |c: u8| {
        let s = c as f64 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * chan(r) + 0.7152 * chan(g) + 0.0722 * chan(b)
}

/// Generates a VS Code compatible `.vsix` theme JSON payload from Nakroth palette tokens (Fase 94).
pub fn export_vsix_theme_json(name: &str, bg: &str, fg: &str, accent: &str) -> String {
    serde_json::json!({
        "name": name,
        "type": "dark",
        "colors": {
            "editor.background": bg,
            "editor.foreground": fg,
            "activityBarBadge.background": accent,
            "button.background": accent,
            "focusBorder": accent
        }
    })
    .to_string()
}

/// Validates a multi-language i18n translation matrix for missing keys and `{placeholder}` drift (Fase 95).
pub fn audit_i18n_matrix(
    base_locale: &str,
    catalogs: &HashMap<String, HashMap<String, String>>,
) -> Vec<I18nAuditIssue> {
    let Some(base) = catalogs.get(base_locale) else {
        return Vec::new();
    };
    let rx = Regex::new(r"\{[a-zA-Z0-9_]+\}").ok();
    let extract_ph = |s: &str| -> HashSet<String> {
        rx.as_ref()
            .map(|r| r.find_iter(s).map(|m| m.as_str().to_string()).collect())
            .unwrap_or_default()
    };

    let mut issues = Vec::new();
    for (loc, map) in catalogs {
        if loc == base_locale {
            continue;
        }
        for (k, base_val) in base {
            match map.get(k) {
                None => issues.push(I18nAuditIssue {
                    key: k.clone(),
                    locale: loc.clone(),
                    issue: "Missing translation key".into(),
                }),
                Some(tr) if tr.trim().is_empty() => issues.push(I18nAuditIssue {
                    key: k.clone(),
                    locale: loc.clone(),
                    issue: "Empty translation value".into(),
                }),
                Some(tr) => {
                    let b_ph = extract_ph(base_val);
                    let t_ph = extract_ph(tr);
                    if b_ph != t_ph {
                        issues.push(I18nAuditIssue {
                            key: k.clone(),
                            locale: loc.clone(),
                            issue: format!("Placeholder mismatch: expected {:?}, got {:?}", b_ph, t_ph),
                        });
                    }
                }
            }
        }
    }
    issues
}
