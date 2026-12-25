//! Loopback transport for an extension panel and its declared resources.

use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

fn build_prelude(panel_id: &str) -> String {
    let safe_id: String = panel_id.chars().filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')).collect();
    format!(
        r#"
<style>
:root {{
  --vscode-editor-background: #0f0f12;
  --vscode-sideBar-background: #0c0c0f;
  --vscode-foreground: #e4e4e7;
  --vscode-editor-foreground: #e4e4e7;
  --vscode-descriptionForeground: #a1a1aa;
  --vscode-button-background: #e11d48;
  --vscode-button-foreground: #ffffff;
  --vscode-button-hoverBackground: #f43f5e;
  --vscode-input-background: #18181b;
  --vscode-input-foreground: #e4e4e7;
  --vscode-input-border: #27272a;
  --vscode-panel-border: #27272a;
  --vscode-focusBorder: #e11d48;
  --vscode-font-family: 'Segoe UI', system-ui, sans-serif;
  --vscode-font-size: 13px;
  --vscode-editor-font-family: Consolas, monospace;
  --vscode-editor-font-size: 14px;
  --vscode-editor-font-weight: 400;
  --vscode-sideBar-foreground: #e4e4e7;
  --vscode-textLink-foreground: #75beff;
  --vscode-widget-border: #3b3b43;
  --vscode-list-hoverBackground: #28282e;
  --vscode-editorWidget-background: #1c1c22;
  --vscode-errorForeground: #ff8585;
  --vscode-scrollbarSlider-background: #66667080;
}}
html, body {{ height: 100%; margin: 0; padding: 0; }}
body.vscode-dark {{ font-family: var(--vscode-font-family); font-size: var(--vscode-font-size); background: var(--vscode-editor-background); color: var(--vscode-foreground); }}
</style>
<script>
(function(){{
  const STATE_KEY = 'nakroth_wv_state_{safe_id}';
  let _state = undefined;
  try {{
    const raw = localStorage.getItem(STATE_KEY);
    if (raw) _state = JSON.parse(raw);
  }} catch (_) {{}}
  window.acquireVsCodeApi = function() {{
    return {{
      postMessage: function(msg) {{
        if (window.chrome?.webview) {{ window.chrome.webview.postMessage({{kind:'message', data:msg}}); return; }}
        fetch('./__nakroth_msg', {{
          method: 'POST',
          headers: {{ 'Content-Type': 'application/json' }},
          body: JSON.stringify(msg)
        }}).catch(() => {{}});
      }},
      getState: function() {{ return _state; }},
      setState: function(s) {{
        _state = s;
        try {{ localStorage.setItem(STATE_KEY, JSON.stringify(s)); }} catch (_) {{}}
        return s;
      }}
    }};
  }};
  document.addEventListener('DOMContentLoaded', function() {{
    if (document.body && !document.body.classList.contains('vscode-dark') && !document.body.classList.contains('vscode-light')) {{
      document.body.classList.add('vscode-dark');
    }}
  }});
  async function pollHost() {{
    while (true) {{
      try {{
        const res = await fetch('./__nakroth_poll');
        if (res.ok) {{
          const items = await res.json();
          for (const m of items) {{
            if (m && m.__nakroth_reload) {{
              window.location.reload();
              return;
            }}
            window.postMessage(m, window.location.origin);
          }}
        }}
      }} catch (_) {{}}
      await new Promise(r => setTimeout(r, 120));
    }}
  }}
  if (window.chrome?.webview) {{
    const pending = [];
    let listening = false;
    const listen = window.addEventListener.bind(window);
    const deliver = data => window.postMessage(data, window.location.origin);
    window.addEventListener = function(type, handler, opts) {{
      listen(type, handler, opts);
      if (type === 'message' && handler && !listening) {{
        listening = true;
        queueMicrotask(() => pending.splice(0).forEach(deliver));
      }}
    }};
    window.chrome.webview.addEventListener('message', e => {{
      if (listening || window.onmessage) deliver(e.data);
      else if (pending.length < 512) pending.push(e.data);
    }});
    listen('error', e => {{
      if (e.target instanceof HTMLScriptElement && e.target.src) {{
        window.chrome.webview.postMessage({{kind:'resourceError'}});
      }}
    }}, true);
    window.addEventListener('load', () => window.chrome.webview.postMessage({{kind:'ready'}}), {{once:true}});
  }} else {{ pollHost(); }}
}})();
</script>
"#
    )
}

