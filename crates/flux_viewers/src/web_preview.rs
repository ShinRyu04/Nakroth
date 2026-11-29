use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewViewportPreset {
    Desktop,
    Tablet768,
    Mobile390,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PickedDomElement {
    pub tag_name: String,
    pub id: Option<String>,
    pub class_list: Vec<String>,
    pub css_selector: String,
    pub outer_html_snippet: String,
    pub width: f32,
    pub height: f32,
}

impl PickedDomElement {
    pub fn context_chip_label(&self) -> String {
        let mut s = format!("⌖ <{}", self.tag_name.to_ascii_lowercase());
        if let Some(first_cls) = self.class_list.first() {
            s.push('.');
            s.push_str(first_cls);
        }
        s.push('>');
        s
    }

    pub fn format_for_ai_agent(&self) -> String {
        format!(
            "User picked DOM element `{}` ({}×{}px) via Design Picker:\nSelector: `{}`\n```html\n{}\n```",
            self.context_chip_label(),
            self.width,
            self.height,
            self.css_selector,
            self.outer_html_snippet
        )
    }
}

/// Embedded DOM Design Picker JS injected ONLY when `[ ⌖ Design Picker ]` is active.
/// Highlights hovered elements with Abyssal Crimson (`#ff1f4b`) overlay.
pub const DESIGN_PICKER_JS: &str = r#"
(() => {
  if (window.__nakrothPickerActive) return;
  window.__nakrothPickerActive = true;
  const box = document.createElement('div');
  box.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;background:rgba(255,31,75,0.22);border:2px solid #ff1f4b;box-sizing:border-box;';
  document.body.appendChild(box);
  document.addEventListener('mousemove', (e) => {
    const el = document.elementFromPoint(e.clientX, e.clientY);
    if (!el || el === box) return;
    const r = el.getBoundingClientRect();
    box.style.left = r.left + 'px'; box.style.top = r.top + 'px';
    box.style.width = r.width + 'px'; box.style.height = r.height + 'px';
  }, true);
  document.addEventListener('click', (e) => {
    e.preventDefault(); e.stopPropagation();
    const el = e.target;
    const r = el.getBoundingClientRect();
    const payload = {
      tag_name: el.tagName,
      id: el.id || null,
      class_list: Array.from(el.classList || []),
      css_selector: el.id ? '#' + el.id : el.tagName.toLowerCase(),
      outer_html_snippet: (el.outerHTML || '').slice(0, 400),
      width: r.width, height: r.height
    };
    if (window.ipc) window.ipc.postMessage(JSON.stringify(payload));
  }, true);
})();
"#;

/// Lightweight ephemeral HTTP static file server for zero-CORS `.html` preview.
/// Spawned lazily ONLY when Web Preview opens; stopped immediately on Drop.
pub struct LazyStaticServer {
    pub port: u16,
    stop_flag: Arc<AtomicBool>,
}

impl LazyStaticServer {
    pub fn start(root_dir: PathBuf) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = stop_flag.clone();

        thread::spawn(move || {
            while !stop_clone.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let mut buf = [0u8; 2048];
                        if let Ok(n) = stream.read(&mut buf) {
                            let req = String::from_utf8_lossy(&buf[..n]);
                            let path_seg = req
                                .lines()
                                .next()
                                .and_then(|l| l.split_whitespace().nth(1))
                                .unwrap_or("/");
                            let rel = path_seg.trim_start_matches('/');
                            let rel = if rel.is_empty() { "index.html" } else { rel };
                            let safe_rel = rel.replace("..", "");
                            let target = root_dir.join(&safe_rel);
                            let (status, mime, body) = if target.is_file() {
                                let b = std::fs::read(&target).unwrap_or_default();
                                ("200 OK", mime_for_path(&target), b)
                            } else {
                                ("404 Not Found", "text/plain", b"Not Found".to_vec())
                            };
                            let header = format!(
                                "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            );
                            let _ = stream.write_all(header.as_bytes());
                            let _ = stream.write_all(&body);
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self { port, stop_flag })
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for LazyStaticServer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

fn mime_for_path(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        _ => "application/octet-stream",
    }
}
