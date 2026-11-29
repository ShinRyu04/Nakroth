//! Nakroth Built-in Native Rust Live Server (`Go Live` + Auto Live-Reload, < 1 MB RAM).
//!
//! Serves workspace static files over HTTP (`127.0.0.1:5500+`), injects a tiny 10-line live-reload
//! polling script into `.html` responses, and triggers instant browser reload whenever any file is saved!

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const LIVE_RELOAD_SNIPPET: &str = r#"<script>(function(){let v=null;setInterval(async()=>{try{const r=await fetch('/__nakroth_reload_ver',{cache:'no-store'});const t=await r.text();if(v!==null&&t!==v)location.reload();v=t;}catch(_){}},700);})();</script>"#;

pub struct NativeLiveServer {
    pub port: u16,
    pub root: PathBuf,
    running: Arc<AtomicBool>,
    reload_ver: Arc<AtomicU64>,
}

impl NativeLiveServer {
    /// Starts a lightweight local HTTP server bound to `127.0.0.1`, preferring port 5500..5540.
    pub fn start(root: PathBuf) -> anyhow::Result<Self> {
        let mut bound = None;
        for port in 5500..=5540 {
            if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
                let _ = listener.set_nonblocking(true);
                bound = Some((port, listener));
                break;
            }
        }
        let (port, listener) = bound.ok_or_else(|| anyhow::anyhow!("No free port in 5500..5540"))?;
        let running = Arc::new(AtomicBool::new(true));
        let reload_ver = Arc::new(AtomicU64::new(1));
        let run_bg = Arc::clone(&running);
        let ver_bg = Arc::clone(&reload_ver);
        let root_bg = root.clone();

        thread::spawn(move || {
            while run_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));
                        let mut buf = [0u8; 4096];
                        if let Ok(n) = stream.read(&mut buf) {
                            if n > 0 {
                                let req = String::from_utf8_lossy(&buf[..n]);
                                let req_path = req
                                    .lines()
                                    .next()
                                    .and_then(|l| l.split_whitespace().nth(1))
                                    .unwrap_or("/");
                                let clean_path = req_path.split('?').next().unwrap_or("/");
                                if clean_path == "/__nakroth_reload_ver" {
                                    let ver_str = ver_bg.load(Ordering::Relaxed).to_string();
                                    let resp = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                        ver_str.len(),
                                        ver_str
                                    );
                                    let _ = stream.write_all(resp.as_bytes());
                                } else if let Some((mime, body)) =
                                    serve_static_file(&root_bg, clean_path)
                                {
                                    let header = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        body.len()
                                    );
                                    let _ = stream.write_all(header.as_bytes());
                                    let _ = stream.write_all(&body);
                                } else {
                                    let msg = b"404 Not Found - Nakroth Live Server";
                                    let header = format!(
                                        "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        msg.len()
                                    );
                                    let _ = stream.write_all(header.as_bytes());
                                    let _ = stream.write_all(msg);
                                }
                            }
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            port,
            root,
            running,
            reload_ver,
        })
    }

    pub fn url_for(&self, rel_path: Option<&str>) -> String {
        match rel_path {
            Some(r) if !r.trim().is_empty() => {
                let clean = r.trim_start_matches('/').replace('\\', "/");
                format!("http://127.0.0.1:{}/{clean}", self.port)
            }
            _ => format!("http://127.0.0.1:{}/", self.port),
        }
    }

    /// Triggers an immediate auto-reload in all connected browser tabs.
    pub fn notify_reload(&self) {
        self.reload_ver.fetch_add(1, Ordering::Relaxed);
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

impl Drop for NativeLiveServer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

pub fn serve_static_file(root: &Path, req_path: &str) -> Option<(&'static str, Vec<u8>)> {
    let decoded = req_path.trim_start_matches('/').replace("%20", " ");
    let mut candidate = if decoded.is_empty() {
        root.join("index.html")
    } else {
        root.join(&decoded)
    };
    if candidate.is_dir() {
        candidate = candidate.join("index.html");
    }
    let canon_root = std::fs::canonicalize(root).ok()?;
    let canon_file = std::fs::canonicalize(&candidate).ok()?;
    if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
        return None;
    }
    let mime = mime_for_path(&canon_file);
    let mut bytes = std::fs::read(&canon_file).ok()?;
    if mime.starts_with("text/html") {
        let html = String::from_utf8_lossy(&bytes);
        let injected = if let Some(pos) = html.rfind("</body>") {
            format!("{}{LIVE_RELOAD_SNIPPET}{}", &html[..pos], &html[pos..])
        } else {
            format!("{html}{LIVE_RELOAD_SNIPPET}")
        };
        bytes = injected.into_bytes();
    }
    Some((mime, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_mime_types_and_injects_live_reload_into_html() {
        assert_eq!(mime_for_path(Path::new("index.html")), "text/html; charset=utf-8");
        assert_eq!(mime_for_path(Path::new("app.js")), "application/javascript; charset=utf-8");
        assert_eq!(mime_for_path(Path::new("logo.svg")), "image/svg+xml");
        let tmp = std::env::temp_dir().join("nakroth_live_srv_test");
        let _ = std::fs::create_dir_all(&tmp);
        let html_file = tmp.join("index.html");
        std::fs::write(&html_file, "<html><body><h1>Hi</h1></body></html>").unwrap();
        let (mime, body) = serve_static_file(&tmp, "/").expect("serves index.html");
        assert!(mime.starts_with("text/html"));
        let txt = String::from_utf8(body).unwrap();
        assert!(txt.contains("__nakroth_reload_ver"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
