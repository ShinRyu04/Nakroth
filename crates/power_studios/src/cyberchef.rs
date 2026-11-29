use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedJwt {
    pub header_json: String,
    pub payload_json: String,
    pub signature_b64: String,
    pub exp_status: String,
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_TABLE[((n >> 18) & 63) as usize] as char);
        out.push(B64_TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64_TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let clean: String = input
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    let mut vals = Vec::with_capacity(clean.len());
    for b in clean.bytes() {
        if b == b'=' {
            continue;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(format!("Invalid base64 byte: 0x{b:02x}")),
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        if chunk.len() >= 2 {
            out.push((chunk[0] << 2) | (chunk[1] >> 4));
        }
        if chunk.len() >= 3 {
            out.push((chunk[1] << 4) | (chunk[2] >> 2));
        }
        if chunk.len() >= 4 {
            out.push((chunk[2] << 6) | chunk[3]);
        }
    }
    Ok(out)
}

pub fn url_encode(input: &str) -> String {
    let mut out = String::new();
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""),
                16,
            ) {
                out.push(v);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn sha256_hex(input: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input);
    hex::encode(hasher.finalize())
}

pub fn decode_jwt(token: &str) -> Result<DecodedJwt, String> {
    let parts: Vec<&str> = token.trim().split('.').collect();
    if parts.len() < 2 {
        return Err("Invalid JWT: expected header.payload.signature".into());
    }
    let h_bytes = base64_decode(parts[0])?;
    let p_bytes = base64_decode(parts[1])?;
    let h_val: Value = serde_json::from_slice(&h_bytes).map_err(|e| e.to_string())?;
    let p_val: Value = serde_json::from_slice(&p_bytes).map_err(|e| e.to_string())?;
    let exp_status = if let Some(exp) = p_val.get("exp").and_then(|v| v.as_i64()) {
        let now = chrono::Utc::now().timestamp();
        if exp < now {
            format!("EXPIRED ({}s ago)", now - exp)
        } else {
            format!("VALID (expires in {}s)", exp - now)
        }
    } else {
        "No `exp` claim".into()
    };
    Ok(DecodedJwt {
        header_json: serde_json::to_string_pretty(&h_val).unwrap_or_default(),
        payload_json: serde_json::to_string_pretty(&p_val).unwrap_or_default(),
        signature_b64: parts.get(2).copied().unwrap_or("").to_string(),
        exp_status,
    })
}

pub fn test_regex_matches(pattern: &str, haystack: &str) -> Result<Vec<String>, String> {
    let rx = Regex::new(pattern).map_err(|e| e.to_string())?;
    Ok(rx
        .find_iter(haystack)
        .take(50)
        .map(|m| format!("[{}..{}] {}", m.start(), m.end(), m.as_str()))
        .collect())
}

/// Converts a JSON object sample into clean Rust `#[derive(Debug, Clone, Serialize, Deserialize)]` structs.
pub fn json_to_rust_struct(struct_name: &str, json_src: &str) -> Result<String, String> {
    let val: Value = serde_json::from_str(json_src).map_err(|e| e.to_string())?;
    let obj = val
        .as_object()
        .ok_or_else(|| "Root JSON value must be an object".to_string())?;
    let mut out = format!(
        "#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]\npub struct {struct_name} {{\n"
    );
    for (k, v) in obj {
        let rust_ty = match v {
            Value::Null => "Option<serde_json::Value>",
            Value::Bool(_) => "bool",
            Value::Number(n) if n.is_i64() => "i64",
            Value::Number(n) if n.is_u64() => "u64",
            Value::Number(_) => "f64",
            Value::String(_) => "String",
            Value::Array(arr) => match arr.first() {
                Some(Value::String(_)) => "Vec<String>",
                Some(Value::Number(n)) if n.is_i64() => "Vec<i64>",
                Some(Value::Number(_)) => "Vec<f64>",
                Some(Value::Bool(_)) => "Vec<bool>",
                _ => "Vec<serde_json::Value>",
            },
            Value::Object(_) => "serde_json::Value",
        };
        let field = k.replace('-', "_");
        if field != *k {
            out.push_str(&format!("    #[serde(rename = \"{k}\")]\n"));
        }
        out.push_str(&format!("    pub {field}: {rust_ty},\n"));
    }
    out.push_str("}\n");
    Ok(out)
}
