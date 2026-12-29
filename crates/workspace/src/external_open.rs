use std::path::{Path, PathBuf};
use std::sync::mpsc;

pub(super) struct Browser {
    tx: mpsc::Sender<String>,
    pub(super) messages: mpsc::Receiver<String>,
}

impl Default for Browser {
    fn default() -> Self {
        let (tx, messages) = mpsc::channel();
        Self { tx, messages }
    }
}

pub(super) fn is_html(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|ext| {
        ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm")
    })
}

fn web_target(url: &str) -> Option<&str> {
    let url = url.trim();
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty() && !url.chars().any(char::is_control) && !host.contains([' ', '\\']))
        .then_some(url)
}

impl Browser {
    pub(super) fn open_web(&self, url: &str) {
        let Some(target) = web_target(url) else {
            let _ = self.tx.send("Cannot open link. Expected an HTTP or HTTPS URL.".into());
            return;
        };
        let target = target.to_owned();
        self.dispatch(move || launch(target.as_ref()).map(|_| None));
    }

    pub(super) fn open_html(&self, path: PathBuf) {
        self.dispatch(move || {
            if !is_html(&path) || !path.is_absolute() || !path.is_file() {
                return Err("Save the HTML file before previewing it.".into());
            }
            launch(path.as_os_str())?;
            Ok(Some("HTML preview sent to the default application.".into()))
        });
    }

    // Windows can pump window messages in ShellExecuteW. Never enter it while GPUI owns the UI borrow.
    fn dispatch(&self, job: impl FnOnce() -> Result<Option<String>, String> + Send + 'static) {
        let tx = self.tx.clone();
        let worker = std::thread::Builder::new().name("nakroth-open".into()).spawn(move || {
            let message = match job() {
                Ok(None) => return,
                Ok(Some(message)) => message,
                Err(error) => format!("Open failed. {error}"),
            };
            let _ = tx.send(message);
        });
        if let Err(error) = worker {
            let _ = self.tx.send(format!("Cannot start browser request. {error}"));
        }
    }
}

#[cfg(windows)]
fn launch(target: &std::ffi::OsStr) -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let target = HSTRING::from(target);
    // SAFETY: A fresh worker owns this COM apartment and the UTF-16 target outlives the call.
    let result = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
            .ok().map_err(|e| e.to_string())?;
        let code = ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL).0 as isize;
        CoUninitialize();
        code
    };
    if result <= 32 {
        Err(format!("Windows rejected the request (code {result}). Check the default app."))
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn launch(target: &std::ffi::OsStr) -> Result<(), String> {
    let command = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let status = std::process::Command::new(command).arg(target).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("{command} returned {status}")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn isolated_live_open_runs_off_ui_and_reports_rejection() {
        let ui = std::thread::current().id();
        let browser = Browser::default();
        let (sent, received) = mpsc::channel();
        let (resume, blocked) = mpsc::channel();
        browser.dispatch(move || {
            sent.send(std::thread::current().id()).unwrap();
            blocked.recv_timeout(Duration::from_secs(3)).unwrap();
            Err("mock shell error".into())
        });
        assert_ne!(received.recv_timeout(Duration::from_secs(3)).unwrap(), ui);
        resume.send(()).unwrap();
        assert!(browser.messages.recv_timeout(Duration::from_secs(3)).unwrap().contains("mock shell error"));
    }

    #[test]
    fn browser_keeps_local_preview_and_untrusted_links_separate() {
        for link in ["file:///x.htm", "javascript:alert(1)", "http://", "http://x\0bad"] {
            assert!(web_target(link).is_none());
        }
        assert!(web_target("http://127.0.0.1:5500/test.html").is_some());
        assert!(is_html(Path::new("test file.HTM")));
        assert!(!is_html(Path::new("index.html.exe")));
        let b = Browser::default();
        b.open_html(PathBuf::from("missing.html"));
        assert!(b.messages.recv_timeout(Duration::from_secs(3)).unwrap().contains("Save"));
    }
}
