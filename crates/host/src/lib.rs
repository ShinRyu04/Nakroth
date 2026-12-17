use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshHostEntry {
    pub alias: String,
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub identity_file: Option<String>,
    pub proxy_jump: Option<String>,
}

/// Parses `~/.ssh/config` host blocks for Zero-Config Remote SSH connection modal.
pub fn parse_ssh_config(raw: &str) -> Vec<SshHostEntry> {
    let mut hosts = Vec::new();
    let mut current: Option<SshHostEntry> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let val = parts.collect::<Vec<_>>().join(" ");
        match key.to_ascii_lowercase().as_str() {
            "host" => {
                if let Some(prev) = current.take() {
                    hosts.push(prev);
                }
                if !val.contains('*') && !val.is_empty() {
                    current = Some(SshHostEntry {
                        alias: val,
                        hostname: None,
                        user: None,
                        port: None,
                        identity_file: None,
                        proxy_jump: None,
                    });
                }
            }
            "hostname" => {
                if let Some(c) = current.as_mut() {
                    c.hostname = Some(val);
                }
            }
            "user" => {
                if let Some(c) = current.as_mut() {
                    c.user = Some(val);
                }
            }
            "port" => {
                if let Some(c) = current.as_mut() {
                    c.port = val.parse::<u16>().ok();
                }
            }
            "identityfile" => {
                if let Some(c) = current.as_mut() {
                    c.identity_file = Some(val);
                }
            }
            "proxyjump" => {
                if let Some(c) = current.as_mut() {
                    c.proxy_jump = Some(val);
                }
            }
            _ => {}
        }
    }
    if let Some(prev) = current {
        hosts.push(prev);
    }
    hosts
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshHostKeyPrompt {
    pub host: String,
    pub port: u16,
    pub key_type: String,
    pub fingerprint: String,
    pub raw_key_line: String,
}

fn known_hosts_path() -> PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".ssh").join("known_hosts")
}

/// Checks if `host:port` already exists in `~/.ssh/known_hosts`. If not, probes the host key
/// via `ssh-keyscan` + `ssh-keygen -lf -` and returns a structured prompt with key type & SHA-256 fingerprint.
pub fn probe_ssh_host_key(host: &str, port: u16) -> Result<Option<SshHostKeyPrompt>, String> {
    let host_clean = host.trim();
    if host_clean.is_empty()
        || host_clean.starts_with('-')
        || host_clean.chars().any(char::is_whitespace)
    {
        return Err("Invalid SSH host".into());
    }
    let port = if port == 0 { 22 } else { port };
    let kh_path = known_hosts_path();
    let host_token = if port == 22 {
        host_clean.to_string()
    } else {
        format!("[{host_clean}]:{port}")
    };
    if let Ok(raw) = fs::read_to_string(&kh_path) {
        for line in raw.lines() {
            let first = line.split_whitespace().next().unwrap_or("");
            if first
                .split(',')
                .any(|entry| entry.eq_ignore_ascii_case(&host_token))
            {
                return Ok(None); // Already trusted
            }
        }
    }

    let mut scan = Command::new(if cfg!(windows) {
        "ssh-keyscan.exe"
    } else {
        "ssh-keyscan"
    });
    scan.args(["-T", "4", "-p", &port.to_string(), "--", host_clean]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        scan.creation_flags(0x0800_0000);
    }
    let out = scan
        .output()
        .map_err(|e| format!("ssh-keyscan failed: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let key_line = stdout
        .lines()
        .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .ok_or_else(|| format!("Could not fetch SSH host key from {host_clean}:{port}"))?
        .trim()
        .to_string();

    let mut parts = key_line.split_whitespace();
    let _addr = parts.next();
    let key_type = parts.next().unwrap_or("ssh-ed25519").to_string();
    let key_b64 = parts.next().unwrap_or("");
    let fp = compute_ssh_fingerprint_fallback(key_b64, &key_line);

    Ok(Some(SshHostKeyPrompt {
        host: host_clean.to_string(),
        port,
        key_type,
        fingerprint: fp,
        raw_key_line: key_line,
    }))
}

fn compute_ssh_fingerprint_fallback(key_b64: &str, key_line: &str) -> String {
    let mut kg = Command::new(if cfg!(windows) {
        "ssh-keygen.exe"
    } else {
        "ssh-keygen"
    });
    kg.args(["-lf", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        kg.creation_flags(0x0800_0000);
    }
    if let Ok(mut child) = kg.spawn() {
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = writeln!(stdin, "{key_line}");
        }
        if let Ok(out) = child.wait_with_output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout);
                if let Some(tok) = s.split_whitespace().find(|t| t.starts_with("SHA256:")) {
                    return tok.to_string();
                }
            }
        }
    }
    format!("SHA256:{}", &sha256_hex(key_b64.as_bytes())[..32])
}

