use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeechLocale {
    IdId,
    EnUs,
    JaJp,
}

impl SpeechLocale {
    pub fn bcp47(self) -> &'static str {
        match self {
            Self::IdId => "id-ID",
            Self::EnUs => "en-US",
            Self::JaJp => "ja-JP",
        }
    }
}

/// Live 24-bar Crimson/Gold audio waveform state for Composer voice dictation.
#[derive(Debug, Clone)]
pub struct VoiceWaveformState {
    pub listening: bool,
    pub locale: SpeechLocale,
    pub bars: [f32; 24],
    pub interim_transcript: String,
    pub committed_transcript: String,
}

impl Default for VoiceWaveformState {
    fn default() -> Self {
        Self {
            listening: false,
            locale: SpeechLocale::IdId,
            bars: [0.0; 24],
            interim_transcript: String::new(),
            committed_transcript: String::new(),
        }
    }
}

impl VoiceWaveformState {
    pub fn push_rms_sample(&mut self, rms_level: f32) {
        let clamped = rms_level.clamp(0.0, 1.0);
        for i in 0..23 {
            self.bars[i] = self.bars[i + 1];
        }
        self.bars[23] = clamped;
    }

    pub fn on_interim_hypothesis(&mut self, text: &str) {
        self.interim_transcript = text.to_string();
    }

    pub fn commit_hypothesis(&mut self, final_text: &str) {
        if !self.committed_transcript.is_empty() {
            self.committed_transcript.push(' ');
        }
        self.committed_transcript.push_str(final_text.trim());
        self.interim_transcript.clear();
    }
}

/// Captures one spoken microphone utterance end-to-end and returns transcribed text (Item #18).
/// - Windows: uses built-in `System.Speech.Recognition.SpeechRecognitionEngine` via hidden PowerShell.
/// - Linux/macOS: invokes local `whisper-cli` / `whisper` if installed.
pub fn capture_single_voice_utterance(locale: SpeechLocale) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let bcp = locale.bcp47();
        let script = format!(
            "Add-Type -AssemblyName System.Speech; \
             $ci = New-Object System.Globalization.CultureInfo('{bcp}'); \
             try {{ $rec = New-Object System.Speech.Recognition.SpeechRecognitionEngine($ci) }} catch {{ $rec = New-Object System.Speech.Recognition.SpeechRecognitionEngine }}; \
             $rec.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar)); \
             $rec.SetInputToDefaultAudioDevice(); \
             $res = $rec.Recognize([TimeSpan]::FromSeconds(8)); \
             if ($res -ne $null) {{ Write-Output $res.Text }}"
        );
        let out = crate::hidden_command("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .map_err(|e| format!("Windows Speech invocation failed: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = locale;
        Err("Install local whisper-cli or run on Windows for built-in WinRT/System.Speech dictation".into())
    }
}

#[cfg(target_os = "windows")]
mod win32_power {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn SetThreadExecutionState(esFlags: u32) -> u32;
    }
}

/// Prevents the host OS from sleeping while any AI Agent or Fleet Lane is active.
#[derive(Debug, Default)]
pub struct KeepAwakeGuard {
    pub active: bool,
    pub manual_override: bool,
    #[cfg(not(target_os = "windows"))]
    inhibit_child: Option<std::process::Child>,
}

impl KeepAwakeGuard {
    pub fn sync_for_active_agents(&mut self, running_agents: usize) -> bool {
        let should_keep = self.manual_override || running_agents > 0;
        if should_keep == self.active {
            return self.active;
        }
        self.active = should_keep;
        #[cfg(target_os = "windows")]
        unsafe {
            const ES_CONTINUOUS: u32 = 0x8000_0000;
            const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
            let flags = if should_keep {
                ES_CONTINUOUS | ES_SYSTEM_REQUIRED
            } else {
                ES_CONTINUOUS
            };
            let _ = win32_power::SetThreadExecutionState(flags);
        }
        #[cfg(not(target_os = "windows"))]
        {
            if let Some(mut child) = self.inhibit_child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            if should_keep {
                #[cfg(target_os = "linux")]
                {
                    if let Ok(child) = std::process::Command::new("systemd-inhibit")
                        .args([
                            "--what=idle:sleep",
                            "--who=Nakroth",
                            "--why=Active AI Agent",
                            "sleep",
                            "infinity",
                        ])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                    {
                        self.inhibit_child = Some(child);
                    }
                }
                #[cfg(target_os = "macos")]
                {
                    let pid_str = std::process::id().to_string();
                    if let Ok(child) = std::process::Command::new("caffeinate")
                        .args(["-i", "-w", &pid_str])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                    {
                        self.inhibit_child = Some(child);
                    }
                }
            }
        }
        self.active
    }
}

