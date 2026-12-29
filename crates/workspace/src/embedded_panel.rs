// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/webview/windows.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
use gpui::{Bounds, Pixels, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2Controller,
};
use webview2_com::{
    take_pwstr, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, WebMessageReceivedEventHandler,
};
use webview_windows::core::{HSTRING, PCWSTR, PWSTR};
use webview_windows::Win32::Foundation::{E_POINTER, HWND, RECT};

/// GPUI's composition target paints above child HWNDs. Use its other Direct3D
/// presentation path so native WebView2 controls are visible and clickable.
pub fn configure_windowed_webviews() {
    if std::env::var_os("GPUI_DISABLE_DIRECT_COMPOSITION").is_none() {
        std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "1");
    }
}

#[derive(Default)]
pub(super) struct EmbeddedPanel {
    controller: RefCell<Option<ICoreWebView2Controller>>,
    frame: Cell<Option<RECT>>,
    visible: Cell<bool>,
    started: Cell<bool>,
    layout_pending: Cell<bool>,
    ready: Cell<bool>,
    announced: Cell<Option<bool>>,
    error_reported: Cell<bool>,
    waiting_since: Cell<Option<std::time::Instant>>,
    was_ready: Cell<bool>,
    inbound: RefCell<std::collections::VecDeque<serde_json::Value>>,
    pub error: RefCell<Option<String>>,
}

impl EmbeddedPanel {
    pub fn poll_state(&self, visible: bool) -> bool {
        let ready = self.ready.get();
        let changed = self.was_ready.replace(ready) != ready;
        if !visible || ready || self.layout_pending.get() || self.error.borrow().is_some() {
            self.waiting_since.set(None);
        } else if let Some(start) = self.waiting_since.get() {
            if start.elapsed() >= std::time::Duration::from_secs(15) {
                let reason = if self.started.get() { "WebView2 did not finish loading." }
                    else { "The extension did not supply a visible view." };
                self.fail(reason.into());
            }
        } else {
            self.waiting_since.set(Some(std::time::Instant::now()));
        }
        let failed = self.error.borrow().is_some();
        if failed { self.hide(); }
        changed || (failed && !self.error_reported.replace(true))
    }

    pub fn is_ready(&self) -> bool { self.ready.get() }

    #[cfg(test)]
    pub(crate) fn visible_bounds(&self) -> Option<RECT> {
        let controller = self.controller.borrow();
        let controller = controller.as_ref()?;
        let mut visible = webview_windows::core::BOOL::default();
        let mut bounds = RECT::default();
        // SAFETY: the GPUI probe reads the live controller on its owning thread.
        unsafe {
            controller.IsVisible(&mut visible).unwrap();
            controller.Bounds(&mut bounds).unwrap();
        }
        visible.as_bool().then_some(bounds)
    }

    pub fn fail(&self, message: String) {
        self.ready.set(false);
        if self.error.borrow().is_none() { *self.error.borrow_mut() = Some(message); }
    }

    pub fn hide(&self) {
        if self.visible.replace(false) {
            if let Some(controller) = self.controller.borrow().as_ref() {
                // SAFETY: WebView2 objects are retained and used only on the GPUI UI thread.
                if let Err(error) = unsafe { controller.SetIsVisible(false) } { self.fail(error.to_string()); }
            }
        }
    }