/// Appends a verified host key entry to `~/.ssh/known_hosts`.
pub fn trust_ssh_host_key(prompt: &SshHostKeyPrompt) -> Result<(), String> {
    let kh_path = known_hosts_path();
    if let Some(parent) = kh_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating ~/.ssh: {e}"))?;
    }
    let mut existing = fs::read_to_string(&kh_path).unwrap_or_default();
    if !existing.is_empty() && !existing.ends_with('\n') {
        existing.push('\n');
    }
    existing.push_str(prompt.raw_key_line.trim());
    existing.push('\n');
    fs::write(&kh_path, existing).map_err(|e| format!("Failed writing known_hosts: {e}"))
}

pub fn list_wsl_distros() -> Vec<String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("wsl.exe");
        cmd.args(["--list", "--quiet"]).creation_flags(0x0800_0000);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                // wsl --list outputs UTF-16LE on Windows
                let u16s: Vec<u16> = out
                    .stdout
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let decoded = String::from_utf16_lossy(&u16s);
                return decoded
                    .lines()
                    .map(|l| l.trim().trim_matches('\0').to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
            }
        }
    }
    Vec::new()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RemoteRpcRequest {
    Ping,
    ListDir { path: PathBuf },
    ReadFile { path: PathBuf },
    WriteFileAtomic { path: PathBuf, content: String },
    Stat { path: PathBuf },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RemoteRpcResponse {
    Pong { server_version: String },
    DirEntries(Vec<String>),
    FileContent(String),
    WriteOk,
    FileStat { exists: bool, size: u64, is_dir: bool },
    Error(String),
}

pub fn handle_rpc_request(req: RemoteRpcRequest) -> RemoteRpcResponse {
    match req {
        RemoteRpcRequest::Ping => RemoteRpcResponse::Pong {
            server_version: env!("CARGO_PKG_VERSION").to_string(),
        },
        RemoteRpcRequest::ListDir { path } => match fs::read_dir(&path) {
            Ok(rd) => {
                let mut names: Vec<String> = rd
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect();
                names.sort();
                RemoteRpcResponse::DirEntries(names)
            }
            Err(e) => RemoteRpcResponse::Error(e.to_string()),
        },
        RemoteRpcRequest::ReadFile { path } => match fs::read_to_string(&path) {
            Ok(s) => RemoteRpcResponse::FileContent(s),
            Err(e) => RemoteRpcResponse::Error(e.to_string()),
        },
        RemoteRpcRequest::WriteFileAtomic { path, content } => {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let tmp = path.with_extension("nakroth_remote_tmp");
            match fs::write(&tmp, content.as_bytes()).and_then(|_| fs::rename(&tmp, &path)) {
                Ok(()) => RemoteRpcResponse::WriteOk,
                Err(e) => RemoteRpcResponse::Error(e.to_string()),
            }
        }
        RemoteRpcRequest::Stat { path } => match fs::metadata(&path) {
            Ok(m) => RemoteRpcResponse::FileStat {
                exists: true,
                size: m.len(),
                is_dir: m.is_dir(),
            },
            Err(_) => RemoteRpcResponse::FileStat {
                exists: false,
                size: 0,
                is_dir: false,
            },
        },
    }
}

pub fn encode_rpc_frame<T: Serialize>(msg: &T) -> Result<String> {
    Ok(format!("{}\n", serde_json::to_string(msg)?))
}

pub fn decode_rpc_frame<T: for<'de> Deserialize<'de>>(line: &str) -> Result<T> {
    Ok(serde_json::from_str(line.trim())?)
}

/// Resolves the user's `~/.ssh/config` path across Windows & Unix.
pub fn ssh_config_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)?;
    Some(home.join(".ssh").join("config"))
}

