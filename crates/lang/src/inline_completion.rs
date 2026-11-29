use crate::LanguageId;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::process::{Command, Stdio};

/// Built-in + external formatter pipeline (JSON native, Rust via rustfmt, fallback passthrough).
pub fn format_document(lang: LanguageId, source: &str) -> Result<String> {
    match lang {
        LanguageId::Json => {
            let val: serde_json::Value = serde_json::from_str(source)?;
            Ok(format!("{}\n", serde_json::to_string_pretty(&val)?))
        }
        LanguageId::Rust => {
            let mut cmd = Command::new("rustfmt");
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if let Ok(mut child) = cmd
                .args(["--edition", "2021"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(source.as_bytes());
                }
                if let Ok(output) = child.wait_with_output() {
                    if output.status.success() {
                        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
                    }
                }
            }
            Ok(source.to_string())
        }
        _ => Ok(source.to_string()),
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GhostTextSuggestion {
    pub anchor_offset: usize,
    pub text: String,
    pub provider: String,
}

impl GhostTextSuggestion {
    /// Accepts the entire ghost suggestion (`Tab`).
    pub fn accept_all(&mut self) -> String {
        std::mem::take(&mut self.text)
    }

    /// Accepts one word (`Ctrl+Right`) and keeps the remainder as ghost text.
    pub fn accept_next_word(&mut self) -> String {
        if self.text.is_empty() {
            return String::new();
        }
        let mut split_at = self.text.len();
        let mut seen_word = false;
        for (idx, ch) in self.text.char_indices() {
            if ch.is_alphanumeric() || ch == '_' {
                seen_word = true;
            } else if seen_word {
                split_at = idx;
                break;
            }
        }
        let taken = self.text[..split_at].to_string();
        self.text = self.text[split_at..].to_string();
        self.anchor_offset += taken.len();
        taken
    }
}
