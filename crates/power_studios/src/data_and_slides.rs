use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartType {
    Bar,
    Line,
    Area,
    Scatter,
    Pie,
    Histogram,
    Heatmap,
}

impl ChartType {
    pub fn all_7() -> &'static [Self] {
        &[
            Self::Bar,
            Self::Line,
            Self::Area,
            Self::Scatter,
            Self::Pie,
            Self::Histogram,
            Self::Heatmap,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnStats {
    pub name: String,
    pub count: usize,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub normalized_values: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdrRecord {
    pub id: String,
    pub title: String,
    pub status: String, // Proposed | Accepted | Superseded
    pub context: String,
    pub decision: String,
    pub date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresentationSlide {
    pub index: usize,
    pub title: String,
    pub body_lines: Vec<String>,
    pub speaker_notes: String,
}

/// Computes DataFrame statistics & normalized 0..1 values for all 7 GPU chart types (Fase 100).
pub fn compute_series_stats(name: &str, values: &[f64]) -> ColumnStats {
    if values.is_empty() {
        return ColumnStats {
            name: name.to_string(),
            count: 0,
            min: 0.0,
            max: 0.0,
            mean: 0.0,
            normalized_values: Vec::new(),
        };
    }
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let span = (max - min).abs().max(1e-9);
    let normalized_values = values
        .iter()
        .map(|&v| ((v - min) / span).clamp(0.0, 1.0) as f32)
        .collect();
    ColumnStats {
        name: name.to_string(),
        count: values.len(),
        min,
        max,
        mean,
        normalized_values,
    }
}

/// Exports Architecture Decision Records (ADR) ledger to clean Markdown (Fase 103).
pub fn export_adr_markdown(records: &[AdrRecord]) -> String {
    let mut out = String::from("# Architecture Decision Records (ADR)\n\n");
    for r in records {
        out.push_str(&format!(
            "## {}: {} [{}]\n- **Date**: {}\n- **Context**: {}\n- **Decision**: {}\n\n",
            r.id, r.title, r.status, r.date, r.context, r.decision
        ));
    }
    out
}

/// Splits a Markdown or `.flux` presentation document on `---` into slides + speaker notes (Fase 104).
pub fn parse_slide_deck(src: &str) -> Vec<PresentationSlide> {
    let mut slides = Vec::new();
    for (idx, chunk) in src.split("\n---\n").enumerate() {
        let mut title = format!("Slide {}", idx + 1);
        let mut body_lines = Vec::new();
        let mut speaker_notes = String::new();
        for line in chunk.lines() {
            let t = line.trim();
            if let Some(note) = t.strip_prefix("<!-- notes:").and_then(|s| s.strip_suffix("-->")) {
                speaker_notes = note.trim().to_string();
            } else if let Some(h) = t.strip_prefix("# ").or_else(|| t.strip_prefix("## ")) {
                title = h.trim().to_string();
            } else if !t.is_empty() {
                body_lines.push(line.to_string());
            }
        }
        slides.push(PresentationSlide {
            index: idx,
            title,
            body_lines,
            speaker_notes,
        });
    }
    slides
}

/// Evaluates simple live scratchpad expressions (`2 + 3 * 4`, `1024 / 8`) safely without `eval` (Fase 107).
pub fn evaluate_scratchpad_line(expr: &str) -> Option<f64> {
    let tokens = tokenize_math(expr)?;
    let mut pos = 0usize;
    let val = parse_add_sub(&tokens, &mut pos)?;
    if pos == tokens.len() && val.is_finite() {
        Some(val)
    } else {
        None
    }
}

#[derive(Debug, Clone)]
enum MathTok {
    Num(f64),
    Op(char),
    LParen,
    RParen,
}

fn tokenize_math(s: &str) -> Option<Vec<MathTok>> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num: f64 = chars[start..i].iter().collect::<String>().parse().ok()?;
            out.push(MathTok::Num(num));
        } else if matches!(c, '+' | '-' | '*' | '/') {
            out.push(MathTok::Op(c));
            i += 1;
        } else if c == '(' {
            out.push(MathTok::LParen);
            i += 1;
        } else if c == ')' {
            out.push(MathTok::RParen);
            i += 1;
        } else {
            return None;
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

fn parse_add_sub(toks: &[MathTok], pos: &mut usize) -> Option<f64> {
    let mut lhs = parse_mul_div(toks, pos)?;
    while let Some(MathTok::Op(op @ ('+' | '-'))) = toks.get(*pos) {
        let op = *op;
        *pos += 1;
        let rhs = parse_mul_div(toks, pos)?;
        lhs = if op == '+' { lhs + rhs } else { lhs - rhs };
    }
    Some(lhs)
}

fn parse_mul_div(toks: &[MathTok], pos: &mut usize) -> Option<f64> {
    let mut lhs = parse_atom(toks, pos)?;
    while let Some(MathTok::Op(op @ ('*' | '/'))) = toks.get(*pos) {
        let op = *op;
        *pos += 1;
        let rhs = parse_atom(toks, pos)?;
        if op == '/' && rhs.abs() < 1e-12 {
            return None;
        }
        lhs = if op == '*' { lhs * rhs } else { lhs / rhs };
    }
    Some(lhs)
}

fn parse_atom(toks: &[MathTok], pos: &mut usize) -> Option<f64> {
    match toks.get(*pos)? {
        MathTok::Num(n) => {
            *pos += 1;
            Some(*n)
        }
        MathTok::LParen => {
            *pos += 1;
            let v = parse_add_sub(toks, pos)?;
            if matches!(toks.get(*pos), Some(MathTok::RParen)) {
                *pos += 1;
                Some(v)
            } else {
                None
            }
        }
        MathTok::Op('-') => {
            *pos += 1;
            Some(-parse_atom(toks, pos)?)
        }
        _ => None,
    }
}