/// Appends or updates a `Host <alias>` block in `~/.ssh/config` cleanly.
pub fn append_ssh_config_host(
    alias: &str,
    hostname: &str,
    user: &str,
    port: Option<u16>,
    identity_file: Option<&str>,
) -> Result<PathBuf> {
    let cfg_path = ssh_config_path().ok_or_else(|| anyhow::anyhow!("Cannot resolve ~/.ssh/config"))?;
    if let Some(parent) = cfg_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let alias_clean = alias.trim();
    let host_clean = hostname.trim();
    if alias_clean.is_empty() || host_clean.is_empty() {
        anyhow::bail!("Host alias and hostname are required");
    }
    let existing = fs::read_to_string(&cfg_path).unwrap_or_default();
    let mut block = String::new();
    if !existing.is_empty() && !existing.ends_with('\n') {
        block.push('\n');
    }
    if !existing.trim().is_empty() {
        block.push('\n');
    }
    block.push_str(&format!("Host {alias_clean}\n"));
    block.push_str(&format!("  HostName {host_clean}\n"));
    if !user.trim().is_empty() {
        block.push_str(&format!("  User {}\n", user.trim()));
    }
    if let Some(p) = port {
        if p != 0 {
            block.push_str(&format!("  Port {p}\n"));
        }
    }
    if let Some(key) = identity_file {
        if !key.trim().is_empty() {
            block.push_str(&format!("  IdentityFile {}\n", key.trim()));
        }
    }
    let mut updated = existing;
    updated.push_str(&block);
    fs::write(&cfg_path, updated)?;
    Ok(cfg_path)
}

/// Removes a `Host <alias>` block from `~/.ssh/config`.
pub fn remove_ssh_config_host(alias: &str) -> Result<bool> {
    let cfg_path = ssh_config_path().ok_or_else(|| anyhow::anyhow!("Cannot resolve ~/.ssh/config"))?;
    let raw = fs::read_to_string(&cfg_path).unwrap_or_default();
    let mut out = Vec::new();
    let mut skipping = false;
    let mut removed = false;
    for line in raw.lines() {
        let tr = line.trim();
        let mut parts = tr.split_whitespace();
        if let Some(key) = parts.next() {
            if key.eq_ignore_ascii_case("host") {
                let val = parts.collect::<Vec<_>>().join(" ");
                if val == alias.trim() {
                    skipping = true;
                    removed = true;
                    continue;
                } else {
                    skipping = false;
                }
            }
        }
        if !skipping {
            out.push(line);
        }
    }
    if removed {
        let mut body = out.join("\n");
        if !body.is_empty() && !body.ends_with('\n') {
            body.push('\n');
        }
        fs::write(&cfg_path, body)?;
    }
    Ok(removed)
}

/// Returns the ControlPath template used for SSH ControlMaster multiplexing on Unix.
pub fn ssh_control_path_template() -> String {
    std::env::temp_dir()
        .join("nakroth-ssh-%C")
        .to_string_lossy()
        .into_owned()
}