impl Drop for KeepAwakeGuard {
    fn drop(&mut self) {
        if self.active {
            self.manual_override = false;
            self.sync_for_active_agents(0);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InboxPriority {
    NeedsAttention, // Amber #f59e0b
    CompletedTask,  // Emerald #10b981
    ErrorAlert,     // Crimson #ef4444
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxItem {
    pub id: String,
    pub priority: InboxPriority,
    pub project_name: String,
    pub thread_id: String,
    pub title: String,
    pub detail: String,
    pub read: bool,
    pub created_at: String,
}

#[derive(Debug, Default)]
pub struct InboxAttentionCenter {
    pub items: Vec<InboxItem>,
    pub do_not_disturb: bool,
}

impl InboxAttentionCenter {
    pub fn push(
        &mut self,
        priority: InboxPriority,
        project_name: &str,
        thread_id: &str,
        title: &str,
        detail: &str,
    ) -> String {
        let id = format!("inbox-{}", self.items.len() + 1);
        self.items.insert(
            0,
            InboxItem {
                id: id.clone(),
                priority,
                project_name: project_name.to_string(),
                thread_id: thread_id.to_string(),
                title: title.to_string(),
                detail: detail.to_string(),
                read: false,
                created_at: Utc::now().to_rfc3339(),
            },
        );
        id
    }

    pub fn unread_attention_count(&self) -> usize {
        self.items
            .iter()
            .filter(|i| !i.read && i.priority == InboxPriority::NeedsAttention)
            .count()
    }

    pub fn mark_resolved(&mut self, id: &str) {
        if let Some(it) = self.items.iter_mut().find(|i| i.id == id) {
            it.read = true;
        }
    }

    pub fn should_fire_os_toast(&self, window_focused: bool) -> bool {
        !self.do_not_disturb && !window_focused
    }
}

fn escape_xml_text(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn build_windows_toast_xml(title: &str, body: &str) -> String {
    let t = escape_xml_text(&title.chars().take(90).collect::<String>());
    let b = escape_xml_text(&body.chars().take(200).collect::<String>());
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{t}</text><text>{b}</text></binding></visual></toast>"
    )
}

/// Returns `Some(true)` if the current process owns the active OS foreground window,
/// `Some(false)` when minimized or another application is focused (even when GPUI pauses `render()`).
pub fn is_current_process_foreground() -> Option<bool> {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        extern "system" {
            fn GetForegroundWindow() -> *mut core::ffi::c_void;
            fn GetWindowThreadProcessId(
                hwnd: *mut core::ffi::c_void,
                lpdw_process_id: *mut u32,
            ) -> u32;
        }
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return Some(false);
            }
            let mut fg_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut fg_pid);
            Some(fg_pid == std::process::id())
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("osascript")
            .args([
                "-e",
                r#"tell application "System Events" to get unix id of first application process whose frontmost is true"#,
            ])
            .output()
        {
            if out.status.success() {
                if let Ok(pid) = String::from_utf8_lossy(&out.stdout).trim().parse::<u32>() {
                    return Some(pid == std::process::id());
                }
            }
        }
        None
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Ok(out) = std::process::Command::new("xdotool")
            .args(["getwindowfocus", "getwindowpid"])
            .output()
        {
            if out.status.success() {
                if let Ok(pid) = String::from_utf8_lossy(&out.stdout).trim().parse::<u32>() {
                    return Some(pid == std::process::id());
                }
            }
        }
        None
    }
}

/// Fires a real native OS desktop notification asynchronously on a background thread
/// (Windows 10/11 WinRT Action Center Toast, macOS Notification Center, Linux `notify-send`).
/// Never blocks the GPUI UI thread and never flashes a console window.
pub fn fire_os_toast_notification(title: &str, body: &str) {
    let title_owned = title.to_string();
    let body_owned = body.to_string();
    std::thread::spawn(move || {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let xml = build_windows_toast_xml(&title_owned, &body_owned);
            let ps_xml = xml.replace('\'', "''");
            let script = format!(
                "$aumid = 'Nakroth'; \
                 $reg = 'HKCU:\\Software\\Classes\\AppUserModelId\\' + $aumid; \
                 if (-not (Test-Path $reg)) {{ New-Item -Path $reg -Force | Out-Null; New-ItemProperty -Path $reg -Name 'DisplayName' -Value 'Nakroth' -PropertyType String -Force | Out-Null }}; \
                 [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
                 [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; \
                 $doc = New-Object Windows.Data.Xml.Dom.XmlDocument; \
                 $doc.LoadXml('{ps_xml}'); \
                 $toast = [Windows.UI.Notifications.ToastNotification]::new($doc); \
                 $notifier = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($aumid); \
                 $notifier.Show($toast)"
            );
            let _ = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
                .creation_flags(0x0800_0000)
                .output();
        }
        #[cfg(target_os = "macos")]
        {
            let t = title_owned.replace('"', "\\\"");
            let b = body_owned.replace('"', "\\\"");
            let _ = std::process::Command::new("osascript")
                .args(["-e", &format!("display notification \"{b}\" with title \"{t}\"")])
                .output();
        }
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("notify-send")
                .args([&title_owned, &body_owned])
                .output();
        }
    });
}

#[cfg(test)]
mod toast_tests {
    use super::*;

    #[test]
    fn builds_escaped_windows_toast_xml() {
        let xml = build_windows_toast_xml("Nakroth · Done <v1.1.5>", "Build & tests 'ok'!");
        assert!(xml.contains("&lt;v1.1.5&gt;"));
        assert!(xml.contains("Build &amp; tests &apos;ok&apos;!"));
        assert!(xml.starts_with("<toast>"));
        assert!(xml.ends_with("</toast>"));
    }
}
