//! Opt-in desktop integration probe. Run in its own test process with a disposable profile.
use super::*;
use gpui::{canvas, div, prelude::*, px, App, Application, Context, WindowOptions};
use std::time::{Duration, Instant};
use vsix_ext::node_host::{NodeExtensionHost, NodeHostEvent};
use vsix_ext::webview_host::WebviewBridgeServer;

struct Fixture {
    host: NodeExtensionHost,
    extension: std::path::PathBuf,
    panel: Rc<EmbeddedPanel>,
    server: Option<WebviewBridgeServer>,
    html: bool,
    result: Rc<RefCell<String>>,
    reads: u32,
    phase: u8,
    since: Instant,
}

// The marker is placed in the disposable page only. Inspect just that point when
// it belongs to the fixture, never another window or a user's actual session.
fn sample_marker(window: &Window, rect: RECT) -> Option<u32> {
    use std::ffi::c_void;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn ClientToScreen(w: *mut c_void, p: *mut Point) -> i32;
        fn WindowFromPoint(p: Point) -> *mut c_void;
        fn IsChild(parent: *mut c_void, child: *mut c_void) -> i32;
        fn GetDC(w: *mut c_void) -> *mut c_void;
        fn ReleaseDC(w: *mut c_void, dc: *mut c_void) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn GetPixel(dc: *mut c_void, x: i32, y: i32) -> u32;
    }
    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw() else {
        return None;
    };
    let hwnd = handle.hwnd.get() as *mut c_void;
    let mut at = Point {
        x: rect.left + 12,
        y: rect.top + 12,
    };
    // SAFETY: the GPUI window owns the handle on this thread. Release the temporary DC immediately.
    unsafe {
        if ClientToScreen(hwnd, &mut at) == 0 {
            return None;
        }
        let front = WindowFromPoint(at);
        if front != hwnd && IsChild(hwnd, front) == 0 {
            return None;
        }
        let null = std::ptr::null_mut();
        let dc = GetDC(null);
        if dc.is_null() {
            return None;
        }
        let color = GetPixel(dc, at.x, at.y);
        ReleaseDC(null, dc);
        Some(color)
    }
}

impl Fixture {
    fn poll(&mut self, window: &mut Window) -> Result<bool, String> {
        if !self.host.is_alive() {
            return Err("extension host exited".into());
        }
        for event in self.host.drain_events() {
            match event {
                NodeHostEvent::WebviewOpen { panel_id, title, .. } => {
                    self.server = Some(
                        WebviewBridgeServer::start(
                            panel_id,
                            title,
                            String::new(),
                            uuid::Uuid::new_v4().simple().to_string(),
                            vec![self.extension.clone()],
                        )
                        .map_err(|e| e.to_string())?,
                    );
                }
                NodeHostEvent::WebviewMeta { panel_id, field, value } if field == "options" => {
                    if let Some(server) = self.server.as_ref().filter(|s| s.panel_id == panel_id) { server.set_options(&value); }
                }
                NodeHostEvent::WebviewHtml { html, .. } => {
                    if let Some(s) = &self.server {
                        self.html = !html.is_empty();
                        s.set_html(html)
                    }
                }
                NodeHostEvent::WebviewPostMessage { payload, .. } => {
                    if let Some(s) = &self.server {
                        s.push_host_message(payload)
                    }
                }
                NodeHostEvent::Activated { ok: false, .. } => {
                    return Err("extension activation failed".into())
                }
                _ => {}
            }
        }
        if let Some(s) = &self.server {
            self.panel.forward(&self.host, s, self.phase != 1)
        }
        if let Some(e) = self.panel.error.borrow().as_ref() {
            return Err(e.clone());
        }
        if self.phase == 1 && self.since.elapsed() >= Duration::from_millis(350) {
            self.phase = 2;
            self.since = Instant::now();
        }
        if self.phase == 1 || !self.panel.ready.get() {
            return Ok(false);
        }
        let state = self.result.borrow().clone();
        let controls = state.parse::<usize>().unwrap_or_default();
        if controls >= 2 {
            let color = self.panel.frame.get().and_then(|r| sample_marker(window, r));
            if self.reads % 5 == 0 {
                eprintln!(
                    "GPUI preview phase={} visible controls={controls} marker={color:?}",
                    self.phase
                )
            }
            self.reads += 1;
            if let Some(c) = color {
                if (c & 255) > 200 && ((c >> 8) & 255) < 60 && ((c >> 16) & 255) > 175 {
                    if self.phase == 2 {
                        eprintln!("GPUI controls visible again after hide and resize");
                        return Ok(true);
                    }
                    self.phase = 1;
                    self.panel.hide();
                    self.since = Instant::now();
                }
            }
            return Ok(false);
        }
        let Some(controller) = self.panel.controller.borrow().clone() else {
            return Ok(false);
        };
        let out = self.result.clone();
        let complete = webview2_com::ExecuteScriptCompletedHandler::create(Box::new(move |status, s| {
            status?;
            *out.borrow_mut() = s;
            Ok(())
        }));
        let script = r#"(()=>{
            const controls=Array.from(document.querySelectorAll('button,textarea,input,[contenteditable=true],[role=button]')).filter(el=>el.offsetWidth>1&&el.offsetHeight>1);
            if(controls.length<2 || document.getElementById('claude-error')?.innerText) return 0;
            const first=controls.find(el=>!el.disabled && el.tabIndex>=0);
            if(!first)return 0;
            first.focus({preventScroll:true});
            if(document.activeElement!==first)return 0;
            if(!document.querySelector('#nk-test-marker')){
                const b=document.createElement('button');b.id='nk-test-marker';b.style.cssText='position:fixed;left:0;top:0;width:40px;height:40px;z-index:2147483647;border:0';
                b.onclick=()=>b.style.setProperty('background','rgb(252,12,221)','important');document.body.append(b);b.click();
            }
            return controls.length;
        })()"#;
        // SAFETY: the disposable controller and completion handler live on this GPUI thread.
        unsafe {
            controller
                .CoreWebView2()
                .and_then(|web| web.ExecuteScript(&HSTRING::from(script), &complete))
        }
        .map_err(|e| e.to_string())?;
        Ok(false)
    }
}