fn ssh_command_base(target: &str) -> Command {
    let mut cmd = Command::new("ssh");
    cmd.args([
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=6",
        "-o",
        "StrictHostKeyChecking=accept-new",
        "-o",
        "ServerAliveInterval=30",
        "-o",
        "ServerAliveCountMax=3",
        "-o",
        "Compression=yes",
    ]);
    // Persistent SSH ControlMaster multiplexing eliminates repeated SSH handshakes on Unix/macOS.
    #[cfg(not(windows))]
    {
        cmd.args([
            "-o",
            "ControlMaster=auto",
            "-o",
            "ControlPersist=600",
            "-o",
            &format!("ControlPath={}", ssh_control_path_template()),
        ]);
    }
    cmd.arg(target);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Explicitly closes a persisted SSH ControlMaster multiplexed connection (Unix/macOS).
pub fn close_ssh_persistent_session(target: &str) {
    #[cfg(not(windows))]
    {
        let _ = Command::new("ssh")
            .args([
                "-O",
                "exit",
                "-o",
                &format!("ControlPath={}", ssh_control_path_template()),
                target,
            ])
            .output();
    }
    #[cfg(windows)]
    {
        let _ = target;
    }
}

/// Tests connectivity to an SSH host alias or `user@host` target and returns `hostname + uname`.
pub fn test_ssh_connection(target: &str) -> Result<String, String> {
    let out = ssh_command_base(target)
        .arg("echo NAKROTH_SSH_OK && hostname && uname -sr")
        .output()
        .map_err(|e| format!("Failed to spawn ssh: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() && stdout.contains("NAKROTH_SSH_OK") {
        let info = stdout
            .lines()
            .filter(|l| *l != "NAKROTH_SSH_OK")
            .collect::<Vec<_>>()
            .join(" · ");
        Ok(if info.is_empty() { "Connected".into() } else { info })
    } else {
        Err(if !stderr.is_empty() {
            stderr
        } else {
            format!("SSH exited with {:?}", out.status.code())
        })
    }
}

/// Normalizes a remote POSIX path (converting accidental Windows `\` separators into `/`).
pub fn normalize_remote_posix_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "~".to_string();
    }
    let slashed = trimmed.replace('\\', "/");
    if slashed == "/" {
        return "/".to_string();
    }
    let leading_slash = slashed.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in slashed.split('/') {
        if !seg.is_empty() && seg != "." {
            parts.push(seg);
        }
    }
    if parts.is_empty() {
        if leading_slash { "/".to_string() } else { "~".to_string() }
    } else if leading_slash {
        format!("/{}", parts.join("/"))
    } else {
        parts.join("/")
    }
}

/// Joins a remote POSIX parent directory and child entry strictly using `/`.
pub fn join_remote_posix_path(base: &str, child: &str) -> String {
    let clean_base = normalize_remote_posix_path(base);
    let clean_child = child.trim().replace('\\', "/").trim_matches('/').to_string();
    if clean_child.is_empty() {
        return clean_base;
    }
    if clean_base == "/" {
        format!("/{clean_child}")
    } else {
        format!("{clean_base}/{clean_child}")
    }
}

/// Resolves the POSIX parent directory for an SSH remote browser path.
pub fn parent_remote_posix_path(cur: &str) -> String {
    let clean = normalize_remote_posix_path(cur);
    if clean == "/" || clean == "~" {
        return "/".to_string();
    }
    match clean.rsplit_once('/') {
        Some(("", _)) => "/".to_string(),
        Some((parent, _)) => parent.to_string(),
        None => "~".to_string(),
    }
}