    pub fn place(self: &Rc<Self>, window: &Window, bounds: Bounds<Pixels>, url: &str) {
        let physical = |value: Pixels| (f32::from(value) * window.scale_factor()).round() as i32;
        let left = physical(bounds.origin.x);
        let top = physical(bounds.origin.y);
        let frame = RECT {
            left,
            top,
            right: left + physical(bounds.size.width),
            bottom: top + physical(bounds.size.height),
        };
        if frame.right <= left || frame.bottom <= top {
            self.layout_pending.set(true);
            self.waiting_since.set(None);
            self.hide();
            return;
        }
        if self.layout_pending.replace(false) { self.waiting_since.set(None); }
        let moved = self.frame.replace(Some(frame)) != Some(frame);
        let reveal = !self.visible.replace(true);
        if let Some(controller) = self.controller.borrow().as_ref() {
            // SAFETY: bounds are physical pixels relative to the owning GPUI HWND.
            unsafe {
                if moved {
                    if let Err(error) = controller.SetBounds(frame).and_then(|_|controller.NotifyParentWindowPositionChanged()) {
                        self.fail(error.to_string());
                        return;
                    }
                }
                if reveal {
                    if let Err(error) = controller.SetIsVisible(true) { self.fail(error.to_string()); }
                }
            }
            return;
        }
        if self.started.replace(true) {
            return;
        }
        let Some(RawWindowHandle::Win32(handle)) = HasWindowHandle::window_handle(window)
            .ok()
            .map(|h| h.as_raw())
        else {
            *self.error.borrow_mut() = Some("No native window handle".into());
            return;
        };
        let parent = HWND(handle.hwnd.get() as *mut std::ffi::c_void);
        let weak = Rc::downgrade(self);
        let url = url.to_owned();
        let created = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |result, environment| {
                let Some(panel) = weak.upgrade() else {
                    return Ok(());
                };
                let report = |error: &webview_windows::core::Error| {
                    *panel.error.borrow_mut() = Some(error.to_string())
                };
                result.inspect_err(report)?;
                let environment = environment
                    .ok_or_else(|| webview_windows::core::Error::from(E_POINTER))
                    .inspect_err(report)?;
                let pending = Rc::downgrade(&panel);
                let made = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                    move |result, controller| {
                        let Some(panel) = pending.upgrade() else {
                            // SAFETY: the tab was closed before the asynchronous controller arrived.
                            if let Some(controller) = controller {
                                unsafe {
                                    controller.Close()?;
                                }
                            }
                            return Ok(());
                        };
                        let report = |error: &webview_windows::core::Error| {
                            *panel.error.borrow_mut() = Some(error.to_string())
                        };
                        result.inspect_err(report)?;
                        let controller = controller
                            .ok_or_else(|| webview_windows::core::Error::from(E_POINTER))
                            .inspect_err(report)?;
                        panel.attach(controller, &url).inspect_err(report)
                    },
                ));
                // SAFETY: the parent belongs to the live GPUI window on this message loop.
                unsafe { environment.CreateCoreWebView2Controller(parent, &made) }
                    .inspect_err(report)
            },
        ));
        let folder = HSTRING::from(
            paths::app_data_dir()
                .join("cache")
                .join("WebView2")
                .as_os_str(),
        );
        // SAFETY: WebView2 queues both completions onto this thread, weak handles guard tab removal.
        if let Err(error) = unsafe {
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &created)
        } {
            *self.error.borrow_mut() = Some(error.to_string());
        }
    }

    pub fn forward(
        &self,
        host: &vsix_ext::node_host::NodeExtensionHost,
        server: &vsix_ext::webview_host::WebviewBridgeServer,
        visible: bool,
    ) {
        // A provider can wait for view visibility before supplying the first HTML.
        if self.announced.replace(Some(visible)) != Some(visible) {
            host.webview_visibility(&server.panel_id, visible);
        }
        let mut incoming = self.inbound.borrow_mut();
        for _ in 0..128 {
            let Some(message) = incoming.pop_front() else {
                break;
            };
            host.post_webview_message(&server.panel_id, message);
        }
        drop(incoming);
        if !self.ready.get() || self.error.borrow().is_some() {
            return;
        }
        let Some(controller) = self.controller.borrow().clone() else {
            return;
        };
        // SAFETY: only the panel's own trusted navigation can deliver the ready signal.
        unsafe {
            let Ok(webview) = controller.CoreWebView2() else {
                return;
            };
            let batch = server.take_outbound();
            if batch.reload {
                self.ready.set(false);
                if let Err(e) = webview.Reload() { self.fail(e.to_string()); }
                return;
            }
            if batch.theme.is_some() || !batch.messages.is_empty() {
                let json = match serde_json::to_string(&batch) {
                    Ok(json) => json,
                    Err(error) => { self.fail(error.to_string()); return; }
                };
                if let Err(e) = webview.PostWebMessageAsJson(&HSTRING::from(json)) {
                    self.fail(format!("WebView2 message delivery failed. {e}"));
                }
            }
        }
    }

    fn attach(
        self: &Rc<Self>,
        controller: ICoreWebView2Controller,
        url: &str,
    ) -> webview_windows::core::Result<()> {
        // SAFETY: controller and callbacks run on their creating thread. The browser may only navigate its own panel.
        unsafe {
            controller.SetIsVisible(false)?;
            let webview = controller.CoreWebView2()?;
            webview.Settings()?.SetIsStatusBarEnabled(false)?;
            let mut token = 0;
            webview.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetHandled(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let weak = Rc::downgrade(self);
            webview.add_NavigationCompleted(&webview2_com::NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                if let (Some(panel), Some(args)) = (weak.upgrade(), args) {
                    let mut succeeded = webview_windows::core::BOOL::default();
                    args.IsSuccess(&mut succeeded)?;
                    if !succeeded.as_bool() {
                        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
                        let mut status = Default::default();
                        args.WebErrorStatus(&mut status)?;
                        if status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                            panel.fail(format!("Navigation failed (WebView2 status {}).", status.0));
                        }
                    }
                }
                Ok(())
            })), &mut token)?;
            let weak = Rc::downgrade(self);
            webview.add_ProcessFailed(&webview2_com::ProcessFailedEventHandler::create(Box::new(move |_, args| {
                use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED};
                if let (Some(panel), Some(args)) = (weak.upgrade(), args) {
                    let mut kind = Default::default();
                    args.ProcessFailedKind(&mut kind)?;
                    if matches!(kind, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED) {
                        panel.fail("The WebView2 renderer exited.".into());
                    }
                }
                Ok(())
            })), &mut token)?;
            let expected = url.to_owned();
            let weak = Rc::downgrade(self);
            webview.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    let (Some(panel), Some(args)) = (weak.upgrade(), args) else {
                        return Ok(());
                    };
                    let mut source = PWSTR::null();
                    args.Source(&mut source)?;
                    if take_pwstr(source).split('#').next() != Some(expected.as_str()) {
                        return Ok(());
                    }
                    let mut data = PWSTR::null();
                    args.WebMessageAsJson(&mut data)?;
                    let text = take_pwstr(data);
                    if text.len() > 4 * 1024 * 1024 {
                        return Ok(());
                    }
                    if let Ok(mut body) = serde_json::from_str::<serde_json::Value>(&text) {
                        if body["kind"] == "resourceError" {
                            panel.fail("An extension script failed to load.".into());
                        }
                        if body["kind"] == "ready" && panel.error.borrow().is_none() {
                            panel.ready.set(true);
                        }
                        if body["kind"] == "message" && panel.inbound.borrow().len() < 256 {
                            panel.inbound.borrow_mut().push_back(body["data"].take());
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let allowed = url.to_owned();
            webview.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut source = PWSTR::null();
                        args.Uri(&mut source)?;
                        if take_pwstr(source).split('#').next() != Some(allowed.as_str()) {
                            args.SetCancel(true)?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            if let Some(frame) = self.frame.get() {
                controller.SetBounds(frame)?;
            }
            webview.Navigate(&HSTRING::from(url))?;
            controller.SetIsVisible(self.visible.get())?;
        }
        *self.controller.borrow_mut() = Some(controller);
        Ok(())
    }
}