impl Render for Fixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .size_full()
            .bg(gpui::rgb(0x101015))
            .p(px(if self.phase == 2 { 54. } else { 32. }));
        if let Some(server) = self.server.as_ref().filter(|_| self.html && self.phase != 1) {
            let url = server.url.clone();
            let panel = self.panel.clone();
            root = root.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| panel.place(window, bounds, &url),
                )
                .size_full(),
            );
        }
        root
    }
}

#[test]
#[ignore = "requires Windows desktop and isolated local extension fixture"]
fn gpui_claude_visibility_and_reveal() {
    super::configure_windowed_webviews();
    let ext = std::path::PathBuf::from(
        std::env::var_os("NAKROTH_TEST_WEBVIEW_EXTENSION").expect("test extension path"),
    );
    let root = std::env::temp_dir().join(format!("nk-gpui-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    paths::set_override_root(root.clone()).unwrap();
    let pkg: serde_json::Value =
        serde_json::from_slice(&std::fs::read(ext.join("package.json")).unwrap()).unwrap();
    let id = format!(
        "{}.{}",
        pkg["publisher"].as_str().unwrap(),
        pkg["name"].as_str().unwrap()
    );
    let view = pkg["contributes"]["views"]
        .as_object()
        .unwrap()
        .values()
        .filter_map(|v| v.as_array())
        .flatten()
        .find(|v| v["type"] == "webview")
        .unwrap();
    let host = NodeExtensionHost::spawn(
        &root.join("cache"),
        &root,
        &[(id, ext.clone(), ext.join(pkg["main"].as_str().unwrap()))],
    )
    .unwrap();
    host.open_webview_view(view["id"].as_str().unwrap(), "Test panel");
    let passed = Rc::new(Cell::new(false));
    let success = passed.clone();
    Application::new().run(move |cx: &mut App| {
        let opts = WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(Bounds::centered(
                None,
                gpui::size(px(670.), px(520.)),
                cx,
            ))),
            focus: false,
            window_background: gpui::WindowBackgroundAppearance::Blurred,
            ..Default::default()
        };
        let handle = cx
            .open_window(opts, move |_, cx| {
                cx.new(|_| Fixture {
                    host,
                    extension: ext,
                    panel: Rc::default(),
                    server: None,
                    html: false,
                    result: Rc::default(),
                    reads: 0,
                    phase: 0,
                    since: Instant::now(),
                })
            })
            .unwrap();
        cx.spawn(async move |cx| {
            let start = Instant::now();
            loop {
                cx.background_executor().timer(Duration::from_millis(120)).await;
                let result = handle.update(cx, |fixture, window, cx| {
                    let r = fixture.poll(window);
                    cx.notify();
                    r
                });
                match result {
                    Ok(Ok(true)) => {
                        success.set(true);
                        break;
                    }
                    Ok(Ok(false)) if start.elapsed() < Duration::from_secs(19) => {}
                    other => {
                        eprintln!("Preview check failed: {other:?}");
                        break;
                    }
                }
            }
            let _ = cx.update(|cx| cx.quit());
        })
        .detach();
    });
    assert!(
        passed.get(),
        "GPUI must display the embedded panel after a visibility cycle"
    );
}
