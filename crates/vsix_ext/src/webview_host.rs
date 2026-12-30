//! Loopback transport for an extension panel and its declared resources.

use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

#[derive(Clone, PartialEq, serde::Serialize)]
pub struct WebviewTheme {
    pub id: String,
    pub light: bool,
    pub colors: std::collections::BTreeMap<&'static str, String>,
}

fn build_prelude(panel_id: &str, theme: Option<&WebviewTheme>) -> String {
    let initial_theme = serde_json::to_string(&theme).unwrap_or_else(|_| "null".into())
        .replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026");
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
body.vscode-dark, body.vscode-light {{ font-family: var(--vscode-font-family); font-size: var(--vscode-font-size); background: var(--vscode-editor-background); color: var(--vscode-foreground); }}
</style>
<script>
(function(){{
  const STATE_KEY = 'nakroth_wv_state_{safe_id}:' + window.location.pathname;
  let _state = undefined;
  try {{
    const raw = sessionStorage.getItem(STATE_KEY);
    if (raw) _state = JSON.parse(raw);
  }} catch (_) {{}}
  // JSON cannot carry typed arrays, so binary parts cross the bridge as base64. Indexes match VS Code's view types.
  const BUFFER = '$$nakroth_buffer$$';
  const VIEWS = [ArrayBuffer, Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array,
    Uint32Array, Float32Array, Float64Array, BigInt64Array, BigUint64Array];
  const pack = (_, value) => {{
    if (!value || typeof value !== 'object') return value;
    const type = VIEWS.findIndex(view => value instanceof view);
    if (type < 0) return value;
    const bytes = type ? new Uint8Array(value.buffer, value.byteOffset, value.byteLength) : new Uint8Array(value);
    let raw = '';
    for (let i = 0; i < bytes.length; i += 32768) raw += String.fromCharCode(...bytes.subarray(i, i + 32768));
    return {{[BUFFER]: btoa(raw), type}};
  }};
  const unpack = value => {{
    if (!value || typeof value !== 'object') return value;
    if (typeof value[BUFFER] === 'string') {{
      const buffer = Uint8Array.from(atob(value[BUFFER]), ch => ch.charCodeAt(0)).buffer;
      return value.type ? new VIEWS[value.type](buffer) : buffer;
    }}
    for (const key of Object.keys(value)) value[key] = unpack(value[key]);
    return value;
  }};
  let acquired = false;
  window.acquireVsCodeApi = function() {{
    if (acquired) throw Error('An instance of the VS Code API has already been acquired');
    acquired = true;
    return Object.freeze({{
      postMessage: function(msg) {{
        const body = JSON.stringify(msg, pack) ?? 'null';
        if (window.chrome?.webview) {{ window.chrome.webview.postMessage({{kind:'message', data:JSON.parse(body)}}); return; }}
        fetch('./__nakroth_msg', {{
          method: 'POST',
          headers: {{ 'Content-Type': 'application/json' }},
          body
        }}).catch(() => {{}});
      }},
      getState: function() {{ return _state; }},
      setState: function(s) {{
        _state = s;
        try {{
          if (s === undefined) sessionStorage.removeItem(STATE_KEY);
          else sessionStorage.setItem(STATE_KEY, JSON.stringify(s));
        }} catch (_) {{}}
        return s;
      }}
    }});
  }};
  let activeTheme = {initial_theme};
  function applyTheme() {{
    const root = document.documentElement;
    const light = !!activeTheme?.light;
    if (root) {{
      root.style.colorScheme = light ? 'light' : 'dark';
      for (const [key, value] of Object.entries(activeTheme?.colors || {{}})) {{
        if (/^[a-zA-Z0-9-]+$/.test(key) && /^#[a-fA-F0-9]{{6}}$/.test(value)) {{
          root.style.setProperty('--vscode-' + key, value);
        }}
      }}
    }}
    const body = document.body;
    if (!body) return;
    const kind = light ? 'vscode-light' : 'vscode-dark';
    body.classList.remove(light ? 'vscode-dark' : 'vscode-light');
    body.classList.add(kind);
    body.dataset.vscodeThemeKind = kind;
    body.dataset.vscodeThemeId = activeTheme?.id || '';
  }}
  applyTheme();
  document.addEventListener('DOMContentLoaded', applyTheme, {{once:true}});
  const pending = [];
  let listening = false;
  const listen = window.addEventListener.bind(window);
  const deliver = data => window.postMessage(data, window.location.origin);
  const flush = () => pending.splice(0).forEach(deliver);
  window.addEventListener = function(type, handler, opts) {{
    listen(type, handler, opts);
    if (type === 'message' && handler && !listening) {{
      listening = true;
      flush();
    }}
  }};
  const onmessage = Object.getOwnPropertyDescriptor(window, 'onmessage');
  if (onmessage?.configurable && onmessage.set) {{
    Object.defineProperty(window, 'onmessage', {{...onmessage, set(handler) {{
      onmessage.set.call(this, handler);
      if (this.onmessage) flush();
    }}}});
  }}
  function receive(batch) {{
    if (batch.reload) {{ window.location.reload(); return false; }}
    if (batch.theme) {{ activeTheme = batch.theme; applyTheme(); }}
    for (const data of batch.messages.map(unpack)) {{
      if (listening || window.onmessage) deliver(data);
      else if (pending.length < 512) pending.push(data);
    }}
    return true;
  }}
  async function pollHost() {{
    while (true) {{
      try {{
        const res = await fetch('./__nakroth_poll');
        if (res.ok && !receive(await res.json())) return;
      }} catch (_) {{}}
      await new Promise(r => setTimeout(r, 120));
    }}
  }}
  if (window.chrome?.webview) {{
    window.chrome.webview.addEventListener('message', e => receive(e.data));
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

#[derive(Default, serde::Serialize)]
pub struct WebviewBatch {
    pub reload: bool,
    pub messages: Vec<Value>,
    pub theme: Option<WebviewTheme>,
}

#[derive(Default)]
struct WebviewQueue {
    current_theme: Option<WebviewTheme>,
    batch: WebviewBatch,
}

fn drain_outbound(outbound: &Mutex<WebviewQueue>) -> WebviewBatch {
    let Ok(mut queue) = outbound.lock() else { return WebviewBatch::default() };
    // The replacement document must receive messages queued during navigation.
    if std::mem::take(&mut queue.batch.reload) {
        return WebviewBatch { reload: true, ..Default::default() };
    }
    std::mem::take(&mut queue.batch)
}

#[derive(Clone, PartialEq)]
struct PanelOptions {
    local_resource_roots: Vec<PathBuf>,
    scripts: bool,
    forms: bool,
}

impl PanelOptions {
    fn from_host(value: &Value, allowed: &[PathBuf]) -> Self {
        let scripts = value["enableScripts"] == true;
        let forms = value["enableForms"].as_bool().unwrap_or(scripts);
        let local_resource_roots = match value.get("localResourceRoots") {
            None | Some(Value::Null) => allowed.to_vec(),
            Some(roots) => roots.as_array().into_iter().flatten().take(64).filter_map(|uri| {
                if uri["scheme"] != "file" || uri["authority"].as_str().is_some_and(|s| !s.is_empty()) { return None; }
                let raw = uri["fsPath"].as_str().or_else(|| uri["path"].as_str())?;
                let raw = if cfg!(windows) && raw.starts_with('/') && raw.as_bytes().get(2) == Some(&b':') { &raw[1..] } else { raw };
                let path = Path::new(raw);
                if !path.is_absolute() { return None; }
                let canonical = path.canonicalize().ok()?;
                allowed.iter().any(|root| within_root(&canonical, root)).then_some(canonical)
            }).collect(),
        };
        Self { local_resource_roots, scripts, forms }
    }
}

pub struct WebviewBridgeServer {
    pub panel_id: String,
    pub title: String,
    pub url: String,
    html: Arc<Mutex<String>>,
    allowed_roots: Vec<PathBuf>,
    options: Arc<Mutex<PanelOptions>>,
    outbound_to_webview: Arc<Mutex<WebviewQueue>>,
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

        let options = Arc::new(Mutex::new(PanelOptions { local_resource_roots: roots.clone(), scripts: false, forms: false }));
        let options_bg = options.clone();
        let html = Arc::new(Mutex::new(initial_html));
        let served = Arc::new(AtomicBool::new(false));
        let served_bg = served.clone();
        let outbound = Arc::new(Mutex::new(WebviewQueue::default()));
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
                            let drained = drain_outbound(&out_bg);
                            let body = serde_json::to_string(&drained).unwrap_or_else(|_| r#"{"messages":[]}"#.into());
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
                            let resource = options_bg.lock().ok().and_then(|opts| panel_file(&opts.local_resource_roots, Path::new(&path)));
                            if let Some(p) = resource {
                                serve_local_file(&mut stream, &p, &req);
                            } else {
                                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                            }
                        } else if let Some(q) = target.strip_prefix("__nakroth_file?path=") {
                            let raw_path = q.split('&').next().unwrap_or(q);
                            let decoded = percent_decode(raw_path);
                            let resource = options_bg.lock().ok().and_then(|opts| panel_file(&opts.local_resource_roots, Path::new(&decoded)));
                            if let Some(p) = resource {
                                serve_local_file(&mut stream, &p, &req);
                            } else {
                                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                            }
                        } else if target.is_empty() || target.starts_with('?') {
                            let raw_html = html_bg.lock().map(|g| {
                                served_bg.store(true, Ordering::Release);
                                g.clone()
                            }).unwrap_or_default();
                            let theme = out_bg.lock().ok().and_then(|queue| queue.current_theme.clone());
                            let Ok(options) = options_bg.lock().map(|opts| opts.clone()) else { continue };
                            let page = inject_themed_prelude(&raw_html, &pid_bg, theme.as_ref(), options.scripts, options.forms).replace("/__nakroth_file?path=", &format!("{prefix}__nakroth_file?path="));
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
            options,
            allowed_roots: roots,
            outbound_to_webview: outbound,
            inbound_from_webview: rx_in,
            stop_flag,
            served,
        })
    }

    pub fn set_options(&self, value: &Value) {
        let next = PanelOptions::from_host(value, &self.allowed_roots);
        let Ok(mut options) = self.options.lock() else { return };
        if *options == next { return; }
        *options = next;
        drop(options);
        if self.served.load(Ordering::Acquire) {
            if let Ok(mut queue) = self.outbound_to_webview.lock() { queue.batch.reload = true; }
        }
    }

    pub fn set_theme(&self, theme: WebviewTheme) {
        if let Ok(mut queue) = self.outbound_to_webview.lock() {
            if queue.current_theme.as_ref() == Some(&theme) { return; }
            if self.served.load(Ordering::Acquire) {
                queue.batch.theme = Some(theme.clone());
            }
            queue.current_theme = Some(theme);
        }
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
            if let Ok(mut queue) = self.outbound_to_webview.lock() {
                queue.batch.reload = true;
            }
        }
    }

    pub fn push_host_message(&self, msg: Value) {
        if let Ok(mut queue) = self.outbound_to_webview.lock() {
            if queue.batch.messages.len() < 512 { queue.batch.messages.push(msg); }
        }
    }

    pub fn take_outbound(&self) -> WebviewBatch {
        drain_outbound(&self.outbound_to_webview)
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

fn within_root(path: &Path, root: &Path) -> bool {
    if path.starts_with(root) { return true; }
    let strip = |p: &Path| p.to_string_lossy().strip_prefix(r"\\?\").map(str::to_owned);
    match (strip(path), strip(root)) {
        (Some(p), Some(r)) => Path::new(&p).starts_with(Path::new(&r)),
        (Some(p), None) => Path::new(&p).starts_with(root),
        (None, Some(r)) => path.starts_with(Path::new(&r)),
        (None, None) => false,
    }
}

fn panel_file(roots: &[PathBuf], path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() { return None; }
    let resolved = path.canonicalize().ok()?;
    (resolved.is_file() && roots.iter().any(|root| within_root(&resolved, root))).then_some(resolved)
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
    inject_themed_prelude(html, panel_id, None, true, true)
}

fn inject_themed_prelude(html: &str, panel_id: &str, theme: Option<&WebviewTheme>, scripts: bool, forms: bool) -> String {
    let cleaned = html.replace("file:////__nakroth_file", "/__nakroth_file")
        .replace("file:///__nakroth_file", "/__nakroth_file");
    let mut prelude = build_prelude(panel_id, theme);
    if !scripts {
        prelude.push_str(r#"<meta http-equiv="Content-Security-Policy" content="script-src 'none'; object-src 'none'; frame-src 'none'; worker-src 'none'">"#);
    }
    if !forms {
        prelude.push_str(r#"<meta http-equiv="Content-Security-Policy" content="form-action 'none'">"#);
    }
    let prefix = cleaned.trim_start();
    let prefix = if prefix.get(..9).is_some_and(|s| s.eq_ignore_ascii_case("<!doctype")) {
        prefix.split_once('>').map_or(prefix, |(_, tail)| tail.trim_start())
    } else { prefix };
    let prefix = if prefix.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("<html")) {
        prefix.split_once('>').map_or(prefix, |(_, tail)| tail.trim_start())
    } else { prefix };
    if prefix.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("<head>")) {
        let idx = cleaned.len() - prefix.len();
        let mut out = String::with_capacity(cleaned.len() + prelude.len());
        out.push_str(&cleaned[..idx + 6]);
        out.push_str(&prelude);
        out.push_str(&cleaned[idx + 6..]);
        out
    } else {
        format!("<!doctype html><html><head><meta charset=\"utf-8\">{prelude}</head><body>{cleaned}</body></html>")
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
    fn nk02_webview_delivers_early_init_to_late_message_handlers_in_order() {
        let prelude = build_prelude("fixture", None);
        let script = prelude.split_once("<script>").unwrap().1.split_once("</script>").unwrap().0;
        let fixture = r#"
            const assert = require('node:assert/strict');
            for (const property of [true, false]) {
                const events = {}, received = [];
                let incoming, handler;
                const window = {
                    location: {origin:'fixture'},
                    chrome: {webview: {addEventListener(_, fn){incoming=fn}, postMessage(){}}},
                    addEventListener(type, fn){events[type]=fn},
                    get onmessage(){return handler}, set onmessage(fn){handler=fn},
                    postMessage(data){(handler || events.message)({data})}
                };
                const document = {addEventListener(){}};
                /* bridge */
                events.load();
                incoming({data:{messages:['init']}});
                const receive = e => received.push(e.data);
                if (property) window.onmessage = receive;
                else window.addEventListener('message', receive);
                incoming({data:{messages:['next']}});
                setImmediate(() => assert.deepEqual(received, ['init','next']));
            }"#;
        let status = Command::new("node").arg("-e").arg(fixture.replace("/* bridge */", script)).status().unwrap();
        assert!(status.success());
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
