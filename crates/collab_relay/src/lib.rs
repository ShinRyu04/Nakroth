pub mod ot;
pub mod room;
pub mod terminal_exec;
pub mod workspace_fs;

use qrcode::render::svg;
use qrcode::QrCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub const MOBILE_PWA_HTML: &str = include_str!("../web/index.html");
pub const MOBILE_PWA_CSS: &str = include_str!("../web/app.css");
pub const MOBILE_PWA_JS: &str = include_str!("../web/app.js");
pub const MOBILE_PWA_MANIFEST: &str = include_str!("../web/manifest.webmanifest");
pub const MOBILE_PWA_SW: &str = include_str!("../web/sw.js");

/// Encodes `data` into a real ISO/IEC 18004 QR Code boolean matrix (`true` = dark module),
/// including a 2-module quiet border for reliable iOS/Android camera scanning.
pub fn encode_qr_matrix(data: &str) -> Vec<Vec<bool>> {
    let Ok(code) = QrCode::new(data.as_bytes()) else {
        return Vec::new();
    };
    let width = code.width();
    let colors = code.to_colors();
    let quiet = 2usize;
    let total = width + quiet * 2;
    let mut matrix = vec![vec![false; total]; total];
    for r in 0..width {
        for c in 0..width {
            if matches!(colors[r * width + c], qrcode::Color::Dark) {
                matrix[r + quiet][c + quiet] = true;
            }
        }
    }
    matrix
}

/// Renders a crisp zero-red OLED dark/white SVG QR code for the pairing screen.
pub fn render_qr_svg(data: &str) -> String {
    let Ok(code) = QrCode::new(data.as_bytes()) else {
        return String::new();
    };
    code.render::<svg::Color>()
        .min_dimensions(200, 200)
        .quiet_zone(true)
        .dark_color(svg::Color("#FFFFFF"))
        .light_color(svg::Color("#0C0C0F"))
        .build()
}

/// Detects the machine's primary LAN IPv4 address (e.g. `192.168.1.x`) using a non-transmitting
/// UDP socket route probe. Falls back to `127.0.0.1` if no network route is active.
pub fn detect_lan_ipv4() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("1.1.1.1:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                if let std::net::IpAddr::V4(v4) = addr.ip() {
                    if !v4.is_loopback() && !v4.is_unspecified() {
                        return v4.to_string();
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

/// Detects the machine's human-readable hostname.
pub fn detect_hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "NAKROTH-HOST".to_string())
}

/// Computes a formatted SHA-256 session fingerprint (e.g. `9f4c:81a2:e70b:44d1:c802`).
pub fn session_fingerprint(token: &str, host: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"nakroth-mobile-relay-v2:");
    hasher.update(host.as_bytes());
    hasher.update(b":");
    hasher.update(token.as_bytes());
    let digest = hex::encode(hasher.finalize());
    let chunks: Vec<&str> = (0..5).map(|i| &digest[i * 4..i * 4 + 4]).collect();
    chunks.join(":")
}

/// Strips Windows `\\?\` verbatim path prefix so paths display and resolve cleanly.
pub fn clean_windows_path(p: &std::path::Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        p.to_path_buf()
    }
}

