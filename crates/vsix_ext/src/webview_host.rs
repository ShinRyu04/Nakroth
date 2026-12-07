//! Level 3 Lazy On-Demand Edge WebView2 Extension Host & Media Preview Player:
//! Zero RAM when idle. When a `.vsix` extension opens a Webview (`createWebviewPanel` or
//! `registerWebviewViewProvider`), starts a lightweight loopback HTTP + `acquireVsCodeApi()` bridge
//! on `127.0.0.1:<port>` with full MIME, HTTP Range audio/video streaming, CORS, CSP normalization,
//! and bidirectional `postMessage` synced straight back to the Node Extension Host!

use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

fn build_prelude(panel_id: &str) -> String {
    let safe_id = panel_id.replace('\'', "_").replace('"', "_");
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
}}
body.vscode-dark {{ background: var(--vscode-editor-background); color: var(--vscode-foreground); }}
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
        fetch('/__nakroth_msg', {{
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
        const res = await fetch('/__nakroth_poll');
        if (res.ok) {{
          const items = await res.json();
          for (const m of items) {{
            if (m && m.__nakroth_reload) {{
              window.location.reload();
              return;
            }}
            window.dispatchEvent(new MessageEvent('message', {{ data: m }}));
          }}
        }}
      }} catch (_) {{}}
      await new Promise(r => setTimeout(r, 120));
    }}
  }}
  pollHost();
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
}

impl WebviewBridgeServer {
    pub fn start(panel_id: String, title: String, initial_html: String) -> anyhow::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let url = format!("http://127.0.0.1:{port}/");

        let html = Arc::new(Mutex::new(initial_html));
        let outbound = Arc::new(Mutex::new(Vec::<Value>::new()));
        let (tx_in, rx_in) = mpsc::channel::<Value>();
        let stop_flag = Arc::new(AtomicBool::new(false));

        let html_bg = html.clone();
        let out_bg = outbound.clone();
        let stop_bg = stop_flag.clone();
        let pid_bg = panel_id.clone();

        std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(800)));
                        let mut buf = [0u8; 65_536];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        if n == 0 {
                            continue;
                        }
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let first_line = req.lines().next().unwrap_or("");
                        let mut parts = first_line.split_whitespace();
                        let method = parts.next().unwrap_or("GET");
                        let target = parts.next().unwrap_or("/");

                        if method == "OPTIONS" {
                            let _ = stream.write_all(
                                b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: *\r\nContent-Length: 0\r\n\r\n",
                            );
                        } else if method == "POST" && target.starts_with("/__nakroth_msg") {
                            if let Some((_, body)) = req.split_once("\r\n\r\n") {
                                if let Ok(v) = serde_json::from_str::<Value>(body.trim()) {
                                    let _ = tx_in.send(v);
                                }
                            }
                            let _ = stream.write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 2\r\n\r\n{}",
                            );
                        } else if target.starts_with("/__nakroth_poll") {
                            let drained: Vec<Value> = out_bg
                                .lock()
                                .map(|mut g| std::mem::take(&mut *g))
                                .unwrap_or_default();
                            let body = serde_json::to_string(&drained).unwrap_or_else(|_| "[]".into());
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nContent-Length: {}\r\n\r\n{}",
                                body.len(),
                                body
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        } else if let Some(q) = target.strip_prefix("/__nakroth_file?path=") {
                            let raw_path = q.split('&').next().unwrap_or(q);
                            let decoded = percent_decode(raw_path);
                            let p = PathBuf::from(&decoded);
                            serve_local_file(&mut stream, &p, &req);
                        } else {
                            let raw_html = html_bg.lock().map(|g| g.clone()).unwrap_or_default();
                            let page = inject_prelude(&raw_html, &pid_bg);
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nContent-Length: {}\r\n\r\n{}",
                                page.len(),
                                page
                            );
                            let _ = stream.write_all(resp.as_bytes());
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
        })
    }

    pub fn set_html(&self, new_html: String) {
        let changed = self
            .html
            .lock()
            .map(|mut g| {
                let diff = *g != new_html;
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
            g.push(msg);
        }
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

fn serve_local_file(stream: &mut std::net::TcpStream, p: &Path, req: &str) {
    if !p.is_file() {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\n\r\n");
        return;
    }
    let Ok(bytes) = std::fs::read(p) else {
        let _ = stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n");
        return;
    };
    let mime = guess_mime(p);
    let total = bytes.len();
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
        let slice = &bytes[start..=end];
        let hdr = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccess-Control-Allow-Origin: *\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\n\r\n",
            slice.len()
        );
        let _ = stream.write_all(hdr.as_bytes());
        let _ = stream.write_all(slice);
    } else {
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccess-Control-Allow-Origin: *\r\nAccept-Ranges: bytes\r\nContent-Length: {total}\r\n\r\n"
        );
        let _ = stream.write_all(hdr.as_bytes());
        let _ = stream.write_all(&bytes);
    }
}

impl Drop for WebviewBridgeServer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

pub fn inject_prelude(html: &str, panel_id: &str) -> String {
    // Strip restrictive VS Code CSP meta tags that block loopback http://127.0.0.1 assets & WASM/audio
    let mut cleaned = html.replace("file:////__nakroth_file", "/__nakroth_file")
        .replace("file:///__nakroth_file", "/__nakroth_file");
    let low = cleaned.to_ascii_lowercase();
    if let Some(meta_pos) = low.find("http-equiv=\"content-security-policy\"").or_else(|| low.find("http-equiv='content-security-policy'")) {
        if let Some(tag_start) = cleaned[..meta_pos].rfind("<meta") {
            if let Some(tag_end_rel) = cleaned[meta_pos..].find('>') {
                let tag_end = meta_pos + tag_end_rel + 1;
                cleaned.replace_range(tag_start..tag_end, "<!-- nakroth-csp-relaxed -->");
            }
        }
    }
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

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(val) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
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
    fn webview_prelude_relaxes_vscode_csp_and_fixes_file_prefix() {
        let raw = r#"<html><head><meta http-equiv="Content-Security-Policy" content="default-src 'none'"><script src="file:////__nakroth_file?path=C%3A%2Fapp.js"></script></head><body>Hi</body></html>"#;
        let out = inject_prelude(raw, "anime-panel");
        assert!(out.contains("window.acquireVsCodeApi"));
        assert!(out.contains("nakroth-csp-relaxed"));
        assert!(out.contains("/__nakroth_file?path=C%3A%2Fapp.js"));
        assert!(!out.contains("file:////__nakroth_file"));
        assert_eq!(guess_mime(Path::new("model.wasm")), "application/wasm");
        assert_eq!(guess_mime(Path::new("voice.mp3")), "audio/mpeg");
    }
}
