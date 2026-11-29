use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BinaryFormatKind {
    WindowsPe,
    LinuxElf,
    MachO,
    WebAssembly,
    GenericBinary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HexRow {
    pub offset: u64,
    pub bytes: Vec<u8>,
    pub ascii: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ByteDataInspector {
    pub u8_val: u8,
    pub i8_val: i8,
    pub u16_le: Option<u16>,
    pub u32_le: Option<u32>,
    pub u64_le: Option<u64>,
    pub f32_le: Option<f32>,
}

pub fn detect_binary_format(header: &[u8]) -> BinaryFormatKind {
    if header.starts_with(b"MZ") {
        BinaryFormatKind::WindowsPe
    } else if header.starts_with(b"\x7fELF") {
        BinaryFormatKind::LinuxElf
    } else if header.starts_with(b"\0asm") {
        BinaryFormatKind::WebAssembly
    } else if header.len() >= 4
        && matches!(
            &header[0..4],
            [0xFE, 0xED, 0xFA, 0xCE]
                | [0xFE, 0xED, 0xFA, 0xCF]
                | [0xCE, 0xFA, 0xED, 0xFE]
                | [0xCF, 0xFA, 0xED, 0xFE]
        )
    {
        BinaryFormatKind::MachO
    } else {
        BinaryFormatKind::GenericBinary
    }
}

pub fn read_hex_window(path: &Path, start_offset: u64, row_count: usize) -> std::io::Result<Vec<HexRow>> {
    let mut f = File::open(path)?;
    f.seek(SeekFrom::Start(start_offset))?;
    let mut buf = vec![0u8; row_count * 16];
    let n = f.read(&mut buf)?;
    buf.truncate(n);

    let mut rows = Vec::new();
    for (idx, chunk) in buf.chunks(16).enumerate() {
        let ascii: String = chunk
            .iter()
            .map(|&b| if (0x20..=0x7E).contains(&b) { b as char } else { '.' })
            .collect();
        rows.push(HexRow {
            offset: start_offset + (idx as u64) * 16,
            bytes: chunk.to_vec(),
            ascii,
        });
    }
    Ok(rows)
}

pub fn inspect_bytes_at(slice: &[u8]) -> Option<ByteDataInspector> {
    let first = *slice.first()?;
    Some(ByteDataInspector {
        u8_val: first,
        i8_val: first as i8,
        u16_le: slice.get(0..2).map(|b| u16::from_le_bytes([b[0], b[1]])),
        u32_le: slice.get(0..4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        u64_le: slice
            .get(0..8)
            .map(|b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])),
        f32_le: slice.get(0..4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
    })
}

/// Parses either a hex byte sequence (`4D 5A 90`) or raw ASCII pattern and returns matching file offsets (Fase 62).
pub fn search_hex_or_ascii(path: &Path, query: &str, max_hits: usize) -> std::io::Result<Vec<u64>> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let hex_tokens: Vec<&str> = q.split_whitespace().collect();
    let parsed_hex: Option<Vec<u8>> = if !hex_tokens.is_empty()
        && hex_tokens
            .iter()
            .all(|t| t.len() == 2 && t.chars().all(|c| c.is_ascii_hexdigit()))
    {
        hex_tokens
            .iter()
            .map(|t| u8::from_str_radix(t, 16).ok())
            .collect()
    } else {
        None
    };
    let needle = parsed_hex.unwrap_or_else(|| q.as_bytes().to_vec());
    if needle.is_empty() {
        return Ok(Vec::new());
    }
    let data = std::fs::read(path)?;
    let mut hits = Vec::new();
    if data.len() >= needle.len() {
        for i in 0..=(data.len() - needle.len()) {
            if &data[i..i + needle.len()] == needle.as_slice() {
                hits.push(i as u64);
                if hits.len() >= max_hits {
                    break;
                }
            }
        }
    }
    Ok(hits)
}

/// Patches raw bytes at `offset` in-place (Fase 62 Hex Byte Patcher).
pub fn patch_bytes_at(path: &Path, offset: u64, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
    f.seek(SeekFrom::Start(offset))?;
    f.write_all(bytes)?;
    f.flush()
}
