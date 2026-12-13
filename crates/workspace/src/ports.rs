use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListeningPort {
    pub port: u16,
    pub pid: u32,
    pub bind_addr: String,
    pub preview_url: String,
}

pub fn parse_netstat_listening_ports(output: &str) -> Vec<ListeningPort> {
    let mut ports = Vec::new();
    let mut seen = HashSet::new();
    for line in output.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 5 || !parts[0].eq_ignore_ascii_case("TCP") {
            continue;
        }
        if !parts[3].eq_ignore_ascii_case("LISTENING") {
            continue;
        }
        let local = parts[1];
        let Some(colon) = local.rfind(':') else {
            continue;
        };
        let addr = &local[..colon];
        let Ok(port) = local[colon + 1..].parse::<u16>() else {
            continue;
        };
        let pid = parts[4].parse::<u32>().unwrap_or(0);
        if seen.insert(port) {
            ports.push(ListeningPort {
                port,
                pid,
                bind_addr: addr.to_string(),
                preview_url: format!("http://127.0.0.1:{port}"),
            });
        }
    }
    ports.sort_by_key(|p| p.port);
    ports
}

/// Parses Linux `ss -tlnpH` output (`LISTEN 0 128 127.0.0.1:5173 0.0.0.0:* users:(("node",pid=1234,fd=12))`).
pub fn parse_ss_listening_ports(output: &str) -> Vec<ListeningPort> {
    let mut ports = Vec::new();
    let mut seen = HashSet::new();
    for line in output.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 || !parts[0].eq_ignore_ascii_case("LISTEN") {
            continue;
        }
        let local = parts[3];
        let Some(colon) = local.rfind(':') else {
            continue;
        };
        let addr = &local[..colon];
        let Ok(port) = local[colon + 1..].parse::<u16>() else {
            continue;
        };
        let pid = line
            .find("pid=")
            .and_then(|i| {
                line[i + 4..]
                    .split(|c: char| !c.is_ascii_digit())
                    .next()
                    .and_then(|n| n.parse::<u32>().ok())
            })
            .unwrap_or(0);
        if seen.insert(port) {
            ports.push(ListeningPort {
                port,
                pid,
                bind_addr: addr.to_string(),
                preview_url: format!("http://127.0.0.1:{port}"),
            });
        }
    }
    ports.sort_by_key(|p| p.port);
    ports
}

/// Parses macOS `lsof -iTCP -sTCP:LISTEN -P -n` output.
pub fn parse_lsof_listening_ports(output: &str) -> Vec<ListeningPort> {
    let mut ports = Vec::new();
    let mut seen = HashSet::new();
    for line in output.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 9 {
            continue;
        }
        let pid = parts[1].parse::<u32>().unwrap_or(0);
        // Find token like `127.0.0.1:5173` or `*:3000` before `(LISTEN)`
        let addr_tok = parts
            .iter()
            .rev()
            .find(|p| p.contains(':') && !p.starts_with('('))
            .copied()
            .unwrap_or("");
        let Some(colon) = addr_tok.rfind(':') else {
            continue;
        };
        let addr = &addr_tok[..colon];
        let Ok(port) = addr_tok[colon + 1..].parse::<u16>() else {
            continue;
        };
        if seen.insert(port) {
            ports.push(ListeningPort {
                port,
                pid,
                bind_addr: addr.to_string(),
                preview_url: format!("http://127.0.0.1:{port}"),
            });
        }
    }
    ports.sort_by_key(|p| p.port);
    ports
}

pub fn scan_local_listening_ports() -> Vec<ListeningPort> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = crate::hidden_command("netstat").args(["-ano", "-p", "tcp"]).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            return parse_netstat_listening_ports(&text);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("lsof")
            .args(["-iTCP", "-sTCP:LISTEN", "-P", "-n"])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            return parse_lsof_listening_ports(&text);
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Ok(out) = std::process::Command::new("ss").args(["-tlnpH"]).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            return parse_ss_listening_ports(&text);
        }
    }
    Vec::new()
}

#[derive(Debug, Default)]
pub struct OutputChannels {
    channels: HashMap<String, Vec<String>>,
}

impl OutputChannels {
    pub fn push(&mut self, channel: &str, line: impl Into<String>) {
        let buf = self.channels.entry(channel.to_string()).or_default();
        buf.push(line.into());
        if buf.len() > 2000 {
            buf.drain(0..500);
        }
    }

    pub fn channel_names(&self) -> Vec<&str> {
        let mut names: Vec<_> = self.channels.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    pub fn lines(&self, channel: &str) -> &[String] {
        self.channels.get(channel).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn clear(&mut self, channel: &str) {
        if let Some(buf) = self.channels.get_mut(channel) {
            buf.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_channel_names_include_dynamic_sources() {
        let mut output = OutputChannels::default();
        output.push("Git", "staged");
        output.push("AI Routing", "ready");
        assert_eq!(output.channel_names(), vec!["AI Routing", "Git"]);
    }

    #[test]
    fn parses_linux_ss_and_macos_lsof_ports() {
        let ss = "LISTEN 0 128 127.0.0.1:5173 0.0.0.0:* users:((\"node\",pid=4242,fd=19))\n";
        let lp = parse_ss_listening_ports(ss);
        assert_eq!(lp.len(), 1);
        assert_eq!(lp[0].port, 5173);
        assert_eq!(lp[0].pid, 4242);

        let lsof = "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\nnode 8888 user 22u IPv4 0x1 0t0 TCP 127.0.0.1:3000 (LISTEN)\n";
        let mp = parse_lsof_listening_ports(lsof);
        assert_eq!(mp.len(), 1);
        assert_eq!(mp[0].port, 3000);
        assert_eq!(mp[0].pid, 8888);
    }
}