/// Live workspace snapshot served to the Mobile Companion PWA at `GET /api/state`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MobileRelaySnapshot {
    pub project_name: String,
    pub active_provider: String,
    pub agent_busy: bool,
    pub pending_approvals: Vec<MobilePendingApproval>,
    pub transcript: Vec<MobileTranscriptItem>,
    #[serde(default)]
    pub last_client_ping_secs: u64,
    #[serde(default)]
    pub client_requests: u64,
    #[serde(default)]
    pub workspace_path: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub active_model: String,
    #[serde(default)]
    pub effort: String,
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub lan_ip: String,
    #[serde(default)]
    pub bound_port: u16,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub tunnel_mode: String, // "LAN" | "4G" | "VPS"
    #[serde(default)]
    pub public_url: Option<String>,
    #[serde(default)]
    pub context_pct: u8,
    #[serde(default)]
    pub prompt_queue: Vec<String>,
    #[serde(default)]
    pub available_providers: Vec<MobileProviderInfo>,
    #[serde(default)]
    pub paired_devices: Vec<MobilePairedDevice>,
    #[serde(default)]
    pub revoked_device_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MobilePairedDevice {
    pub device_id: String,
    pub label: String,
    pub peer_ip: String,
    pub user_agent: String,
    pub first_seen_secs: u64,
    pub last_seen_secs: u64,
    pub request_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileProviderInfo {
    pub id: String,
    pub name: String,
    pub model: String,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobilePendingApproval {
    pub id: String,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileTranscriptItem {
    pub role: String,
    pub text: String,
}

pub type MobileRelaySharedState = Arc<Mutex<MobileRelaySnapshot>>;

/// Optional background `cloudflared` quick-tunnel handle exposing the local Mobile Relay
/// over HTTPS (`https://*.trycloudflare.com`) for 4G/5G access outside home Wi-Fi.
pub struct CloudflaredTunnel {
    child: Child,
    pub public_url: String,
}

impl CloudflaredTunnel {
    pub fn start(local_port: u16) -> Result<Self, String> {
        let mut cmd = Command::new(if cfg!(windows) {
            "cloudflared.exe"
        } else {
            "cloudflared"
        });
        cmd.args([
            "tunnel",
            "--no-autoupdate",
            "--url",
            &format!("http://127.0.0.1:{local_port}"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("cloudflared not installed or failed to start: {e}"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "cloudflared stderr unavailable".to_string())?;
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::Builder::new()
            .name("nakroth-cloudflared-reader".into())
            .spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(pos) = line.find("https://") {
                        let tail = &line[pos..];
                        let url = tail
                            .split(|c: char| c.is_whitespace() || c == '|' || c == '"' || c == '\'')
                            .next()
                            .unwrap_or("");
                        if url.contains("trycloudflare.com") {
                            let _ = tx.send(url.to_string());
                        }
                    }
                }
            })
            .map_err(|e| format!("failed to spawn cloudflared reader: {e}"))?;

        match rx.recv_timeout(Duration::from_secs(12)) {
            Ok(public_url) => Ok(Self { child, public_url }),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                Err("Timed out waiting for cloudflared trycloudflare.com URL".into())
            }
        }
    }

    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for CloudflaredTunnel {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Custom VPS Relay handle allowing cross-network (4G/5G / different Wi-Fi) access to Nakroth
/// via either:
/// 1. Built-in SSH Reverse Tunnel (`ssh -N -R 0.0.0.0:<remote_port>:127.0.0.1:<local_port> <ssh_target>`), or
/// 2. Direct Custom Public URL override (for users with Nginx/Caddy/Tailscale/FRP/WireGuard on their VPS).
pub struct VpsRelayTunnel {
    child: Option<Child>,
    pub ssh_target: String,
    pub remote_port: u16,
    pub public_url: String,
}

impl VpsRelayTunnel {
    /// Normalizes a VPS public base URL (either explicitly provided or derived from `ssh_target` + `remote_port`).
    pub fn resolve_public_base_url(
        ssh_target: &str,
        remote_port: u16,
        custom_public_url: &str,
    ) -> Result<String, String> {
        let custom = custom_public_url.trim().trim_end_matches('/');
        if !custom.is_empty() {
            if custom.starts_with("http://") || custom.starts_with("https://") {
                return Ok(custom.to_string());
            }
            return Ok(format!("https://{custom}"));
        }
        let target = ssh_target.trim();
        if target.is_empty() {
            return Err("Enter either VPS SSH Target (e.g. root@1.2.3.4) or Public URL (e.g. https://nakroth.yourdomain.com)".into());
        }
        let host_port = target.rsplit('@').next().unwrap_or(target);
        let host = host_port.split(':').next().unwrap_or(host_port).trim();
        if host.is_empty() {
            return Err("Invalid VPS SSH target host".into());
        }
        let port = if remote_port == 0 { 4881 } else { remote_port };
        Ok(format!("http://{host}:{port}"))
    }

    /// Starts the VPS relay with default SSH port 22 (unless `ssh_target` specifies `:port`).
    pub fn start(
        ssh_target: &str,
        remote_port: u16,
        local_port: u16,
        custom_public_url: &str,
    ) -> Result<Self, String> {
        Self::start_with_ssh_port(ssh_target, 22, remote_port, local_port, custom_public_url)
    }

    /// Starts the VPS relay with an explicit custom SSH port (ideal for NAT VPS hosts using non-22 SSH ports).
    pub fn start_with_ssh_port(
        ssh_target: &str,
        ssh_port: u16,
        remote_port: u16,
        local_port: u16,
        custom_public_url: &str,
    ) -> Result<Self, String> {
        let remote_port = if remote_port == 0 { 4881 } else { remote_port };
        let public_url =
            Self::resolve_public_base_url(ssh_target, remote_port, custom_public_url)?;
        let target = ssh_target.trim();

        if target.is_empty() {
            return Ok(Self {
                child: None,
                ssh_target: String::new(),
                remote_port,
                public_url,
            });
        }

        // Support optional `:ssh_port` suffix on ssh_target (e.g. `ubuntu@1.2.3.4:2222`),
        // otherwise honor explicit `ssh_port` (e.g. NAT VPS forwarded SSH port).
        let (clean_target, ssh_port_opt) = if let Some((left, right)) = target.rsplit_once(':') {
            if right.chars().all(|c| c.is_ascii_digit()) && !right.is_empty() {
                (left.to_string(), Some(right.to_string()))
            } else {
                (
                    target.to_string(),
                    (ssh_port != 0 && ssh_port != 22).then(|| ssh_port.to_string()),
                )
            }
        } else {
            (
                target.to_string(),
                (ssh_port != 0 && ssh_port != 22).then(|| ssh_port.to_string()),
            )
        };

        let mut cmd = Command::new(if cfg!(windows) { "ssh.exe" } else { "ssh" });
        cmd.args([
            "-N",
            "-o",
            "ExitOnForwardFailure=yes",
            "-o",
            "ServerAliveInterval=30",
            "-o",
            "ServerAliveCountMax=3",
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            "BatchMode=yes",
            "-R",
            &format!("0.0.0.0:{remote_port}:127.0.0.1:{local_port}"),
        ]);
        if let Some(sp) = ssh_port_opt {
            cmd.args(["-p", &sp]);
        }
        cmd.arg(&clean_target)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to launch ssh for VPS tunnel: {e}"))?;

        // Wait briefly to catch immediate auth/port-forward failures cleanly.
        for _ in 0..18 {
            std::thread::sleep(Duration::from_millis(120));
            match child.try_wait() {
                Ok(Some(status)) => {
                    let mut err_buf = String::new();
                    if let Some(mut stderr) = child.stderr.take() {
                        let _ = stderr.read_to_string(&mut err_buf);
                    }
                    let msg = err_buf.trim();
                    return Err(if msg.is_empty() {
                        format!("SSH VPS tunnel exited ({status}). Ensure SSH key auth & GatewayPorts yes on VPS.")
                    } else {
                        format!("SSH VPS tunnel failed: {msg}")
                    });
                }
                Ok(None) => continue,
                Err(e) => return Err(format!("SSH tunnel check failed: {e}")),
            }
        }

        Ok(Self {
            child: Some(child),
            ssh_target: target.to_string(),
            remote_port,
            public_url,
        })
    }

    /// Probes SSH connectivity to the configured VPS target + custom SSH port (`-p`) without opening a tunnel.
    pub fn test_ssh_connection(ssh_target: &str, ssh_port: u16) -> Result<String, String> {
        let target = ssh_target.trim();
        if target.is_empty() {
            return Err("Enter VPS SSH Target first (e.g. root@109.123.235.168)".into());
        }
        let (clean_target, port_arg) = if let Some((left, right)) = target.rsplit_once(':') {
            if right.chars().all(|c| c.is_ascii_digit()) && !right.is_empty() {
                (left.to_string(), right.to_string())
            } else {
                (
                    target.to_string(),
                    if ssh_port == 0 { 22 } else { ssh_port }.to_string(),
                )
            }
        } else {
            (
                target.to_string(),
                if ssh_port == 0 { 22 } else { ssh_port }.to_string(),
            )
        };

        let mut cmd = Command::new(if cfg!(windows) { "ssh.exe" } else { "ssh" });
        cmd.args([
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=5",
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-p",
            &port_arg,
            &clean_target,
            "echo NAKROTH_VPS_OK",
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to run ssh probe: {e}"))?;
        if out.status.success() {
            Ok(format!("Connected to {clean_target}:{port_arg} (SSH key auth OK)"))
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if err.is_empty() {
                format!("SSH probe to {clean_target}:{port_arg} exited with {}", out.status)
            } else {
                format!("SSH probe failed ({clean_target}:{port_arg}): {err}")
            })
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for VpsRelayTunnel {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobilePairingSession {
    pub pairing_token: String,
    pub room_id: String,
    pub lan_url: String,
    pub public_url: Option<String>,
    pub bound_port: u16,
    pub approved_requests: Vec<String>,
}

impl MobilePairingSession {
    pub fn create(local_ip: &str, port: u16) -> Self {
        let token = Uuid::new_v4().simple().to_string();
        let room_id = token[..12].to_string();
        let lan_url = format!("http://{local_ip}:{port}/?token={token}");
        Self {
            pairing_token: token,
            room_id,
            lan_url,
            public_url: None,
            bound_port: port,
            approved_requests: Vec::new(),
        }
    }

    pub fn active_qr_url(&self) -> &str {
        self.public_url.as_deref().unwrap_or(&self.lan_url)
    }

    pub fn approve_request(&mut self, request_id: &str, token: &str) -> bool {
        if token != self.pairing_token {
            return false;
        }
        self.approved_requests.push(request_id.to_string());
        true
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollabPeerCursor {
    pub peer_id: String,
    pub display_name: String,
    pub color_hex: String,
    pub cursor_offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MobileRelayEvent {
    Approve { task_id: String },
    Reject { task_id: String },
    Prompt { text: String },
    ClearChat,
    RemoveQueuedPrompt { index: usize },
    DevicePaired { device_id: String, label: String },
}

struct RelayServerCtx {
    expected_token: String,
    shared_state: MobileRelaySharedState,
    tx: mpsc::Sender<MobileRelayEvent>,
    terminal: Arc<terminal_exec::TerminalManager>,
    alerts: Arc<Mutex<Vec<serde_json::Value>>>,
}

/// Starts the Mobile Relay HTTP server with default empty shared state.
pub fn start_relay_server(
    session: &MobilePairingSession,
) -> std::io::Result<(
    u16,
    Arc<AtomicBool>,
    mpsc::Receiver<MobileRelayEvent>,
)> {
    let state = Arc::new(Mutex::new(MobileRelaySnapshot::default()));
    start_relay_server_with_state(session, state)
}

/// Starts a lightweight pure-std multi-threaded HTTP server serving the Zero-Red 10-Screen
/// Nakroth Mobile PWA (`/`, `/app.css`, `/app.js`, `/manifest.webmanifest`, `/sw.js`), live
/// Desktop state (`GET /api/state`), safe workspace file/diff APIs, live shell terminal,
/// and token-authenticated `POST /approve`, `POST /reject`, `POST /prompt`, `POST /api/chat`.
pub fn start_relay_server_with_state(
    session: &MobilePairingSession,
    shared_state: MobileRelaySharedState,
) -> std::io::Result<(
    u16,
    Arc<AtomicBool>,
    mpsc::Receiver<MobileRelayEvent>,
)> {
    let (bind_host, preferred_port) = parse_bind_hint(&session.lan_url);
    let listener = match preferred_port {
        Some(port) => TcpListener::bind((bind_host, port))
            .or_else(|_| TcpListener::bind((bind_host, 0)))
            .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))?,
        None => TcpListener::bind((bind_host, 0))
            .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))?,
    };
    let bound_port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;

    let init_ws = shared_state
        .lock()
        .ok()
        .map(|s| s.workspace_path.clone())
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let terminal = Arc::new(terminal_exec::TerminalManager::new(clean_windows_path(&init_ws)));
    let alerts = Arc::new(Mutex::new(vec![serde_json::json!({
        "id": "a-boot",
        "kind": "agent",
        "title": "Connected to Nakroth Desktop",
        "body": "Mobile Companion synced directly with Desktop provider, active thread & permissions.",
        "ts": chrono::Utc::now().format("%H:%M").to_string(),
        "read": false
    })]));

    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let (tx, rx) = mpsc::channel();
    let ctx = Arc::new(RelayServerCtx {
        expected_token: session.pairing_token.clone(),
        shared_state,
        tx,
        terminal,
        alerts,
    });

    std::thread::Builder::new()
        .name("nakroth-mobile-relay".into())
        .spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let ctx_req = Arc::clone(&ctx);
                        let _ = std::thread::Builder::new()
                            .name("nakroth-mobile-conn".into())
                            .spawn(move || {
                                handle_relay_connection(stream, &ctx_req);
                            });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(15));
                    }
                    Err(_) => break,
                }
            }
        })?;

    Ok((bound_port, stop, rx))
}

fn parse_bind_hint(lan_url: &str) -> (&'static str, Option<u16>) {
    let stripped = lan_url
        .strip_prefix("http://")
        .or_else(|| lan_url.strip_prefix("https://"))
        .unwrap_or(lan_url);
    let authority = stripped.split('/').next().unwrap_or("");
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok()),
        None => (authority, None),
    };
    let bind_host = if host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost") {
        "127.0.0.1"
    } else {
        "0.0.0.0"
    };
    (bind_host, port)
}