pub struct WebviewBridgeServer {
    pub panel_id: String,
    pub title: String,
    pub url: String,
    html: Arc<Mutex<String>>,
    outbound_to_webview: Arc<Mutex<Vec<Value>>>,
    inbound_from_webview: Receiver<Value>,
    stop_flag: Arc<AtomicBool>,
    served: Arc<AtomicBool>,
}

impl WebviewBridgeServer {
    pub fn start(panel_id: String, title: String, initial_html: String, session: String, roots: Vec<PathBuf>) -> anyhow::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let authority = format!("127.0.0.1:{port}");
        let prefix = format!("/{session}/");
        let url = format!("http://{authority}{prefix}");
        let roots: Vec<_> = roots.iter().filter_map(|path| path.canonicalize().ok()).collect();

        let html = Arc::new(Mutex::new(initial_html));
        let served = Arc::new(AtomicBool::new(false));
        let served_bg = served.clone();
        let outbound = Arc::new(Mutex::new(Vec::<Value>::new()));
        let (tx_in, rx_in) = mpsc::sync_channel::<Value>(256);
        let stop_flag = Arc::new(AtomicBool::new(false));

        let html_bg = html.clone();
        let out_bg = outbound.clone();
        let stop_bg = stop_flag.clone();
        let pid_bg = panel_id.clone();