#[cfg(test)]
mod gpui_probe;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use vsix_ext::node_host::{NodeExtensionHost, NodeHostEvent};
    use vsix_ext::webview_host::WebviewBridgeServer;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[test]
    fn zero_sized_panel_waits_for_layout_before_counting_timeout() {
        let panel=EmbeddedPanel::default();
        panel.layout_pending.set(true);
        panel.waiting_since.set(Some(Instant::now()-Duration::from_secs(21)));
        assert!(!panel.poll_state(true));
        assert!(panel.error.borrow().is_none() && panel.waiting_since.get().is_none());
        panel.layout_pending.set(false);
        panel.poll_state(true);
        assert!(panel.waiting_since.get().is_some());
    }

    #[test]
    fn nk40_wait_is_bounded_and_only_counts_visible_time() {
        let p = EmbeddedPanel::default();
        assert!(!p.poll_state(true));
        p.waiting_since.set(Some(Instant::now()-Duration::from_secs(16)));
        assert!(!p.poll_state(false));
        assert!(!p.poll_state(true));
        p.waiting_since.set(Some(Instant::now()-Duration::from_secs(16)));
        assert!(p.poll_state(true));
        assert!(p.error.borrow().is_some());
        assert!(!p.poll_state(true));
    }


    #[test]
    fn installed_panel_renders_controls_in_webview2() {
        let Some(folder) = std::env::var_os("NAKROTH_TEST_WEBVIEW_EXTENSION") else { return };
        let ext = std::path::PathBuf::from(folder);
        let root = std::env::temp_dir().join(format!("nk-webview-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let package: serde_json::Value = serde_json::from_slice(&std::fs::read(ext.join("package.json")).unwrap()).unwrap();
        let id = format!("{}.{}", package["publisher"].as_str().unwrap(), package["name"].as_str().unwrap());
        let view = package["contributes"]["views"].as_object().unwrap().values().filter_map(|v| v.as_array())
            .flatten().find(|v| v["type"] == "webview").unwrap();
        let main = ext.join(package["main"].as_str().unwrap());
        let mut host = NodeExtensionHost::spawn(&root.join("cache"), &root, &[(id.clone(),ext.clone(),main)]).unwrap();
        host.open_webview_view(view["id"].as_str().unwrap(), "Panel");
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut server: Option<WebviewBridgeServer> = None;
        let panel = Rc::new(EmbeddedPanel::default());
        panel.visible.set(true);
        panel.frame.set(Some(RECT { left:0, top:0, right:920, bottom:700 }));
        let mut last_probe = Instant::now();
        let snapshot = Rc::new(RefCell::new(String::new()));
        // SAFETY: the hidden parent, message loop and controller live on this test's STA thread.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let parent = CreateWindowExW(Default::default(), windows::core::w!("STATIC"), windows::core::w!("Test"),
                WS_POPUP, 0, 0, 920, 700, None, None, None, None).unwrap();
            while Instant::now() < deadline {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                for event in host.drain_events() {
                    match event {
                        NodeHostEvent::WebviewOpen {panel_id, title, owner, ..} => {
                            assert!(owner.eq_ignore_ascii_case(&id));
                            server = Some(WebviewBridgeServer::start(panel_id,title,String::new(),uuid::Uuid::new_v4().simple().to_string(),vec![ext.clone()]).unwrap());
                        }
                        NodeHostEvent::WebviewMeta { panel_id, field, value } if field == "options" => {
                            if let Some(srv) = server.as_ref().filter(|srv| srv.panel_id == panel_id) { srv.set_options(&value); }
                        }
                        NodeHostEvent::WebviewHtml {html,..} => {
                            let srv = server.as_ref().unwrap();
                            srv.set_html(html);
                            if !panel.started.replace(true) {
                                let url = srv.url.clone();
                                let copy = panel.clone();
                                let folder = HSTRING::from(root.join("profile").as_os_str());
                                let hwnd = HWND(parent.0);
                                let create = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, env| {
                                    status?;
                                    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |status, controller| {
                                        status?;
                                        copy.attach(controller.unwrap(), &url)
                                    }));
                                    env.unwrap().CreateCoreWebView2Controller(hwnd, &handler)
                                }));
                                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &create).unwrap();
                            }
                        }
                        NodeHostEvent::WebviewPostMessage {payload,..} => if let Some(s) = &server {
                            s.push_host_message(payload);
                        },
                        NodeHostEvent::Log {message,..} => assert!(!message.contains("@vscode/spdlog")),
                        _ => {}
                    }
                }
                if let Some(s) = &server { panel.forward(&host, s, true); }
                assert!(host.is_alive(), "extension host exited");
                assert!(panel.error.borrow().is_none(), "{:?}", panel.error.borrow());
                if last_probe.elapsed().as_millis() > 300 && panel.ready.get() {
                    let web = panel.controller.borrow().as_ref().unwrap().CoreWebView2().unwrap();
                    let result = snapshot.clone();
                    let done = webview2_com::ExecuteScriptCompletedHandler::create(Box::new(move |status, data| {
                        status?; *result.borrow_mut() = data; Ok(())
                    }));
                    web.ExecuteScript(&HSTRING::from(r#"(()=>{const q=s=>[...document.querySelectorAll(s)].filter(el=>el.getBoundingClientRect().width>1&&el.getBoundingClientRect().height>1).length;return {loading:/^loading[.…]*$/i.test(document.body.innerText.trim()),elements:document.body.querySelectorAll('*').length,controls:q('button,textarea,input,[contenteditable=true],[role=button]'),editor:q('textarea,[contenteditable=true]'),styles:document.styleSheets.length,body:document.body.innerText.length,errors:document.getElementById('claude-error')?.innerText.length||0}})()"#), &done).unwrap();
                    last_probe = Instant::now();
                }
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(&snapshot.borrow()) {
                    if data["controls"].as_u64().unwrap_or(0) > 1 && data["errors"] == 0 && data["loading"] == false { break; }
                }
                MsgWaitForMultipleObjects(None, false, 20, QS_ALLINPUT);
            }
            let data = snapshot.borrow().clone();
            eprintln!("WebView2 rendered elements: {data}");
            drop(panel);
            let _ = DestroyWindow(parent);
            drop(server); drop(host);
            let _ = std::fs::remove_dir_all(root);
            let stats: serde_json::Value = serde_json::from_str(&data).expect("no webview DOM");
            assert!(stats["controls"].as_u64().unwrap_or(0) > 1 && stats["errors"] == 0 && stats["loading"] == false);
        }
    }
}

impl Drop for EmbeddedPanel {
    fn drop(&mut self) {
        if let Some(controller) = self.controller.get_mut().take() {
            // SAFETY: the last Rc is dropped on the same UI thread that created the controller.
            let _ = unsafe { controller.Close() };
        }
    }
}