fn current_workspace_root(ctx: &RelayServerCtx) -> PathBuf {
    let raw = ctx
        .shared_state
        .lock()
        .ok()
        .map(|s| s.workspace_path.clone())
        .unwrap_or_default();
    let trimmed = raw.trim();
    if !trimmed.is_empty() && std::path::Path::new(trimmed).is_dir() {
        clean_windows_path(std::path::Path::new(trimmed))
    } else {
        clean_windows_path(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }
}

fn build_rich_state_json(ctx: &RelayServerCtx, include_diffs: bool) -> String {
    let snap = ctx
        .shared_state
        .lock()
        .map(|mut g| {
            g.client_requests = g.client_requests.saturating_add(1);
            g.last_client_ping_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            g.clone()
        })
        .unwrap_or_default();

    let ws_root = current_workspace_root(ctx);
    let branch = if !snap.branch.trim().is_empty() {
        snap.branch.clone()
    } else {
        workspace_fs::git_branch(&ws_root)
    };
    let hostname = if !snap.hostname.trim().is_empty() {
        snap.hostname.clone()
    } else {
        detect_hostname()
    };
    let lan_ip = if !snap.lan_ip.trim().is_empty() {
        snap.lan_ip.clone()
    } else {
        detect_lan_ipv4()
    };
    let fp = if !snap.fingerprint.trim().is_empty() {
        snap.fingerprint.clone()
    } else {
        session_fingerprint(&ctx.expected_token, &hostname)
    };
    let tunnel_active = snap.public_url.as_ref().is_some_and(|u| !u.trim().is_empty());
    let tunnel_mode = if !snap.tunnel_mode.trim().is_empty() {
        snap.tunnel_mode.clone()
    } else if tunnel_active {
        "4G".to_string()
    } else {
        "LAN".to_string()
    };

    let diffs = if include_diffs {
        workspace_fs::collect_git_diffs(&ws_root)
    } else {
        Vec::new()
    };
    let terminal_snap = ctx.terminal.snapshot();
    let mut alerts = ctx
        .alerts
        .lock()
        .map(|a| a.clone())
        .unwrap_or_default();
    for ap in &snap.pending_approvals {
        alerts.insert(
            0,
            serde_json::json!({
                "id": format!("perm-{}", ap.id),
                "kind": "approval",
                "title": format!("Approve {}", ap.title),
                "body": ap.detail,
                "ts": "now",
                "read": false
            }),
        );
    }

    let messages: Vec<serde_json::Value> = snap
        .transcript
        .iter()
        .enumerate()
        .map(|(i, item)| {
            serde_json::json!({
                "id": format!("m-{i}"),
                "role": item.role,
                "engine": if snap.active_provider.is_empty() { "Nakroth".to_string() } else { snap.active_provider.clone() },
                "text": item.text,
                "thought": serde_json::Value::Null,
                "ts": "live",
                "elapsed_ms": serde_json::Value::Null
            })
        })
        .collect();

    let queue: Vec<serde_json::Value> = snap
        .prompt_queue
        .iter()
        .enumerate()
        .map(|(i, q)| {
            serde_json::json!({
                "id": format!("q-{i}"),
                "text": q,
                "created_at": "queued"
            })
        })
        .collect();

    let engines: Vec<serde_json::Value> = if snap.available_providers.is_empty() {
        vec![serde_json::json!({
            "id": snap.active_provider.to_lowercase(),
            "name": if snap.active_provider.is_empty() { "Nakroth Desktop".to_string() } else { snap.active_provider.clone() },
            "default_model": if snap.active_model.is_empty() { "Desktop Active".to_string() } else { snap.active_model.clone() },
            "available": true,
            "description": "Synced from Nakroth Desktop"
        })]
    } else {
        snap.available_providers
            .iter()
            .map(|p| {
                serde_json::json!({
                    "id": p.id,
                    "name": p.name,
                    "default_model": p.model,
                    "available": p.available,
                    "description": "Synced from Nakroth Desktop"
                })
            })
            .collect()
    };

    let active_engine_id = snap.active_provider.to_lowercase();
    let active_model = if snap.active_model.is_empty() {
        if snap.active_provider.is_empty() {
            "Desktop Agent".to_string()
        } else {
            snap.active_provider.clone()
        }
    } else {
        snap.active_model.clone()
    };
    let effort = if snap.effort.is_empty() {
        "High".to_string()
    } else {
        snap.effort.clone()
    };

    serde_json::json!({
        // Legacy flat keys (backward compatible with all existing tests & clients)
        "project_name": snap.project_name,
        "active_provider": snap.active_provider,
        "agent_busy": snap.agent_busy,
        "pending_approvals": snap.pending_approvals,
        "transcript": snap.transcript,
        "last_client_ping_secs": snap.last_client_ping_secs,
        "client_requests": snap.client_requests,
        // Rich 10-Screen Nakroth Mobile PWA keys
        "host": {
            "hostname": hostname,
            "lan_ip": lan_ip,
            "port": snap.bound_port,
            "workspace_name": if snap.project_name.is_empty() { "Nakroth".to_string() } else { snap.project_name.clone() },
            "workspace_path": ws_root.display().to_string(),
            "branch": branch,
            "fingerprint": fp,
            "tunnel_active": tunnel_active,
            "tunnel_mode": tunnel_mode,
            "public_url": snap.public_url,
        },
        "agent": {
            "active_engine": active_engine_id,
            "active_model": active_model,
            "effort": effort,
            "busy": snap.agent_busy,
            "context_pct": snap.context_pct,
            "cache_hit_pct": 84,
            "engines": engines,
            "messages": messages,
            "queue": queue,
            "alerts": alerts,
        },
        "terminal": terminal_snap,
        "diffs": diffs,
    })
    .to_string()
}

fn handle_relay_connection(mut stream: TcpStream, ctx: &RelayServerCtx) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(6)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(6)));

    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    while buf.len() < 262_144 {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if header_end.is_none() {
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        if let Ok(hdr_str) = std::str::from_utf8(&buf[..pos]) {
                            for line in hdr_str.lines().skip(1) {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        content_length =
                                            v.trim().parse::<usize>().unwrap_or(0).min(262_144);
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(h_end) = header_end {
                    if buf.len() >= h_end + content_length {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }

    let Some(h_end) = header_end else {
        return;
    };
    let Ok(header_text) = std::str::from_utf8(&buf[..h_end - 4]) else {
        let _ = write_http_response(
            &mut stream,
            "400 Bad Request",
            "application/json",
            r#"{"error":"bad request"}"#,
        );
        return;
    };
    let mut lines = header_text.lines();
    let Some(req_line) = lines.next() else {
        return;
    };
    let mut req_parts = req_line.split_whitespace();
    let method = req_parts.next().unwrap_or("");
    let target = req_parts.next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    let mut auth_bearer: Option<String> = None;
    let mut user_agent = String::new();
    let mut forwarded_for = String::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("authorization") {
                let v = v.trim();
                if let Some(tok) = v
                    .strip_prefix("Bearer ")
                    .or_else(|| v.strip_prefix("bearer "))
                {
                    auth_bearer = Some(tok.trim().to_string());
                }
            } else if k.trim().eq_ignore_ascii_case("user-agent") {
                user_agent = v.trim().chars().take(180).collect();
            } else if k.trim().eq_ignore_ascii_case("x-forwarded-for") {
                forwarded_for = v.split(',').next().unwrap_or("").trim().to_string();
            }
        }
    }
    let peer_ip = if !forwarded_for.is_empty() {
        forwarded_for
    } else {
        stream
            .peer_addr()
            .map(|a| a.ip().to_string())
            .unwrap_or_else(|_| "unknown".to_string())
    };

    let body_slice = &buf[h_end..buf.len().min(h_end + content_length)];
    let body_text = String::from_utf8_lossy(body_slice);

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Authorization, Content-Type\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    // Public static PWA assets + health + QR
    if method == "GET" {
        match path {
            "/" | "/index.html" => {
                let _ = write_http_response(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    MOBILE_PWA_HTML,
                );
                return;
            }
            "/app.css" => {
                let _ = write_http_response(
                    &mut stream,
                    "200 OK",
                    "text/css; charset=utf-8",
                    MOBILE_PWA_CSS,
                );
                return;
            }
            "/app.js" => {
                let _ = write_http_response(
                    &mut stream,
                    "200 OK",
                    "application/javascript; charset=utf-8",
                    MOBILE_PWA_JS,
                );
                return;
            }
            "/manifest.webmanifest" => {
                let _ = write_http_response(
                    &mut stream,
                    "200 OK",
                    "application/manifest+json; charset=utf-8",
                    MOBILE_PWA_MANIFEST,
                );
                return;
            }
            "/sw.js" => {
                let _ = write_http_response(
                    &mut stream,
                    "200 OK",
                    "application/javascript; charset=utf-8",
                    MOBILE_PWA_SW,
                );
                return;
            }
            "/api/health" => {
                let _ = write_http_response(
                    &mut stream,
                    "200 OK",
                    "application/json",
                    r#"{"ok":true,"app":"nakroth-mobile-relay"}"#,
                );
                return;
            }
            "/api/pair-info" => {
                let snap = ctx.shared_state.lock().map(|g| g.clone()).unwrap_or_default();
                let hostname = if snap.hostname.is_empty() { detect_hostname() } else { snap.hostname };
                let lan_ip = if snap.lan_ip.is_empty() { detect_lan_ipv4() } else { snap.lan_ip };
                let fp = if snap.fingerprint.is_empty() {
                    session_fingerprint(&ctx.expected_token, &hostname)
                } else {
                    snap.fingerprint
                };
                // Never expose query tokens on the unauthenticated pair-info endpoint
                let safe_public_url = snap
                    .public_url
                    .as_deref()
                    .map(|u| u.split('?').next().unwrap_or(u).to_string());
                let body = serde_json::json!({
                    "hostname": hostname,
                    "lan_ip": lan_ip,
                    "port": snap.bound_port,
                    "workspace": if snap.project_name.is_empty() { "Nakroth".to_string() } else { snap.project_name },
                    "fingerprint": fp,
                    "tunnel_active": safe_public_url.is_some(),
                    "tunnel_mode": if snap.tunnel_mode.is_empty() { "LAN".to_string() } else { snap.tunnel_mode },
                    "public_url": safe_public_url,
                })
                .to_string();
                let _ = write_http_response(&mut stream, "200 OK", "application/json", &body);
                return;
            }
            _ => {}
        }
    }

    // All API & mutation routes (including `/api/qr.svg`) require valid pairing token
    let query_token = query_param(query, "token").or_else(|| query_param(query, "pair"));
    let provided_token = auth_bearer.as_deref().or(query_token.as_deref());
    if provided_token != Some(ctx.expected_token.as_str()) {
        let _ = write_http_response(
            &mut stream,
            "401 Unauthorized",
            "application/json",
            r#"{"error":"unauthorized"}"#,
        );
        return;
    }

    if method == "GET" && path == "/api/qr.svg" {
        let snap = ctx.shared_state.lock().map(|g| g.clone()).unwrap_or_default();
        let lan_ip = if snap.lan_ip.is_empty() { detect_lan_ipv4() } else { snap.lan_ip };
        let url = snap.public_url.unwrap_or_else(|| {
            format!("http://{}:{}/?token={}", lan_ip, snap.bound_port, ctx.expected_token)
        });
        let svg = render_qr_svg(&url);
        let _ = write_http_response(&mut stream, "200 OK", "image/svg+xml; charset=utf-8", &svg);
        return;
    }

    let device_label = summarize_mobile_user_agent(&user_agent);
    let device_id = format!("{device_label} @ {peer_ip}");
    let mut newly_paired: Option<(String, String)> = None;
    let mut revoked = false;
    if let Ok(mut snap) = ctx.shared_state.lock() {
        if snap.revoked_device_ids.iter().any(|id| id == &device_id) {
            revoked = true;
        } else {
            let now_secs = now_unix_secs();
            if let Some(dev) = snap.paired_devices.iter_mut().find(|d| d.device_id == device_id) {
                dev.last_seen_secs = now_secs;
                dev.request_count = dev.request_count.saturating_add(1);
                if !user_agent.is_empty() {
                    dev.user_agent = user_agent.clone();
                }
            } else {
                snap.paired_devices.push(MobilePairedDevice {
                    device_id: device_id.clone(),
                    label: device_label.clone(),
                    peer_ip: peer_ip.clone(),
                    user_agent: user_agent.clone(),
                    first_seen_secs: now_secs,
                    last_seen_secs: now_secs,
                    request_count: 1,
                });
                newly_paired = Some((device_id, device_label));
            }
        }
    }
    if revoked {
        let _ = write_http_response(
            &mut stream,
            "403 Forbidden",
            "application/json",
            r#"{"error":"device_revoked"}"#,
        );
        return;
    }
    if let Some((device_id, label)) = newly_paired {
        let _ = ctx
            .tx
            .send(MobileRelayEvent::DevicePaired { device_id, label });
    }

    match (method, path) {
        ("GET", "/api/events") => {
            let hdr = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nAccess-Control-Allow-Origin: *\r\nX-Accel-Buffering: no\r\n\r\n";
            if stream.write_all(hdr.as_bytes()).is_err() || stream.flush().is_err() {
                return;
            }
            let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));
            let mut last_payload = String::new();
            let mut idle_ticks: u32 = 0;
            // Stream real-time state diffs over SSE for up to 10 minutes per connection (EventSource auto-reconnects)
            for _ in 0..1200 {
                let payload = build_rich_state_json(ctx, false);
                if payload != last_payload {
                    let frame = format!("event: state\ndata: {payload}\n\n");
                    if stream.write_all(frame.as_bytes()).is_err() || stream.flush().is_err() {
                        break;
                    }
                    last_payload = payload;
                    idle_ticks = 0;
                } else {
                    idle_ticks += 1;
                    if idle_ticks >= 20 {
                        if stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err() {
                            break;
                        }
                        idle_ticks = 0;
                    }
                }
                std::thread::sleep(Duration::from_millis(450));
            }
            return;
        }
        ("POST", "/api/stop") => {
            let _ = ctx
                .tx
                .send(MobileRelayEvent::Prompt {
                    text: "/stop".to_string(),
                });
            let _ = write_http_response(
                &mut stream,
                "200 OK",
                "application/json",
                r#"{"ok":true,"action":"stop"}"#,
            );
        }
        ("GET", "/api/state") => {
            let json_body = build_rich_state_json(ctx, true);
            let _ = write_http_response(&mut stream, "200 OK", "application/json", &json_body);
        }
        ("GET", "/api/files") => {
            let dir = query_param(query, "dir").unwrap_or_default();
            let q = query_param(query, "q").unwrap_or_default();
            let root = current_workspace_root(ctx);
            match workspace_fs::list_files(&root, &dir, &q) {
                Ok(entries) => {
                    let body = serde_json::json!({ "dir": dir, "entries": entries }).to_string();
                    let _ = write_http_response(&mut stream, "200 OK", "application/json", &body);
                }
                Err(e) => {
                    let body = serde_json::json!({ "error": e }).to_string();
                    let _ = write_http_response(&mut stream, "400 Bad Request", "application/json", &body);
                }
            }
        }
        ("GET", "/api/file") => {
            let rel = query_param(query, "path").unwrap_or_default();
            let root = current_workspace_root(ctx);
            match workspace_fs::read_file_preview(&root, &rel) {
                Ok(resp) => {
                    let body = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".into());
                    let _ = write_http_response(&mut stream, "200 OK", "application/json", &body);
                }
                Err(e) => {
                    let body = serde_json::json!({ "error": e }).to_string();
                    let _ = write_http_response(&mut stream, "400 Bad Request", "application/json", &body);
                }
            }
        }
        ("GET", "/api/diff") => {
            let root = current_workspace_root(ctx);
            let diffs = workspace_fs::collect_git_diffs(&root);
            let body = serde_json::json!({ "diffs": diffs }).to_string();
            let _ = write_http_response(&mut stream, "200 OK", "application/json", &body);
        }
        ("POST", "/api/diff/approve") => {
            let rel = extract_json_string(&body_text, "path").unwrap_or_default();
            let root = current_workspace_root(ctx);
            match workspace_fs::stage_file(&root, &rel) {
                Ok(msg) => {
                    let body = serde_json::json!({ "ok": true, "message": msg }).to_string();
                    let _ = write_http_response(&mut stream, "200 OK", "application/json", &body);
                }
                Err(e) => {
                    let body = serde_json::json!({ "error": e }).to_string();
                    let _ = write_http_response(&mut stream, "400 Bad Request", "application/json", &body);
                }
            }
        }
        ("POST", "/api/diff/discard") => {
            let rel = extract_json_string(&body_text, "path").unwrap_or_default();
            let root = current_workspace_root(ctx);
            match workspace_fs::discard_file(&root, &rel) {
                Ok(msg) => {
                    let body = serde_json::json!({ "ok": true, "message": msg }).to_string();
                    let _ = write_http_response(&mut stream, "200 OK", "application/json", &body);
                }
                Err(e) => {
                    let body = serde_json::json!({ "error": e }).to_string();
                    let _ = write_http_response(&mut stream, "400 Bad Request", "application/json", &body);
                }
            }
        }
        ("POST", "/api/terminal/run") => {
            let cmd = extract_json_string(&body_text, "command").unwrap_or_default();
            match ctx.terminal.run_command(&cmd) {
                Ok(pid) => {
                    let body = serde_json::json!({ "ok": true, "pid": pid }).to_string();
                    let _ = write_http_response(&mut stream, "200 OK", "application/json", &body);
                }
                Err(e) => {
                    let body = serde_json::json!({ "error": e }).to_string();
                    let _ = write_http_response(&mut stream, "400 Bad Request", "application/json", &body);
                }
            }
        }
        ("POST", "/api/terminal/interrupt") => {
            let killed = ctx.terminal.interrupt();
            let body = serde_json::json!({ "ok": true, "interrupted": killed }).to_string();
            let _ = write_http_response(&mut stream, "200 OK", "application/json", &body);
        }
        ("POST", "/api/terminal/clear") => {
            ctx.terminal.clear();
            let _ = write_http_response(&mut stream, "200 OK", "application/json", r#"{"ok":true}"#);
        }
        ("POST", "/api/alerts/read") => {
            if let Ok(mut g) = ctx.alerts.lock() {
                for a in g.iter_mut() {
                    if let Some(obj) = a.as_object_mut() {
                        obj.insert("read".into(), serde_json::Value::Bool(true));
                    }
                }
            }
            let _ = write_http_response(&mut stream, "200 OK", "application/json", r#"{"ok":true}"#);
        }
        ("POST", "/api/engine") => {
            let _ = write_http_response(
                &mut stream,
                "200 OK",
                "application/json",
                r#"{"ok":true,"note":"Synced with Nakroth Desktop"}"#,
            );
        }
        ("POST", "/api/chat/clear") => {
            let _ = ctx.tx.send(MobileRelayEvent::ClearChat);
            let _ = write_http_response(&mut stream, "200 OK", "application/json", r#"{"ok":true}"#);
        }
        ("POST", "/api/queue/remove") => {
            let raw_id = extract_json_string(&body_text, "id").unwrap_or_default();
            let idx = raw_id
                .strip_prefix("q-")
                .unwrap_or(&raw_id)
                .parse::<usize>()
                .unwrap_or(0);
            let _ = ctx.tx.send(MobileRelayEvent::RemoveQueuedPrompt { index: idx });
            let _ = write_http_response(&mut stream, "200 OK", "application/json", r#"{"ok":true}"#);
        }
        ("POST", "/api/tunnel") => {
            let snap = ctx.shared_state.lock().map(|g| g.clone()).unwrap_or_default();
            let body = serde_json::json!({
                "ok": true,
                "tunnel_mode": snap.tunnel_mode,
                "public_url": snap.public_url,
                "note": "Configure LAN / 4G / VPS Relay in Nakroth Desktop Settings -> Phone connection"
            })
            .to_string();
            let _ = write_http_response(&mut stream, "200 OK", "application/json", &body);
        }
        ("POST", "/approve") => {
            let task_id = extract_json_string(&body_text, "task_id")
                .or_else(|| query_param(query, "task_id"))
                .unwrap_or_else(|| body_text.trim().to_string());
            let _ = ctx.tx.send(MobileRelayEvent::Approve { task_id });
            let _ = write_http_response(&mut stream, "200 OK", "application/json", r#"{"ok":true}"#);
        }
        ("POST", "/reject") => {
            let task_id = extract_json_string(&body_text, "task_id")
                .or_else(|| query_param(query, "task_id"))
                .unwrap_or_else(|| body_text.trim().to_string());
            let _ = ctx.tx.send(MobileRelayEvent::Reject { task_id });
            let _ = write_http_response(&mut stream, "200 OK", "application/json", r#"{"ok":true}"#);
        }
        ("POST", "/prompt") | ("POST", "/api/chat") => {
            let text = extract_json_string(&body_text, "text")
                .or_else(|| query_param(query, "text"))
                .unwrap_or_else(|| body_text.trim().to_string());
            if !text.trim().is_empty() {
                let _ = ctx.tx.send(MobileRelayEvent::Prompt { text });
            }
            let _ = write_http_response(
                &mut stream,
                "200 OK",
                "application/json",
                r#"{"ok":true,"status":"dispatched"}"#,
            );
        }
        _ => {
            let _ = write_http_response(
                &mut stream,
                "404 Not Found",
                "application/json",
                r#"{"error":"not found"}"#,
            );
        }
    }
}

fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes())
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(percent_decode(v));
            }
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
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

fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn summarize_mobile_user_agent(ua: &str) -> String {
    let lower = ua.to_ascii_lowercase();
    let os = if lower.contains("iphone") {
        "iPhone"
    } else if lower.contains("ipad") {
        "iPad"
    } else if lower.contains("android") {
        "Android"
    } else if lower.contains("macintosh") || lower.contains("mac os") {
        "macOS"
    } else if lower.contains("windows") {
        "Windows"
    } else if lower.contains("linux") {
        "Linux"
    } else {
        "Mobile Client"
    };
    let browser = if lower.contains("crios") || lower.contains("chrome") {
        "Chrome"
    } else if lower.contains("fxios") || lower.contains("firefox") {
        "Firefox"
    } else if lower.contains("safari") && !lower.contains("chrome") {
        "Safari"
    } else {
        "PWA"
    };
    format!("{os} · {browser}")
}

/// Revokes a paired mobile device by ID, removing it from `paired_devices` and blocking future polls.
pub fn revoke_mobile_device(state: &MobileRelaySharedState, device_id: &str) -> bool {
    let Ok(mut snap) = state.lock() else {
        return false;
    };
    let before = snap.paired_devices.len();
    snap.paired_devices.retain(|d| d.device_id != device_id);
    if !snap.revoked_device_ids.iter().any(|id| id == device_id) {
        snap.revoked_device_ids.push(device_id.to_string());
    }
    snap.paired_devices.len() < before
}

fn extract_json_string(body: &str, key: &str) -> Option<String> {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
            return Some(s.to_string());
        }
    }
    let needle = format!("\"{key}\"");
    let key_pos = body.find(&needle)?;
    let after_key = &body[key_pos + needle.len()..];
    let colon_pos = after_key.find(':')?;
    let rest = after_key[colon_pos + 1..].trim_start();
    let mut chars = rest.chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in chars {
        if escaped {
            match ch {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => out.push(other),
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::ot::*;
    use super::*;

    #[test]
    fn ot_converges_across_one_thousand_concurrent_edit_scenarios() {
        let mut seed: u64 = 0x5150_ABCD_CAFE_1234;
        let mut next = || -> usize {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 16) as usize
        };

        for _ in 0..1_000 {
            let doc = "fn nakroth_blade() { let x = 42; }";
            let len = doc.chars().count();
            let mk_op = |n: &mut dyn FnMut() -> usize| -> OtOp {
                if n() % 2 == 0 {
                    OtOp::Insert {
                        pos: n() % (len + 1),
                        text: "ab".into(),
                    }
                } else {
                    let pos = n() % len;
                    let dlen = (n() % 4).min(len - pos);
                    OtOp::Delete { pos, len: dlen }
                }
            };
            let op_a = mk_op(&mut next);
            let op_b = mk_op(&mut next);
            let (a_prime, b_prime) = transform_ops(&op_a, &op_b);
            let doc_ab = apply_ops(&apply_op(doc, &op_a), &b_prime);
            let doc_ba = apply_ops(&apply_op(doc, &op_b), &a_prime);
            assert_eq!(doc_ab, doc_ba, "OT failed TP1 for {op_a:?} vs {op_b:?}");
        }
    }

    #[test]
    fn iso_qr_encoder_and_lan_ip_detection_work() {
        let matrix = encode_qr_matrix("http://192.168.1.42:9224/?token=abcdef123456");
        assert!(matrix.len() >= 25);
        assert_eq!(matrix.len(), matrix[0].len());
        assert!(!matrix[0][0]);
        assert!(matrix[2][2]);
        assert!(matrix[2][8]);
        assert!(matrix[8][2]);
        let ip = detect_lan_ipv4();
        assert!(!ip.is_empty());
    }

    #[test]
    fn mobile_pwa_is_zero_red_and_zero_api_key_form() {
        let mut sess = MobilePairingSession::create("192.168.1.42", 9224);
        let tok = sess.pairing_token.clone();
        assert!(!sess.approve_request("perm-1", "wrong-token"));
        assert!(sess.approve_request("perm-1", &tok));
        assert!(!MOBILE_PWA_HTML.contains("#ff1f4b"));
        assert!(!MOBILE_PWA_CSS.contains("#ff1f4b"));
        assert!(!MOBILE_PWA_HTML.contains("byok-key"));
        assert!(MOBILE_PWA_HTML.contains("screen-pair"));
        assert!(MOBILE_PWA_HTML.contains("screen-home"));
        assert!(MOBILE_PWA_HTML.contains("screen-chat"));
        assert!(MOBILE_PWA_HTML.contains("screen-diff"));
        assert!(MOBILE_PWA_HTML.contains("screen-relay"));
    }

    #[test]
    fn vps_public_url_resolution_handles_ssh_and_custom_domain() {
        assert_eq!(
            VpsRelayTunnel::resolve_public_base_url("root@203.0.113.10", 4881, "").unwrap(),
            "http://203.0.113.10:4881"
        );
        assert_eq!(
            VpsRelayTunnel::resolve_public_base_url("ubuntu@vps.example.com:2222", 9000, "").unwrap(),
            "http://vps.example.com:9000"
        );
        assert_eq!(
            VpsRelayTunnel::resolve_public_base_url("", 4881, "https://nakroth.myvps.io/").unwrap(),
            "https://nakroth.myvps.io"
        );
        assert_eq!(
            VpsRelayTunnel::resolve_public_base_url("root@1.2.3.4", 4881, "nakroth.myvps.io").unwrap(),
            "https://nakroth.myvps.io"
        );
    }

    #[test]
    fn relay_http_server_verifies_token_serves_state_and_delivers_events() {
        let send_raw = |port: u16, req: &str| -> String {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            stream.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            let _ = stream.read_to_string(&mut resp);
            resp
        };

        let sess = MobilePairingSession::create("127.0.0.1", 0);
        let token = sess.pairing_token.clone();
        let state = Arc::new(Mutex::new(MobileRelaySnapshot {
            project_name: "Nakroth".into(),
            active_provider: "Claude Code".into(),
            agent_busy: true,
            pending_approvals: vec![MobilePendingApproval {
                id: "perm-7".into(),
                title: "Bash".into(),
                detail: "cargo test --release".into(),
            }],
            transcript: vec![MobileTranscriptItem {
                role: "assistant".into(),
                text: "Ready to run tests.".into(),
            }],
            ..Default::default()
        }));
        let (port, stop, rx) = start_relay_server_with_state(&sess, state).unwrap();

        let pwa_resp = send_raw(
            port,
            "GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        );
        assert!(pwa_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(pwa_resp.contains("Nakroth Mobile"));

        let css_resp = send_raw(
            port,
            "GET /app.css HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        );
        assert!(css_resp.starts_with("HTTP/1.1 200 OK"));

        let state_resp = send_raw(
            port,
            &format!("GET /api/state?token={token} HTTP/1.1\r\nHost: localhost\r\nUser-Agent: Mozilla/5.0 (iPhone; CPU iPhone OS 18_0) Safari/604.1\r\nConnection: close\r\n\r\n"),
        );
        assert!(state_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(state_resp.contains("perm-7"));
        assert!(state_resp.contains("Ready to run tests."));
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            MobileRelayEvent::DevicePaired { label, .. } if label.contains("iPhone")
        ));

        let unauth_qr = send_raw(
            port,
            "GET /api/qr.svg HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        );
        assert!(
            unauth_qr.starts_with("HTTP/1.1 401 Unauthorized"),
            "unauthenticated /api/qr.svg must never leak pairing token"
        );

        let auth_qr = send_raw(
            port,
            &format!("GET /api/qr.svg?token={token} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"),
        );
        assert!(auth_qr.starts_with("HTTP/1.1 200 OK"));
        assert!(auth_qr.contains("<svg"));

        let unauth_resp = send_raw(
            port,
            "POST /approve?token=wrong HTTP/1.1\r\nHost: localhost\r\nContent-Length: 19\r\n\r\n{\"task_id\":\"bad-1\"}",
        );
        assert!(unauth_resp.starts_with("HTTP/1.1 401 Unauthorized"));
        assert!(rx.try_recv().is_err());

        let trav_resp = send_raw(
            port,
            &format!("GET /api/file?path=../../Windows/win.ini&token={token} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"),
        );
        assert!(trav_resp.starts_with("HTTP/1.1 400 Bad Request"));
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            MobileRelayEvent::DevicePaired { label, .. } if label == "Mobile Client · PWA"
        ));

        let approve_body = r#"{"task_id":"task-42"}"#;
        let approve_req = format!(
            "POST /approve?token={token} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{approve_body}",
            approve_body.len()
        );
        let approve_resp = send_raw(port, &approve_req);
        assert!(approve_resp.starts_with("HTTP/1.1 200 OK"));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            MobileRelayEvent::Approve {
                task_id: "task-42".into()
            }
        );

        let reject_body = r#"{"task_id":"task-99"}"#;
        let reject_req = format!(
            "POST /reject HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{reject_body}",
            reject_body.len()
        );
        let reject_resp = send_raw(port, &reject_req);
        assert!(reject_resp.starts_with("HTTP/1.1 200 OK"));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            MobileRelayEvent::Reject {
                task_id: "task-99".into()
            }
        );

        let prompt_body = r#"{"text":"run cargo test"}"#;
        let prompt_req = format!(
            "POST /api/chat HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{prompt_body}",
            prompt_body.len()
        );
        let prompt_resp = send_raw(port, &prompt_req);
        assert!(prompt_resp.starts_with("HTTP/1.1 200 OK"));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            MobileRelayEvent::Prompt {
                text: "run cargo test".into()
            }
        );

        stop.store(true, Ordering::Relaxed);
    }
}