        std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        if stream.set_nonblocking(false).is_err() { continue; }
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(800)));
                        let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));
                        let Ok((req, body)) = read_panel_request(&mut stream) else { continue };
                        let Some((method, target)) = panel_route(&req, &authority, &prefix) else {
                            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
                            continue;
                        };
                        if method == "POST" && target == "__nakroth_msg" {
                            let status = match serde_json::from_slice::<Value>(&body) {
                                Ok(v) => if tx_in.try_send(v).is_ok() { "200 OK" } else { "503 Unavailable" },
                                Err(_) => "400 Bad Request",
                            };
                            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
                        } else if method == "GET" && target == "__nakroth_poll" {
                            let drained: Vec<Value> = out_bg
                                .lock()
                                .map(|mut g| std::mem::take(&mut *g))
                                .unwrap_or_default();
                            let body = serde_json::to_string(&drained).unwrap_or_else(|_| "[]".into());
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nContent-Length: {}\r\n\r\n{}",
                                body.len(),
                                body
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        } else if let Some(asset) = target.strip_prefix("__nakroth_asset/") {
                            let raw = asset.split(['?', '#']).next().unwrap_or_default();
                            let path = percent_decode(&raw.replace('+', "%2B"));
                            #[cfg(not(windows))]
                            let path = format!("/{path}");
                            if let Some(p) = panel_file(&roots, Path::new(&path)) {
                                serve_local_file(&mut stream, &p, &req);
                            } else {
                                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                            }
                        } else if let Some(q) = target.strip_prefix("__nakroth_file?path=") {
                            let raw_path = q.split('&').next().unwrap_or(q);
                            let decoded = percent_decode(raw_path);
                            if let Some(p) = panel_file(&roots, Path::new(&decoded)) {
                                serve_local_file(&mut stream, &p, &req);
                            } else {
                                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                            }
                        } else if target.is_empty() || target.starts_with('?') {
                            let raw_html = html_bg.lock().map(|g| {
                                served_bg.store(true, Ordering::Release);
                                g.clone()
                            }).unwrap_or_default();
                            let page = inject_prelude(&raw_html, &pid_bg).replace("/__nakroth_file?path=", &format!("{prefix}__nakroth_file?path="));
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nContent-Length: {}\r\n\r\n{}",
                                page.len(),
                                page
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        } else {
                            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            panel_id,
            title,
            url,
            html,
            outbound_to_webview: outbound,
            inbound_from_webview: rx_in,
            stop_flag,
            served,
        })
    }

    pub fn set_html(&self, new_html: String) {
        let changed = self
            .html
            .lock()
            .map(|mut g| {
                let diff = self.served.load(Ordering::Acquire) && *g != new_html;
                *g = new_html;
                diff
            })
            .unwrap_or(false);
        if changed {
            self.push_host_message(serde_json::json!({ "__nakroth_reload": true }));
        }
    }

    pub fn push_host_message(&self, msg: Value) {
        if let Ok(mut g) = self.outbound_to_webview.lock() {
            if msg["__nakroth_reload"] == true { g.retain(|v| v["__nakroth_reload"] != true); g.insert(0,msg); return; }
            if g.len() < 512 { g.push(msg); }
        }
    }

    pub fn take_outbound(&self) -> Vec<Value> {
        let Ok(mut queue) = self.outbound_to_webview.lock() else { return Vec::new() };
        if let Some(index) = queue.iter().rposition(|item| item["__nakroth_reload"] == true) {
            queue.drain(..=index);
            return vec![serde_json::json!({"__nakroth_reload":true})];
        }
        std::mem::take(&mut *queue)
    }

    pub fn drain_inbound_messages(&self) -> Vec<Value> {
        let mut out = Vec::new();
        while let Ok(v) = self.inbound_from_webview.try_recv() {
            out.push(v);
        }
        out
    }

    /// Launches Microsoft Edge WebView2 in clean frameless `--app=` mode pointed at this webview bridge.
    pub fn launch_edge_app_window(&self, cache_dir: &Path) -> bool {
        launch_edge_app_url(cache_dir, &self.url, 980, 700)
    }

    /// Opens a sleek frameless dark HTML5 Video / YouTube preview player window for Extension Detail videos.
    pub fn launch_video_preview_window(cache_dir: &Path, title: &str, media_url: &str) -> bool {
        let dir = cache_dir.join("media-preview");
        let safe_title = title.replace('<', "&lt;").replace('>', "&gt;");
        let safe_url = media_url.replace('"', "&quot;");
        let lower = media_url.to_ascii_lowercase();
        let embed_html = if lower.contains("youtube.com/watch?v=") || lower.contains("youtu.be/") {
            let vid = media_url
                .split("v=")
                .nth(1)
                .or_else(|| media_url.split("youtu.be/").nth(1))
                .unwrap_or("")
                .split('&')
                .next()
                .unwrap_or("")
                .split('?')
                .next()
                .unwrap_or("");
            format!(
                r#"<iframe src="https://www.youtube.com/embed/{vid}?autoplay=1" allow="autoplay; fullscreen" allowfullscreen style="width:100%;height:100%;border:0;border-radius:10px;background:#000"></iframe>"#
            )
        } else {
            format!(
                r#"<video src="{safe_url}" controls autoplay playsinline style="max-width:100%;max-height:100%;border-radius:10px;background:#000;box-shadow:0 20px 60px rgba(0,0,0,0.6)"></video>"#
            )
        };
        let html = format!(
            r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>{safe_title} — Nakroth Video Preview</title>
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{ background: #09090b; color: #e4e4e7; font-family: 'Segoe UI', system-ui, sans-serif; height: 100vh; display: flex; flex-direction: column; }}
  .bar {{ height: 42px; padding: 0 14px; display: flex; align-items: center; justify-content: space-between; background: #0f0f12; border-bottom: 1px solid #27272a; font-size: 13px; }}
  .bar a {{ color: #34d399; text-decoration: none; font-size: 12px; padding: 4px 10px; border: 1px solid #27272a; border-radius: 6px; }}
  .stage {{ flex: 1; display: flex; align-items: center; justify-content: center; padding: 16px; min-height: 0; }}
</style>
</head>
<body>
  <div class="bar">
    <span>{safe_title}</span>
    <a href="{safe_url}" target="_blank" rel="noreferrer">Open Original URL ↗</a>
  </div>
  <div class="stage">{embed_html}</div>
</body>
</html>"#
        );
        let preview_file = dir.join("video_preview.html");
        if std::fs::create_dir_all(&dir).is_err() || std::fs::write(&preview_file, html).is_err() {
            return false;
        }
        let file_url = format!("file:///{}", preview_file.to_string_lossy().replace('\\', "/"));
        launch_edge_app_url(cache_dir, &file_url, 960, 620)
    }
}

fn find_edge_executable() -> Option<std::path::PathBuf> {
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];
    candidates.iter().map(Path::new).find(|p| p.is_file()).map(Path::to_path_buf)
}

fn launch_edge_app_url(cache_dir: &Path, url: &str, width: u32, height: u32) -> bool {
    let Some(edge) = find_edge_executable() else {
        return false;
    };
    let edge_owned = edge.to_path_buf();
    let profile = cache_dir.join("webview2-profile");
    let url_owned = url.to_string();
    // Spawn off the UI thread so WebView2 window creation never re-enters GPUI's WndProc/RefCell borrow.
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(&profile);
        let mut cmd = Command::new(edge_owned);
        cmd.args([
            &format!("--app={url_owned}"),
            &format!("--user-data-dir={}", profile.display()),
            &format!("--window-size={width},{height}"),
            "--autoplay-policy=no-user-gesture-required",
            "--no-first-run",
            "--no-default-browser-check",
        ]);
        let _ = cmd.spawn();
    });
    true
}

fn read_panel_request(mut input: impl Read) -> std::io::Result<(String, Vec<u8>)> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        let n = input.read(&mut chunk)?;
        if n == 0 || bytes.len() > 16384 { return Err(std::io::ErrorKind::InvalidData.into()); }
        bytes.extend_from_slice(&chunk[..n]);
        if let Some(i) = bytes.windows(4).position(|x| x == b"\r\n\r\n") { break i + 4; }
    };
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let length = head.lines().filter_map(|s| s.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .map_or(Some(0), |(_, v)| v.trim().parse::<usize>().ok())
        .filter(|&n| n <= 4 * 1024 * 1024).ok_or(std::io::ErrorKind::InvalidData)?;
    let mut body = bytes.split_off(end);
    let read = body.len().min(length);
    body.resize(length, 0);
    input.read_exact(&mut body[read..])?;
    Ok((head, body))
}

