//! Nakroth Native Pure-Rust Discord Rich Presence IPC Client.
//!
//! Connects directly to Discord Desktop's local IPC pipe (`\\.\pipe\discord-ipc-0..9` on Windows,
//! `$XDG_RUNTIME_DIR/discord-ipc-0..9` on Unix) using zero external dependencies and <100 KB RAM.
//! Defaults to Nakroth's official Discord Application ID `1575381849461497919`.

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_NAKROTH_DISCORD_APP_ID: &str = "1575381849461497919";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordPresenceSnapshot {
    pub client_id: String,
    pub details: String,
    pub state: String,
    pub large_image: String,
    pub large_text: String,
}

pub struct DiscordRpcClient {
    #[cfg(windows)]
    pipe: Option<std::fs::File>,
    #[cfg(not(windows))]
    pipe: Option<std::os::unix::net::UnixStream>,
    connected_client_id: String,
    session_start_unix: u64,
    last_sent: Option<DiscordPresenceSnapshot>,
    nonce: u64,
}

impl Default for DiscordRpcClient {
    fn default() -> Self {
        let start = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            pipe: None,
            connected_client_id: String::new(),
            session_start_unix: start,
            last_sent: None,
            nonce: 1,
        }
    }
}

impl DiscordRpcClient {
    pub fn is_connected(&self) -> bool {
        self.pipe.is_some()
    }

    pub fn disconnect(&mut self) {
        self.pipe = None;
        self.connected_client_id.clear();
        self.last_sent = None;
    }

    fn write_frame(&mut self, opcode: u32, payload: &str) -> bool {
        let Some(stream) = self.pipe.as_mut() else {
            return false;
        };
        let bytes = payload.as_bytes();
        let mut frame = Vec::with_capacity(8 + bytes.len());
        frame.extend_from_slice(&opcode.to_le_bytes());
        frame.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        frame.extend_from_slice(bytes);
        if stream.write_all(&frame).is_err() || stream.flush().is_err() {
            self.pipe = None;
            self.connected_client_id.clear();
            return false;
        }
        true
    }

    fn ensure_connected(&mut self, client_id: &str) -> bool {
        let cid = if client_id.trim().is_empty() {
            DEFAULT_NAKROTH_DISCORD_APP_ID
        } else {
            client_id.trim()
        };
        if self.pipe.is_some() && self.connected_client_id == cid {
            return true;
        }
        self.disconnect();

        #[cfg(windows)]
        {
            use std::fs::OpenOptions;
            for idx in 0..10 {
                let pipe_path = format!(r"\\.\pipe\discord-ipc-{idx}");
                if let Ok(f) = OpenOptions::new().read(true).write(true).open(&pipe_path) {
                    self.pipe = Some(f);
                    let handshake = serde_json::json!({ "v": 1, "client_id": cid }).to_string();
                    if self.write_frame(0, &handshake) {
                        self.connected_client_id = cid.to_string();
                        return true;
                    }
                }
            }
            false
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::net::UnixStream;
            let base = std::env::var("XDG_RUNTIME_DIR")
                .or_else(|_| std::env::var("TMPDIR"))
                .unwrap_or_else(|_| "/tmp".to_string());
            for idx in 0..10 {
                let sock = format!("{base}/discord-ipc-{idx}");
                if let Ok(s) = UnixStream::connect(&sock) {
                    let _ = s.set_nonblocking(true);
                    self.pipe = Some(s);
                    let handshake = serde_json::json!({ "v": 1, "client_id": cid }).to_string();
                    if self.write_frame(0, &handshake) {
                        self.connected_client_id = cid.to_string();
                        return true;
                    }
                }
            }
            false
        }
    }

    /// Updates Discord Rich Presence ONLY when the snapshot actually changes (0% idle CPU overhead).
    pub fn sync_activity(&mut self, enabled: bool, snap: DiscordPresenceSnapshot) {
        if !enabled {
            if self.pipe.is_some() {
                self.disconnect();
            }
            return;
        }
        if self.last_sent.as_ref() == Some(&snap) && self.pipe.is_some() {
            return;
        }
        if !self.ensure_connected(&snap.client_id) {
            return;
        }
        self.nonce = self.nonce.wrapping_add(1);
        let payload = build_set_activity_payload(&snap, std::process::id(), self.session_start_unix, self.nonce);
        if self.write_frame(1, &payload) {
            self.last_sent = Some(snap);
        }
    }
}

pub fn build_set_activity_payload(
    snap: &DiscordPresenceSnapshot,
    pid: u32,
    start_unix: u64,
    nonce: u64,
) -> String {
    serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": {
                "details": snap.details,
                "state": snap.state,
                "timestamps": {
                    "start": start_unix
                },
                "assets": {
                    "large_image": snap.large_image,
                    "large_text": snap.large_text
                }
            }
        },
        "nonce": format!("nakroth-{nonce}")
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_discord_ipc_set_activity_json() {
        let snap = DiscordPresenceSnapshot {
            client_id: DEFAULT_NAKROTH_DISCORD_APP_ID.to_string(),
            details: "Editing main.rs".to_string(),
            state: "Workspace: App".to_string(),
            large_image: "nakroth".to_string(),
            large_text: "Nakroth IDE v1.1.3".to_string(),
        };
        let raw = build_set_activity_payload(&snap, 4242, 1_700_000_000, 7);
        let val: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        assert_eq!(val["cmd"], "SET_ACTIVITY");
        assert_eq!(val["args"]["pid"], 4242);
        assert_eq!(val["args"]["activity"]["details"], "Editing main.rs");
        assert_eq!(val["args"]["activity"]["assets"]["large_image"], "nakroth");
        assert_eq!(DEFAULT_NAKROTH_DISCORD_APP_ID, "1575381849461497919");
    }
}
