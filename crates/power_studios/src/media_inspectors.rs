use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShaderInspection {
    pub language: String,
    pub uniforms: Vec<String>,
    pub entry_points: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WavWaveformInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub duration_ms: u64,
    pub rms_bars: Vec<f32>, // 32 normalized bars 0.0..=1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontSvgReport {
    pub kind: String,
    pub summary: String,
    pub details: Vec<String>,
}

/// Inspects `.hlsl`, `.wgsl`, or `.glsl` shaders for uniforms, entry points & common bugs (Fase 88).
pub fn inspect_shader_source(ext: &str, src: &str) -> ShaderInspection {
    let language = match ext.to_ascii_lowercase().as_str() {
        "wgsl" => "WGSL (WebGPU)",
        "hlsl" => "HLSL (DirectX)",
        _ => "GLSL (OpenGL/Vulkan)",
    }
    .to_string();
    let mut uniforms = Vec::new();
    let mut entry_points = Vec::new();
    let mut warnings = Vec::new();

    if let Ok(rx) = Regex::new(r"(?m)uniform\s+\w+\s+(\w+)|var<uniform>\s+(\w+)") {
        for cap in rx.captures_iter(src) {
            if let Some(m) = cap.get(1).or_else(|| cap.get(2)) {
                uniforms.push(m.as_str().to_string());
            }
        }
    }
    for ep in ["main", "vs_main", "fs_main", "cs_main", "VSMain", "PSMain"] {
        if src.contains(ep) {
            entry_points.push(ep.to_string());
        }
    }
    if src.contains("pow(") && !src.contains("max(") {
        warnings.push("Unclamped `pow(x, y)` may produce NaN on negative inputs — clamp with `max(x, 0.0)`.".into());
    }
    ShaderInspection {
        language,
        uniforms,
        entry_points,
        warnings,
    }
}

/// Parses a RIFF PCM `.wav` file into metadata + 32 normalized RMS waveform bars (Fase 89).
pub fn inspect_wav_waveform(bytes: &[u8]) -> Result<WavWaveformInfo, String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Not a valid RIFF WAVE file".into());
    }
    let channels = u16::from_le_bytes([bytes[22], bytes[23]]).max(1);
    let sample_rate = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]).max(1);
    let bits_per_sample = u16::from_le_bytes([bytes[34], bytes[35]]).max(8);

    // Locate `data` chunk
    let mut pos = 12usize;
    let mut pcm: &[u8] = &[];
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let sz = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
        pos += 8;
        if id == b"data" {
            pcm = &bytes[pos..(pos + sz).min(bytes.len())];
            break;
        }
        pos = pos.saturating_add(sz);
    }
    let bytes_per_frame = (channels as usize) * ((bits_per_sample as usize) / 8).max(1);
    let total_frames = pcm.len() / bytes_per_frame.max(1);
    let duration_ms = ((total_frames as u64) * 1000) / (sample_rate as u64);

    let bar_count = 32usize;
    let mut rms_bars = Vec::with_capacity(bar_count);
    let chunk_sz = (pcm.len() / bar_count).max(2);
    for b in 0..bar_count {
        let start = b * chunk_sz;
        let end = ((b + 1) * chunk_sz).min(pcm.len());
        if start >= end {
            rms_bars.push(0.0);
            continue;
        }
        let slice = &pcm[start..end];
        let mut sum_sq = 0.0f64;
        let mut cnt = 0usize;
        if bits_per_sample == 16 {
            for pair in slice.chunks_exact(2) {
                let s = i16::from_le_bytes([pair[0], pair[1]]) as f64 / 32768.0;
                sum_sq += s * s;
                cnt += 1;
            }
        } else {
            for &v in slice {
                let s = (v as f64 - 128.0) / 128.0;
                sum_sq += s * s;
                cnt += 1;
            }
        }
        let rms = if cnt > 0 { (sum_sq / cnt as f64).sqrt() as f32 } else { 0.0 };
        rms_bars.push(rms.clamp(0.0, 1.0));
    }

    Ok(WavWaveformInfo {
        sample_rate,
        channels,
        bits_per_sample,
        duration_ms,
        rms_bars,
    })
}

/// Inspects a TrueType/OpenType font file or an SVG vector file (Fase 90).
pub fn inspect_font_or_svg(path: &Path) -> Result<FontSvgReport, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "svg" {
        let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let path_count = raw.matches("<path").count();
        let circle_count = raw.matches("<circle").count();
        let rect_count = raw.matches("<rect").count();
        let vb = Regex::new(r#"viewBox\s*=\s*["']([^"']+)["']"#)
            .ok()
            .and_then(|r| r.captures(&raw))
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_else(|| "unspecified".into());
        return Ok(FontSvgReport {
            kind: "SVG Vector".into(),
            summary: format!("viewBox=\"{vb}\" · {path_count} paths, {circle_count} circles, {rect_count} rects"),
            details: vec![
                format!("File size: {} bytes", raw.len()),
                format!("Vector primitives: {}", path_count + circle_count + rect_count),
            ],
        });
    }
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    if data.len() < 12 {
        return Err("File too small to be TTF/OTF font".into());
    }
    let sfnt = &data[0..4];
    let kind = if sfnt == b"OTTO" {
        "OpenType CFF (OTF)"
    } else if sfnt == [0x00, 0x01, 0x00, 0x00] || sfnt == b"true" {
        "TrueType (TTF)"
    } else {
        "Font Binary"
    };
    let num_tables = u16::from_be_bytes([data[4], data[5]]) as usize;
    let mut tables = Vec::new();
    for i in 0..num_tables.min(24) {
        let off = 12 + i * 16;
        if off + 4 <= data.len() {
            tables.push(String::from_utf8_lossy(&data[off..off + 4]).into_owned());
        }
    }
    Ok(FontSvgReport {
        kind: kind.into(),
        summary: format!("{num_tables} SFNT tables · {} KB", data.len() / 1024),
        details: vec![format!("Tables: {}", tables.join(", "))],
    })
}