fn panel_route<'a>(head: &'a str, authority: &str, prefix: &str) -> Option<(&'a str, &'a str)> {
    let mut lines = head.lines();
    let mut parts = lines.next()?.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?.strip_prefix(prefix)?;
    let mut host = false;
    let mut origin = false;
    for (key, value) in lines.filter_map(|s| s.split_once(':')) {
        if key.eq_ignore_ascii_case("host") {
            if host || value.trim() != authority { return None; }
            host = true;
        }
        if key.eq_ignore_ascii_case("origin") {
            if value.trim().strip_prefix("http://") != Some(authority) { return None; }
            origin = true;
        }
    }
    (host && (method == "GET" || (method == "POST" && origin && target == "__nakroth_msg"))).then_some((method, target))
}

fn panel_file(roots: &[PathBuf], path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || !roots.iter().any(|root| path.starts_with(root) || root.to_string_lossy().strip_prefix(r"\\?\").is_some_and(|p| path.starts_with(p))) { return None; }
    let resolved = path.canonicalize().ok()?;
    (resolved.is_file() && roots.iter().any(|root| resolved.starts_with(root))).then_some(resolved)
}

fn serve_local_file(stream: &mut std::net::TcpStream, p: &Path, req: &str) {
    if !p.is_file() {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nCross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: no-referrer\r\nContent-Length: 0\r\n\r\n");
        return;
    }
    let Ok(mut file) = std::fs::File::open(p) else {
        let _ = stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n");
        return;
    };
    let mime = guess_mime(p);
    let Ok(meta) = file.metadata() else { return };
    let total = meta.len() as usize;
    let range_hdr = req
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("range: bytes="))
        .and_then(|l| l.split_once('='))
        .map(|(_, v)| v.trim());

    if let Some(r_spec) = range_hdr {
        let (s_str, e_str) = r_spec.split_once('-').unwrap_or((r_spec, ""));
        let start = s_str.parse::<usize>().unwrap_or(0).min(total.saturating_sub(1));
        let end = if e_str.is_empty() {
            total.saturating_sub(1)
        } else {
            e_str.parse::<usize>().unwrap_or(total.saturating_sub(1)).min(total.saturating_sub(1))
        };
        if start > end || total == 0 || s_str.parse::<usize>().is_ok_and(|n| n >= total) {
            let _ = write!(stream, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\n\r\n");
            return;
        };
        let hdr = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nCross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: no-referrer\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\n\r\n",
            end - start + 1
        );
        let _ = stream.write_all(hdr.as_bytes());
        use std::io::{Seek, SeekFrom};
        if file.seek(SeekFrom::Start(start as u64)).is_ok() {
            let _ = std::io::copy(&mut file.take((end - start + 1) as u64), stream);
        }
    } else {
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nCross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: no-referrer\r\nAccept-Ranges: bytes\r\nContent-Length: {total}\r\n\r\n"
        );
        let _ = stream.write_all(hdr.as_bytes());
        let _ = std::io::copy(&mut file, stream);
    }
}

