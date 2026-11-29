use encoding_rs::{SHIFT_JIS, UTF_16BE, UTF_16LE, UTF_8, WINDOWS_1252};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FileEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
    ShiftJis,
}

impl FileEncoding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Windows1252 => "Windows-1252",
            Self::ShiftJis => "Shift-JIS",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LineEnding {
    Lf,
    CrLf,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
        }
    }
}

pub struct DecodedText {
    pub text: String,
    pub encoding: FileEncoding,
    pub has_bom: bool,
    pub line_ending: LineEnding,
}

pub fn detect_line_ending(text: &str) -> LineEnding {
    let sample_end = text.floor_char_boundary(text.len().min(8192));
    let sample = &text[..sample_end];
    let crlf = sample.matches("\r\n").count();
    let lf = sample.matches('\n').count().saturating_sub(crlf);
    if crlf > lf {
        LineEnding::CrLf
    } else if lf > 0 {
        LineEnding::Lf
    } else {
        #[cfg(target_os = "windows")]
        {
            LineEnding::CrLf
        }
        #[cfg(not(target_os = "windows"))]
        {
            LineEnding::Lf
        }
    }
}

pub fn decode_bytes(raw: &[u8]) -> DecodedText {
    let (encoding, has_bom, body) = if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        (FileEncoding::Utf8, true, &raw[3..])
    } else if raw.starts_with(&[0xFF, 0xFE]) {
        (FileEncoding::Utf16Le, true, &raw[2..])
    } else if raw.starts_with(&[0xFE, 0xFF]) {
        (FileEncoding::Utf16Be, true, &raw[2..])
    } else if std::str::from_utf8(raw).is_ok() {
        (FileEncoding::Utf8, false, raw)
    } else {
        // Heuristic: try Shift-JIS if valid multi-byte Shift-JIS sequences exist, else Windows-1252
        let (_, had_sjis_err) = SHIFT_JIS.decode_without_bom_handling(raw);
        if !had_sjis_err && looks_like_shift_jis(raw) {
            (FileEncoding::ShiftJis, false, raw)
        } else {
            (FileEncoding::Windows1252, false, raw)
        }
    };

    let decoded = match encoding {
        FileEncoding::Utf8 => {
            let (cow, _) = UTF_8.decode_without_bom_handling(body);
            cow.into_owned()
        }
        FileEncoding::Utf16Le => {
            let (cow, _) = UTF_16LE.decode_without_bom_handling(body);
            cow.into_owned()
        }
        FileEncoding::Utf16Be => {
            let (cow, _) = UTF_16BE.decode_without_bom_handling(body);
            cow.into_owned()
        }
        FileEncoding::Windows1252 => {
            let (cow, _) = WINDOWS_1252.decode_without_bom_handling(body);
            cow.into_owned()
        }
        FileEncoding::ShiftJis => {
            let (cow, _) = SHIFT_JIS.decode_without_bom_handling(body);
            cow.into_owned()
        }
    };

    let line_ending = detect_line_ending(&decoded);
    // Normalize internal rope representation to LF while preserving original LineEnding metadata
    let normalized = decoded.replace("\r\n", "\n");
    DecodedText {
        text: normalized,
        encoding,
        has_bom,
        line_ending,
    }
}

pub fn encode_bytes(text_lf: &str, encoding: FileEncoding, has_bom: bool, eol: LineEnding) -> Vec<u8> {
    let text = match eol {
        LineEnding::Lf => text_lf.to_string(),
        LineEnding::CrLf => text_lf.replace('\n', "\r\n"),
    };
    let mut out = Vec::with_capacity(text.len() + 4);
    match encoding {
        FileEncoding::Utf8 => {
            if has_bom {
                out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            }
            out.extend_from_slice(text.as_bytes());
        }
        FileEncoding::Utf16Le => {
            if has_bom {
                out.extend_from_slice(&[0xFF, 0xFE]);
            }
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
        }
        FileEncoding::Utf16Be => {
            if has_bom {
                out.extend_from_slice(&[0xFE, 0xFF]);
            }
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_be_bytes());
            }
        }
        FileEncoding::Windows1252 => {
            let (cow, _, _) = WINDOWS_1252.encode(&text);
            out.extend_from_slice(&cow);
        }
        FileEncoding::ShiftJis => {
            let (cow, _, _) = SHIFT_JIS.encode(&text);
            out.extend_from_slice(&cow);
        }
    }
    out
}

fn looks_like_shift_jis(bytes: &[u8]) -> bool {
    let mut i = 0;
    let mut pairs = 0usize;
    while i + 1 < bytes.len() {
        let b1 = bytes[i];
        let b2 = bytes[i + 1];
        if ((0x81..=0x9F).contains(&b1) || (0xE0..=0xEF).contains(&b1))
            && ((0x40..=0x7E).contains(&b2) || (0x80..=0xFC).contains(&b2))
        {
            pairs += 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    pairs > 0
}
