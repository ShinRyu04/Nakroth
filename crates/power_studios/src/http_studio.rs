use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::process::Command;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpRequestSpec {
    pub name: String,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpResponseResult {
    pub status_code: u16,
    pub status_text: String,
    pub latency_ms: u64,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub size_bytes: usize,
}

/// Parses a VS Code / JetBrains `.http` or `.rest` file with `###` separators and `{{var}}` variables.
pub fn parse_http_file(src: &str, vars: &HashMap<String, String>) -> Vec<HttpRequestSpec> {
    let mut local_vars = vars.clone();
    let mut requests = Vec::new();
    let mut cur_name = "Request 1".to_string();
    let mut cur_method = String::new();
    let mut cur_url = String::new();
    let mut cur_headers: Vec<(String, String)> = Vec::new();
    let mut cur_body = Vec::new();
    let mut in_body = false;

    let flush = |requests: &mut Vec<HttpRequestSpec>,
                 name: &str,
                 method: &mut String,
                 url: &mut String,
                 headers: &mut Vec<(String, String)>,
                 body: &mut Vec<String>,
                 in_body: &mut bool| {
        if !method.is_empty() && !url.is_empty() {
            requests.push(HttpRequestSpec {
                name: name.to_string(),
                method: std::mem::take(method),
                url: std::mem::take(url),
                headers: std::mem::take(headers),
                body: body.join("\n").trim().to_string(),
            });
        }
        body.clear();
        *in_body = false;
    };

    for raw in src.lines() {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("###") {
            flush(
                &mut requests,
                &cur_name,
                &mut cur_method,
                &mut cur_url,
                &mut cur_headers,
                &mut cur_body,
                &mut in_body,
            );
            let label = rest.trim();
            cur_name = if label.is_empty() {
                format!("Request {}", requests.len() + 1)
            } else {
                label.to_string()
            };
            continue;
        }
        if cur_method.is_empty() {
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
                continue;
            }
            if let Some(v) = trimmed.strip_prefix('@') {
                if let Some((k, val)) = v.split_once('=') {
                    local_vars.insert(k.trim().to_string(), val.trim().to_string());
                }
                continue;
            }
            let sub = substitute_vars(trimmed, &local_vars);
            let mut parts = sub.split_whitespace();
            if let (Some(m), Some(u)) = (parts.next(), parts.next()) {
                cur_method = m.to_ascii_uppercase();
                cur_url = u.to_string();
            }
            continue;
        }
        if !in_body {
            if trimmed.is_empty() {
                in_body = true;
            } else if let Some((k, v)) = line.split_once(':') {
                cur_headers.push((k.trim().to_string(), substitute_vars(v.trim(), &local_vars)));
            }
        } else {
            cur_body.push(substitute_vars(line, &local_vars));
        }
    }
    flush(
        &mut requests,
        &cur_name,
        &mut cur_method,
        &mut cur_url,
        &mut cur_headers,
        &mut cur_body,
        &mut in_body,
    );
    requests
}

fn substitute_vars(input: &str, vars: &HashMap<String, String>) -> String {
    let mut out = input.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{{{k}}}}}"), v);
    }
    out
}

/// Imports a `curl ...` command line into an `HttpRequestSpec`.
pub fn import_curl_command(cmd: &str) -> HttpRequestSpec {
    let mut method = "GET".to_string();
    let mut url = String::new();
    let mut headers = Vec::new();
    let mut body = String::new();

    let tokens = shell_split(cmd);
    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i].as_str();
        match tok {
            "curl" => {}
            "-X" | "--request" if i + 1 < tokens.len() => {
                i += 1;
                method = tokens[i].to_ascii_uppercase();
            }
            "-H" | "--header" if i + 1 < tokens.len() => {
                i += 1;
                if let Some((k, v)) = tokens[i].split_once(':') {
                    headers.push((k.trim().to_string(), v.trim().to_string()));
                }
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" if i + 1 < tokens.len() => {
                i += 1;
                body = tokens[i].clone();
                if method == "GET" {
                    method = "POST".to_string();
                }
            }
            other if other.starts_with("http://") || other.starts_with("https://") => {
                url = other.to_string();
            }
            _ => {}
        }
        i += 1;
    }

    HttpRequestSpec {
        name: "Imported cURL".to_string(),
        method,
        url,
        headers,
        body,
    }
}

fn shell_split(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in s.chars() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '\'' | '"') => quote = Some(ch),
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            (None, '\\') => {}
            (None, c) => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Executes an HTTP request using native system `curl.exe` (ships with Windows 10/11 & Unix) with hidden console.
pub fn execute_http_request(spec: &HttpRequestSpec) -> HttpResponseResult {
    let t0 = Instant::now();
    if spec.url.trim().is_empty() {
        return HttpResponseResult {
            status_code: 0,
            status_text: "Empty URL".into(),
            latency_ms: 0,
            headers: Vec::new(),
            body: "Provide a valid http:// or https:// URL.".into(),
            size_bytes: 0,
        };
    }
    let mut cmd = hidden_cmd("curl");
    cmd.args(["-sS", "-i", "-X", &spec.method, "--max-time", "15"]);
    for (k, v) in &spec.headers {
        cmd.args(["-H", &format!("{k}: {v}")]);
    }
    if !spec.body.is_empty() {
        cmd.args(["--data-raw", &spec.body]);
    }
    cmd.arg(&spec.url);

    match cmd.output() {
        Ok(out) => {
            let latency_ms = t0.elapsed().as_millis() as u64;
            let raw = String::from_utf8_lossy(&out.stdout).into_owned();
            if raw.is_empty() && !out.stderr.is_empty() {
                let err = String::from_utf8_lossy(&out.stderr).into_owned();
                return HttpResponseResult {
                    status_code: 0,
                    status_text: "Network Error".into(),
                    latency_ms,
                    headers: Vec::new(),
                    size_bytes: err.len(),
                    body: err,
                };
            }
            let (hdr_block, body) = raw
                .split_once("\r\n\r\n")
                .or_else(|| raw.split_once("\n\n"))
                .unwrap_or(("", raw.as_str()));
            let mut lines = hdr_block.lines();
            let status_line = lines.next().unwrap_or("HTTP/1.1 200 OK");
            let mut sp = status_line.split_whitespace();
            let _proto = sp.next();
            let status_code = sp.next().and_then(|s| s.parse::<u16>().ok()).unwrap_or(200);
            let status_text = sp.collect::<Vec<_>>().join(" ");
            let mut headers = Vec::new();
            for hl in lines {
                if let Some((k, v)) = hl.split_once(':') {
                    headers.push((k.trim().to_string(), v.trim().to_string()));
                }
            }
            HttpResponseResult {
                status_code,
                status_text: if status_text.is_empty() {
                    "OK".into()
                } else {
                    status_text
                },
                latency_ms,
                headers,
                size_bytes: body.len(),
                body: body.to_string(),
            }
        }
        Err(e) => HttpResponseResult {
            status_code: 0,
            status_text: "Spawn Error".into(),
            latency_ms: t0.elapsed().as_millis() as u64,
            headers: Vec::new(),
            body: format!("Failed to invoke curl: {e}"),
            size_bytes: 0,
        },
    }
}

pub(crate) fn hidden_cmd(prog: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(prog);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}
