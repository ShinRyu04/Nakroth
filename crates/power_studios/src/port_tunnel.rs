use crate::http_studio::hidden_cmd;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TunnelKind {
    SshLocalForward,
    SshRemoteForward,
    CloudflaredQuick,
    NgrokHttp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortTunnelSpec {
    pub id: String,
    pub kind: TunnelKind,
    pub local_port: u16,
    pub remote_host: String,
    pub remote_port: u16,
    pub status: String,
    pub public_url: Option<String>,
    pub command_preview: String,
}

pub fn build_tunnel_command(
    kind: TunnelKind,
    local_port: u16,
    remote_host: &str,
    remote_port: u16,
) -> String {
    match kind {
        TunnelKind::SshLocalForward => format!(
            "ssh -N -L 127.0.0.1:{local_port}:127.0.0.1:{remote_port} {remote_host}"
        ),
        TunnelKind::SshRemoteForward => format!(
            "ssh -N -R {remote_port}:127.0.0.1:{local_port} {remote_host}"
        ),
        TunnelKind::CloudflaredQuick => {
            format!("cloudflared tunnel --url http://127.0.0.1:{local_port}")
        }
        TunnelKind::NgrokHttp => format!("ngrok http {local_port}"),
    }
}

pub fn detect_tunnel_tools() -> Vec<(&'static str, bool)> {
    let check = |bin: &str| {
        hidden_cmd(bin)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    };
    vec![
        ("ssh", check("ssh")),
        ("cloudflared", check("cloudflared")),
        ("ngrok", check("ngrok")),
    ]
}
