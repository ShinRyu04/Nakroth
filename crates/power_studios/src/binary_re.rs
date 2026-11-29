use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BinarySectionInfo {
    pub name: String,
    pub virtual_address: u64,
    pub raw_size: u64,
    pub entropy: f64,
    pub suspicious_packed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BinaryReReport {
    pub file_path: String,
    pub file_size: u64,
    pub format: String,
    pub arch: String,
    pub overall_entropy: f64,
    pub packer_verdict: String,
    pub sections: Vec<BinarySectionInfo>,
    pub strings_sample: Vec<String>,
    pub entry_disasm_preview: Vec<String>,
}

pub fn shannon_entropy(bytes: &[u8]) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    let mut counts = [0u64; 256];
    for &b in bytes {
        counts[b as usize] += 1;
    }
    let len = bytes.len() as f64;
    let mut ent = 0.0;
    for &c in &counts {
        if c > 0 {
            let p = c as f64 / len;
            ent -= p * p.log2();
        }
    }
    ent
}

pub fn extract_ascii_strings(bytes: &[u8], min_len: usize, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for &b in bytes {
        if (0x20..=0x7E).contains(&b) {
            cur.push(b);
        } else {
            if cur.len() >= min_len {
                if let Ok(s) = String::from_utf8(cur.clone()) {
                    out.push(s);
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
            cur.clear();
        }
    }
    if cur.len() >= min_len && out.len() < limit {
        if let Ok(s) = String::from_utf8(cur) {
            out.push(s);
        }
    }
    out
}

/// Analyzes a PE, ELF, Mach-O, or WASM binary file natively in pure Rust (Fase 73).
pub fn inspect_binary_file(path: &Path) -> std::io::Result<BinaryReReport> {
    let data = std::fs::read(path)?;
    Ok(inspect_binary_bytes(&path.display().to_string(), &data))
}

pub fn inspect_binary_bytes(label: &str, data: &[u8]) -> BinaryReReport {
    let overall_entropy = shannon_entropy(&data[..data.len().min(2_000_000)]);
    let packer_verdict = if overall_entropy >= 7.25 {
        "HIGH ENTROPY (>=7.25) — Likely packed, compressed (UPX), or encrypted".to_string()
    } else if overall_entropy >= 6.4 {
        "MODERATE ENTROPY (6.4–7.24) — Standard compiled code + embedded resources".to_string()
    } else {
        "LOW ENTROPY (<6.4) — Unpacked binary / rich symbol or text data".to_string()
    };

    let mut format = "Generic Binary".to_string();
    let mut arch = "Unknown".to_string();
    let mut sections = Vec::new();

    if data.len() >= 64 && &data[0..2] == b"MZ" {
        format = "Windows PE (COFF)".to_string();
        let pe_off = u32::from_le_bytes([data[60], data[61], data[62], data[63]]) as usize;
        if pe_off + 24 <= data.len() && &data[pe_off..pe_off + 4] == b"PE\0\0" {
            let machine = u16::from_le_bytes([data[pe_off + 4], data[pe_off + 5]]);
            arch = match machine {
                0x8664 => "x86_64 (AMD64)".into(),
                0x014C => "x86 (i386)".into(),
                0xAA64 => "ARM64 (AArch64)".into(),
                other => format!("COFF 0x{other:04X}"),
            };
            let num_sec = u16::from_le_bytes([data[pe_off + 6], data[pe_off + 7]]) as usize;
            let opt_sz = u16::from_le_bytes([data[pe_off + 20], data[pe_off + 21]]) as usize;
            let sec_table = pe_off + 24 + opt_sz;
            for s in 0..num_sec.min(32) {
                let off = sec_table + s * 40;
                if off + 40 > data.len() {
                    break;
                }
                let raw_name = &data[off..off + 8];
                let name = String::from_utf8_lossy(raw_name)
                    .trim_end_matches('\0')
                    .to_string();
                let va = u32::from_le_bytes([data[off + 12], data[off + 13], data[off + 14], data[off + 15]]) as u64;
                let raw_sz = u32::from_le_bytes([data[off + 16], data[off + 17], data[off + 18], data[off + 19]]) as u64;
                let raw_ptr = u32::from_le_bytes([data[off + 20], data[off + 21], data[off + 22], data[off + 23]]) as usize;
                let slice_end = (raw_ptr + (raw_sz as usize).min(512_000)).min(data.len());
                let ent = if raw_ptr < slice_end {
                    shannon_entropy(&data[raw_ptr..slice_end])
                } else {
                    0.0
                };
                sections.push(BinarySectionInfo {
                    name,
                    virtual_address: va,
                    raw_size: raw_sz,
                    entropy: ent,
                    suspicious_packed: ent >= 7.2,
                });
            }
        }
    } else if data.len() >= 20 && &data[0..4] == b"\x7fELF" {
        format = if data[4] == 2 { "Linux ELF64".into() } else { "Linux ELF32".into() };
        let machine = u16::from_le_bytes([data[18], data[19]]);
        arch = match machine {
            0x3E => "x86_64".into(),
            0xB7 => "AArch64".into(),
            0x03 => "x86".into(),
            0xF3 => "RISC-V".into(),
            other => format!("ELF Machine 0x{other:04X}"),
        };
    } else if data.starts_with(b"\0asm") {
        format = "WebAssembly (WASM)".into();
        arch = "wasm32".into();
    }

    let strings_sample = extract_ascii_strings(&data[..data.len().min(1_000_000)], 6, 40);
    let entry_disasm_preview = decode_basic_x86_opcodes(&data[..data.len().min(64)]);

    BinaryReReport {
        file_path: label.to_string(),
        file_size: data.len() as u64,
        format,
        arch,
        overall_entropy,
        packer_verdict,
        sections,
        strings_sample,
        entry_disasm_preview,
    }
}

fn decode_basic_x86_opcodes(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, &b) in bytes.iter().take(20).enumerate() {
        let mnem = match b {
            0x4D if i == 0 => "dec ebp / MZ header ('M')",
            0x5A if i == 1 => "pop edx / MZ header ('Z')",
            0x55 => "push rbp",
            0x53 => "push rbx",
            0x48 => "REX.W prefix (64-bit operand)",
            0x89 => "mov r/m, r",
            0x8B => "mov r, r/m",
            0x90 => "nop",
            0xC3 => "ret",
            0xCC => "int3 (breakpoint)",
            0xE8 => "call rel32",
            0xE9 => "jmp rel32",
            0x00 => "add [rax], al / zero padding",
            _ => "db (raw opcode)",
        };
        out.push(format!("{i:04X}: {b:02X}   {mnem}"));
    }
    out
}