impl Drop for WebviewBridgeServer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

pub fn inject_prelude(html: &str, panel_id: &str) -> String {
    let cleaned = html.replace("file:////__nakroth_file", "/__nakroth_file")
        .replace("file:///__nakroth_file", "/__nakroth_file");
    let prelude = build_prelude(panel_id);
    if let Some(idx) = cleaned.to_ascii_lowercase().find("<head>") {
        let mut out = String::with_capacity(cleaned.len() + prelude.len());
        out.push_str(&cleaned[..idx + 6]);
        out.push_str(&prelude);
        out.push_str(&cleaned[idx + 6..]);
        out
    } else {
        format!("<!doctype html><html><head><meta charset=\"utf-8\">{prelude}</head><body class=\"vscode-dark\">{cleaned}</body></html>")
    }
}

pub(super) fn percent_encode_path(s: &str) -> String {
    s.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) { String::from(byte as char) } else { format!("%{byte:02X}") }).collect()
}

pub(super) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(val) = s.get(i + 1..i + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                out.push(val);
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

pub fn guess_mime(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "js" | "mjs" | "cjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "moc3" => "application/octet-stream",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_checks_origin_session_resource_roots_and_split_bodies() {
        let authority = "127.0.0.1:17000";
        let request = format!("POST /panel/__nakroth_msg HTTP/1.1\r\nHost: {authority}\r\nOrigin: http://{authority}\r\nContent-Length: 5\r\n\r\n");
        let (head, body) = read_panel_request(request.as_bytes().chain(&b"12345"[..])).unwrap();
        assert_eq!(body, b"12345");
        assert!(panel_route(&head, authority, "/panel/").is_some());
        assert!(panel_route(&head, authority, "/other/").is_none());
        assert!(panel_route(&head.replace("Origin: http://127.0.0.1", "Origin: http://example.net"), authority, "/panel/").is_none());
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").canonicalize().unwrap();
        assert!(panel_file(std::slice::from_ref(&root), &root.join("lib.rs")).is_some());
        assert!(panel_file(std::slice::from_ref(&root), &root.join("../Cargo.toml")).is_none());
    }

    #[test]
    fn webview_prelude_preserves_vscode_csp_and_fixes_file_prefix() {
        let raw = r#"<html><head><meta http-equiv="Content-Security-Policy" content="default-src 'none'"><script src="file:////__nakroth_file?path=C%3A%2Fapp.js"></script></head><body>Hi</body></html>"#;
        let out = inject_prelude(raw, "anime-panel");
        assert!(out.contains("window.acquireVsCodeApi"));
        assert!(out.contains("window.postMessage(data, window.location.origin)"));
        assert!(!out.contains("new MessageEvent("));
        assert!(out.contains("default-src 'none'"));
        assert!(out.contains("/__nakroth_file?path=C%3A%2Fapp.js"));
        assert!(!out.contains("file:////__nakroth_file"));
        assert_eq!(guess_mime(Path::new("model.wasm")), "application/wasm");
        assert_eq!(guess_mime(Path::new("voice.mp3")), "audio/mpeg");
    }
}