/// Lists directory entries on a remote SSH host (`ls -1pA <remote_path>`).
/// Returns `(name, is_dir)` pairs sorted with directories first.
pub fn list_remote_ssh_dir(target: &str, remote_path: &str) -> Result<Vec<(String, bool)>, String> {
    let safe_path = normalize_remote_posix_path(remote_path);
    let escaped = safe_path.replace('\'', "'\\''");
    let script = if safe_path == "~" {
        "ls -1pA ~".to_string()
    } else {
        format!("ls -1pA '{escaped}'")
    };
    let out = ssh_command_base(target)
        .arg(&script)
        .output()
        .map_err(|e| format!("ssh failed: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let mut entries: Vec<(String, bool)> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && *l != "./" && *l != "../")
        .map(|l| {
            if let Some(dir) = l.strip_suffix('/') {
                (dir.to_string(), true)
            } else {
                (l.to_string(), false)
            }
        })
        .collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    Ok(entries)
}

/// Reads a text file from a remote SSH host (`cat '<remote_path>'`).
pub fn read_remote_ssh_file(target: &str, remote_path: &str) -> Result<String, String> {
    let posix = normalize_remote_posix_path(remote_path);
    let escaped = posix.replace('\'', "'\\''");
    let out = ssh_command_base(target)
        .arg(format!("cat '{escaped}'"))
        .output()
        .map_err(|e| format!("ssh failed: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Validates and escapes a remote POSIX file path for safe interpolation inside double quotes
/// (`cat > "<escaped_remote_path>"`), rejecting empty paths and control characters.
pub fn escape_remote_ssh_path(remote_path: &str) -> Result<String> {
    if remote_path.trim().is_empty() {
        anyhow::bail!("Remote path must not be empty");
    }
    if remote_path.chars().any(|c| c.is_control()) {
        anyhow::bail!("Remote path contains disallowed control characters");
    }
    let mut escaped = String::with_capacity(remote_path.len() + 8);
    for ch in remote_path.chars() {
        match ch {
            '\\' | '"' | '$' | '`' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            _ => escaped.push(ch),
        }
    }
    Ok(escaped)
}

/// Writes `content` to `remote_path` on `host_alias` by piping stdin into `ssh <host> 'cat > "<escaped>"'`.
pub fn write_remote_ssh_file(host_alias: &str, remote_path: &str, content: &str) -> Result<()> {
    let host_clean = host_alias.trim();
    if host_clean.is_empty()
        || host_clean.starts_with('-')
        || host_clean.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        anyhow::bail!("Invalid SSH host alias");
    }
    let escaped_path = escape_remote_ssh_path(remote_path)?;
    let mut child = ssh_command_base(host_clean)
        .arg(format!("cat > \"{escaped_path}\""))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("Failed to spawn ssh: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        stdin.write_all(content.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        anyhow::bail!(
            "SSH write failed ({}): {}",
            out.status,
            if stderr.is_empty() { "unknown error" } else { &stderr }
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_ssh_config_and_executes_rpc_fs_roundtrip() {
        let cfg = "Host prod-box\n  HostName 10.0.0.5\n  User zyrex\n  Port 2222\n  IdentityFile ~/.ssh/id_ed25519\n";
        let hosts = parse_ssh_config(cfg);
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].alias, "prod-box");
        assert_eq!(hosts[0].port, Some(2222));

        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("nakroth-host-{nanos}"));
        let file = dir.join("hello.rs");
        let w = handle_rpc_request(RemoteRpcRequest::WriteFileAtomic {
            path: file.clone(),
            content: "fn remote() {}".into(),
        });
        assert!(matches!(w, RemoteRpcResponse::WriteOk));
        let r = handle_rpc_request(RemoteRpcRequest::ReadFile { path: file });
        assert!(matches!(r, RemoteRpcResponse::FileContent(s) if s == "fn remote() {}"));
        assert_eq!(sha256_hex(b"nakroth").len(), 64);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_path_shell_escaping_neutralizes_injection_and_rejects_control_chars() {
        assert_eq!(
            escape_remote_ssh_path("/home/zyrex/my project/main.rs").unwrap(),
            "/home/zyrex/my project/main.rs"
        );
        assert_eq!(
            escape_remote_ssh_path(r#"/tmp/"$(whoami)"`id`\file.txt"#).unwrap(),
            r#"/tmp/\"\$(whoami)\"\`id\`\\file.txt"#
        );
        assert!(escape_remote_ssh_path("").is_err());
        assert!(escape_remote_ssh_path("   ").is_err());
        assert!(escape_remote_ssh_path("/tmp/bad\nrm -rf /").is_err());
        assert!(escape_remote_ssh_path("/tmp/bad\0null").is_err());
        assert!(escape_remote_ssh_path("/tmp/bad\rpath").is_err());
        assert!(write_remote_ssh_file("-oProxyCommand=evil", "/tmp/a", "hi").is_err());
    }

    #[test]
    fn remote_posix_path_join_and_parent_handle_root_home_and_backslashes() {
        assert_eq!(join_remote_posix_path("/", "etc"), "/etc");
        assert_eq!(join_remote_posix_path("~", "projects"), "~/projects");
        assert_eq!(
            join_remote_posix_path(r"~\repo\sub", r"src\main.rs"),
            "~/repo/sub/src/main.rs"
        );
        assert_eq!(parent_remote_posix_path("/var/log"), "/var");
        assert_eq!(parent_remote_posix_path("/etc"), "/");
        assert_eq!(parent_remote_posix_path("~/work"), "~");
        assert_eq!(parent_remote_posix_path("~"), "/");
    }
}
