use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DebugSessionState {
    Idle,
    Running,
    Stopped,
    Terminated,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Breakpoint {
    pub id: u64,
    pub file: PathBuf,
    pub line: usize,
    pub enabled: bool,
    pub condition: Option<String>,
    pub hit_condition: Option<String>,
    pub log_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StackFrameItem {
    pub id: u64,
    pub name: String,
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebugVariable {
    pub name: String,
    pub value: String,
    pub type_name: Option<String>,
}

#[derive(Debug, Default)]
pub struct DapDebugSession {
    pub state: DebugSessionStateDefault,
    pub breakpoints: Vec<Breakpoint>,
    pub stack_frames: Vec<StackFrameItem>,
    pub locals: Vec<DebugVariable>,
    pub watches: Vec<(String, String)>,
    pub break_on_panic: bool,
    next_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebugSessionStateDefault(pub DebugSessionState);
impl Default for DebugSessionStateDefault {
    fn default() -> Self {
        Self(DebugSessionState::Idle)
    }
}

impl DapDebugSession {
    pub fn toggle_breakpoint(&mut self, file: PathBuf, line: usize) -> bool {
        if let Some(pos) = self
            .breakpoints
            .iter()
            .position(|b| b.file == file && b.line == line)
        {
            self.breakpoints.remove(pos);
            false
        } else {
            let id = self.breakpoints.len() as u64 + 1;
            self.breakpoints.push(Breakpoint {
                id,
                file,
                line,
                enabled: true,
                condition: None,
                hit_condition: None,
                log_message: None,
            });
            true
        }
    }

    pub fn set_condition(&mut self, file: &PathBuf, line: usize, condition: Option<String>) -> bool {
        if let Some(bp) = self
            .breakpoints
            .iter_mut()
            .find(|b| &b.file == file && b.line == line)
        {
            bp.condition = condition;
            true
        } else {
            false
        }
    }

    pub fn build_dap_request(&mut self, command: &str, arguments: Value) -> Value {
        self.next_seq += 1;
        json!({
            "seq": self.next_seq,
            "type": "request",
            "command": command,
            "arguments": arguments
        })
    }

    pub fn format_crash_state_for_ai(&self) -> String {
        let mut out = String::from("Analyze this DAP Debugger Crash / Stopped State:\n\n### Call Stack\n");
        for f in &self.stack_frames {
            out.push_str(&format!("- `{}` at `{}:{}:{}`\n", f.name, f.file.display(), f.line, f.column));
        }
        out.push_str("\n### Local Variables\n");
        for v in &self.locals {
            out.push_str(&format!("- `{}` = `{}`\n", v.name, v.value));
        }
        out
    }
}

/// Frames a Debug Adapter Protocol JSON message with a `Content-Length` header.
pub fn encode_dap_message(payload: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(payload).unwrap_or_default();
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let mut out = Vec::with_capacity(header.len() + body.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&body);
    out
}

/// Decodes one complete `Content-Length`-framed DAP JSON message from `buf`,
/// returning `(Value, consumed_bytes)` when a complete frame is available.
pub fn decode_dap_message(buf: &[u8]) -> anyhow::Result<Option<(Value, usize)>> {
    let Some(header_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
        anyhow::ensure!(buf.len() < 8192, "DAP header exceeds 8 KiB");
        return Ok(None);
    };
    let header_str = std::str::from_utf8(&buf[..header_end])?;
    let mut content_len: Option<usize> = None;
    for line in header_str.lines() {
        if let Some(rest) = line.strip_prefix("Content-Length:") {
            content_len = rest.trim().parse::<usize>().ok();
        }
    }
    let len = content_len.ok_or_else(|| anyhow::anyhow!("missing Content-Length header"))?;
    anyhow::ensure!(len <= 32 * 1024 * 1024, "DAP message exceeds 32 MiB");
    let body_start = header_end + 4;
    if buf.len() < body_start + len {
        return Ok(None);
    }
    let val: Value = serde_json::from_slice(&buf[body_start..body_start + len])?;
    Ok(Some((val, body_start + len)))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DapEvent {
    Initialized,
    Stopped {
        reason: String,
        thread_id: Option<i64>,
        description: Option<String>,
    },
    Continued {
        thread_id: Option<i64>,
    },
    Output {
        category: String,
        output: String,
    },
    Terminated,
    Exited {
        exit_code: i64,
    },
    Response {
        request_seq: u64,
        command: String,
        success: bool,
        message: Option<String>,
        body: Value,
    },
    RawEvent {
        event: String,
        body: Value,
    },
}

fn adapter_error(body: &Value) -> Option<String> {
    let error = &body["error"];
    let format = error["format"].as_str()?.trim();
    if format.is_empty() { return None; }
    let mut message = String::new();
    let mut rest = format;
    while let Some((prefix, tail)) = rest.split_once('{') {
        let Some((name, suffix)) = tail.split_once('}') else { break };
        message.push_str(prefix);
        if let Some(value) = error["variables"][name].as_str() {
            message.push_str(value);
        } else {
            message.push_str(&format!("{{{name}}}"));
        }
        rest = suffix;
    }
    message.push_str(rest);
    Some(message)
}

/// Converts a decoded DAP JSON message (`event` or `response`) into a typed `DapEvent`.
pub fn parse_dap_message(msg: &Value) -> Option<DapEvent> {
    match msg.get("type").and_then(|v| v.as_str())? {
        "response" => {
            let request_seq = msg.get("request_seq").and_then(|v| v.as_u64()).unwrap_or(0);
            let command = msg
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let success = msg.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
            let body = msg.get("body").cloned().unwrap_or(Value::Null);
            let message = msg["message"].as_str().filter(|s| !s.trim().is_empty()).map(str::to_owned);
            let message = if success { message } else { adapter_error(&body).or(message) };
            Some(DapEvent::Response {
                request_seq,
                command,
                success,
                message,
                body,
            })
        }
        "event" => {
            let event = msg.get("event").and_then(|v| v.as_str())?;
            let body = msg.get("body").cloned().unwrap_or(Value::Null);
            match event {
                "initialized" => Some(DapEvent::Initialized),
                "stopped" => Some(DapEvent::Stopped {
                    reason: body
                        .get("reason")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    thread_id: body.get("threadId").and_then(|v| v.as_i64()),
                    description: body
                        .get("description")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                }),
                "continued" => Some(DapEvent::Continued {
                    thread_id: body.get("threadId").and_then(|v| v.as_i64()),
                }),
                "output" => Some(DapEvent::Output {
                    category: body
                        .get("category")
                        .and_then(|v| v.as_str())
                        .unwrap_or("console")
                        .to_string(),
                    output: body
                        .get("output")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                }),
                "terminated" => Some(DapEvent::Terminated),
                "exited" => Some(DapEvent::Exited {
                    exit_code: body.get("exitCode").and_then(|v| v.as_i64()).unwrap_or(0),
                }),
                other => Some(DapEvent::RawEvent {
                    event: other.to_string(),
                    body,
                }),
            }
        }
        _ => None,
    }
}

enum Transport {
    Stdio { child: Option<std::process::Child>, stdin: std::sync::Arc<std::sync::Mutex<std::process::ChildStdin>> },
    Hosted(Box<dyn Fn(Value) -> anyhow::Result<()> + Send>),
}

pub struct DapStdioClient {
    transport: Transport,
    attached: bool,
    rx: std::sync::mpsc::Receiver<DapEvent>,
    next_seq: u64,
    active_thread_id: i64,
    pending_launch: Option<Value>,
    supports_configuration_done: bool,
    pending_breakpoints: std::collections::HashSet<u64>,
    configuration_requested: bool,
}

impl DapStdioClient {
    pub fn start(
        adapter_bin: impl AsRef<std::path::Path>,
        args: &[&str],
    ) -> anyhow::Result<Self> {
        use std::io::Read;
        use std::process::{Command, Stdio};
        use std::sync::{mpsc, Arc, Mutex};

        let mut cmd = Command::new(adapter_bin.as_ref());
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_remove("NO_COLOR")
            .env_remove("FORCE_COLOR");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd.spawn().map_err(|e| {
            anyhow::anyhow!(
                "Failed to spawn DAP adapter `{}`: {e}",
                adapter_bin.as_ref().display()
            )
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow::anyhow!("DAP adapter stdin unavailable"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("DAP adapter stdout unavailable"))?;

        let (tx, rx) = mpsc::channel();
        let (stderr_done, drained) = mpsc::channel();
        if let Some(mut stderr) = child.stderr.take() {
            let errors = tx.clone();
            std::thread::spawn(move || {
                let mut chunk = [0; 4096];
                let mut remaining = 8192;
                while let Ok(n) = stderr.read(&mut chunk) {
                    if n == 0 { break; }
                    let len = n.min(remaining);
                    if len > 0 {
                        remaining -= len;
                        let output = String::from_utf8_lossy(&chunk[..len]).into_owned();
                        let _ = errors.send(DapEvent::Output { category: "stderr".into(), output });
                    }
                }
                let _ = stderr_done.send(());
            });
        }
        std::thread::Builder::new()
            .name("nakroth-dap-reader".into())
            .spawn(move || {
                let mut buf = Vec::with_capacity(8192);
                let mut chunk = [0u8; 4096];
                let mut startup_complete = false;
                'reader: loop {
                    match stdout.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&chunk[..n]);
                            loop {
                                let (msg, consumed) = match decode_dap_message(&buf) {
                                    Ok(Some(frame)) => frame,
                                    Ok(None) => break,
                                    Err(error) => {
                                        let _ = tx.send(DapEvent::Output { category: "stderr".into(), output: error.to_string() });
                                        break 'reader;
                                    }
                                };
                                buf.drain(..consumed);
                                if let Some(ev) = parse_dap_message(&msg) {
                                    startup_complete |= match &ev {
                                        DapEvent::Response { command, .. } => matches!(command.as_str(), "launch" | "attach"),
                                        DapEvent::Terminated | DapEvent::Exited { .. } | DapEvent::Stopped { .. } => true,
                                        _ => false,
                                    };
                                    let _ = tx.send(ev);
                                }
                            }
                        }
                    }
                }
                // On startup failure stderr may arrive just after stdout closes.
                let _ = drained.recv_timeout(std::time::Duration::from_millis(200));
                if !startup_complete {
                    let _ = tx.send(DapEvent::Output {
                        category: "stderr".into(),
                        output: "Debug adapter closed before completing launch or attach.".into(),
                    });
                }
                let _ = tx.send(DapEvent::Terminated);
            })?;

        Ok(Self::new(Transport::Stdio { child: Some(child), stdin: Arc::new(Mutex::new(stdin)) }, rx))
    }

    pub(crate) fn hosted(rx: std::sync::mpsc::Receiver<DapEvent>, send: impl Fn(Value) -> anyhow::Result<()> + Send + 'static) -> Self {
        Self::new(Transport::Hosted(Box::new(send)), rx)
    }

    fn new(transport: Transport, rx: std::sync::mpsc::Receiver<DapEvent>) -> Self {
        Self {
            transport,
            attached: false,
            rx,
            next_seq: 1,
            active_thread_id: 1,
            pending_launch: None,
            supports_configuration_done: false,
            pending_breakpoints: Default::default(),
            configuration_requested: false,
        }
    }

    pub fn begin_launch(&mut self, config: Value) -> anyhow::Result<()> {
        self.attached = config["request"] == "attach";
        self.pending_launch = Some(config);
        self.initialize()?;
        Ok(())
    }

    pub fn initialized(&mut self, capabilities: &Value) -> anyhow::Result<()> {
        self.supports_configuration_done = capabilities["supportsConfigurationDoneRequest"] == true;
        if let Some(config) = self.pending_launch.take() {
            self.send_request(if self.attached { "attach" } else { "launch" }, config)?;
        }
        self.finish_configuration()?;
        Ok(())
    }

    pub fn initialize(&mut self) -> anyhow::Result<u64> {
        self.send_request(
            "initialize",
            json!({
                "clientID": "nakroth",
                "clientName": "Nakroth IDE",
                "adapterID": self.pending_launch.as_ref().and_then(|v| v["type"].as_str()).unwrap_or("nakroth-dap"),
                "linesStartAt1": true,
                "columnsStartAt1": true,
                "pathFormat": "path"
            }),
        )
    }

    pub fn launch(&mut self, program: &str) -> anyhow::Result<u64> {
        self.send_request(
            "launch",
            json!({
                "program": program,
                "noDebug": false
            }),
        )
    }

    pub fn set_breakpoints(&mut self, file: &str, lines: &[usize]) -> anyhow::Result<u64> {
        let bps: Vec<Value> = lines.iter().map(|&line| json!({ "line": line })).collect();
        let seq = self.send_request(
            "setBreakpoints",
            json!({
                "source": { "path": file },
                "breakpoints": bps
            }),
        )?;
        self.pending_breakpoints.insert(seq);
        Ok(seq)
    }

    pub fn continue_exec(&mut self) -> anyhow::Result<u64> {
        self.send_request(
            "continue",
            json!({ "threadId": self.active_thread_id }),
        )
    }

    pub fn step_over(&mut self) -> anyhow::Result<u64> {
        self.send_request("next", json!({ "threadId": self.active_thread_id }))
    }

    pub fn step_into(&mut self) -> anyhow::Result<u64> {
        self.send_request("stepIn", json!({ "threadId": self.active_thread_id }))
    }

    pub fn step_out(&mut self) -> anyhow::Result<u64> {
        self.send_request("stepOut", json!({ "threadId": self.active_thread_id }))
    }

    pub fn pause(&mut self) -> anyhow::Result<u64> {
        self.send_request("pause", json!({ "threadId": self.active_thread_id }))
    }

    pub fn configuration_done(&mut self) -> anyhow::Result<u64> {
        self.configuration_requested = true;
        self.finish_configuration()
    }

    fn finish_configuration(&mut self) -> anyhow::Result<u64> {
        if !self.configuration_requested || self.pending_launch.is_some() || !self.pending_breakpoints.is_empty() {
            return Ok(0);
        }
        self.configuration_requested = false;
        if self.supports_configuration_done { self.send_request("configurationDone", json!({})) } else { Ok(0) }
    }

    pub fn request_scopes(&mut self, frame: i64) -> anyhow::Result<u64> {
        self.send_request("scopes", json!({ "frameId": frame }))
    }

    pub fn request_stack_trace(&mut self) -> anyhow::Result<u64> {
        self.send_request(
            "stackTrace",
            json!({
                "threadId": self.active_thread_id,
                "startFrame": 0,
                "levels": 20
            }),
        )
    }

    pub fn request_variables(&mut self, variables_reference: u64) -> anyhow::Result<u64> {
        self.send_request(
            "variables",
            json!({ "variablesReference": variables_reference }),
        )
    }

    fn observe_event(&mut self, event: &DapEvent) -> anyhow::Result<()> {
        if let DapEvent::Response { request_seq, command, .. } = event {
            if command == "setBreakpoints" && self.pending_breakpoints.remove(request_seq) {
                self.finish_configuration()?;
            }
        }
        if let DapEvent::Stopped { thread_id: Some(id), .. } = event { self.active_thread_id = *id; }
        Ok(())
    }

    pub fn poll_events(&mut self) -> Vec<DapEvent> {
        let mut out = Vec::new();
        for _ in 0..256 {
            let ev = match self.rx.try_recv() {
                Ok(ev) => ev,
                Err(std::sync::mpsc::TryRecvError::Disconnected) if matches!(self.transport, Transport::Hosted(_)) => {
                    out.push(DapEvent::Terminated);
                    break;
                }
                Err(_) => break,
            };
            if let Err(err) = self.observe_event(&ev) {
                out.push(DapEvent::Output { category: "stderr".into(), output: format!("Configuration failed: {err}") });
                out.push(DapEvent::Terminated);
                break;
            }
            out.push(ev);
        }
        out
    }

    fn disconnect_args(&self) -> Value {
        json!({ "terminateDebuggee": !self.attached })
    }

    fn send_request(&mut self, command: &str, arguments: Value) -> anyhow::Result<u64> {
        use std::io::Write;
        let seq = self.next_seq;
        self.next_seq += 1;
        let payload = json!({
            "seq": seq,
            "type": "request",
            "command": command,
            "arguments": arguments
        });
        let stdin = match &self.transport {
            Transport::Hosted(send) => { send(payload)?; return Ok(seq); }
            Transport::Stdio { stdin, .. } => stdin,
        };
        let frame = encode_dap_message(&payload);
        let mut guard = stdin.lock()
            .map_err(|_| anyhow::anyhow!("DAP stdin mutex poisoned"))?;
        guard.write_all(&frame)?;
        guard.flush()?;
        Ok(seq)
    }
}

impl Drop for DapStdioClient {
    fn drop(&mut self) {
        let message = json!({"type":"request", "seq":self.next_seq,
            "command":"disconnect", "arguments":self.disconnect_args()});
        let (mut child, stdin) = match &mut self.transport {
            Transport::Hosted(send) => { let _ = send(message); return; }
            Transport::Stdio { child, stdin } => {
                let Some(child) = child.take() else { return };
                (child, std::sync::Arc::clone(stdin))
            }
        };
        if matches!(child.try_wait(), Ok(Some(_))) { return; }
        let frame = encode_dap_message(&message);
        std::thread::spawn(move || {
            use std::io::Write;
            if let Ok(mut writer) = stdin.lock() { let _ = writer.write_all(&frame); }
        });
        std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while std::time::Instant::now() < deadline {
                if matches!(child.try_wait(), Ok(Some(_))) { return; }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nk05_launch_failure_includes_structured_adapter_error() {
        let response = json!({"type":"response", "command":"launch", "success":false,
            "body":{"error":{"format":"Cannot launch {file}", "variables":{"file":"app.js"}}}});
        assert!(matches!(parse_dap_message(&response),
            Some(DapEvent::Response { success: false, message: Some(m), .. }) if m == "Cannot launch app.js"));
    }

    #[test]
    fn nk05_silent_adapter_exit_reports_failed_startup() {
        let dap = DapStdioClient::start("node", &["-e", "process.exitCode=1"]).unwrap();
        let event = dap.rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert!(matches!(event, DapEvent::Output { output, .. } if output.contains("before completing")));
    }

    #[test]
    fn nk05_early_adapter_exit_reports_stderr() {
        let dap = DapStdioClient::start("node", &["-e", "console.error('fixture launch failure'); process.exitCode=1"]).unwrap();
        let event = dap.rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert!(matches!(event, DapEvent::Output { category, output }
            if category == "stderr" && output.contains("fixture launch failure")));
    }

    #[test]
    fn attach_sends_attach_and_detaches_without_terminating_target() {
        let script = r#"
const fs = require('fs');
let bytes = Buffer.alloc(0);
process.stdin.on('data', b => {
  bytes = Buffer.concat([bytes,b]);
  while (true) {
    const i = bytes.indexOf('\r\n\r\n');
    if (i < 0) return;
    const n = Number(bytes.toString('ascii', 0, i).split(':')[1]);
    if (bytes.length < i + 4 + n) return;
    const req = JSON.parse(bytes.toString('utf8',i+4,i+4+n));
    bytes = bytes.subarray(i+4+n);
    const body = JSON.stringify({type:'response', request_seq:req.seq, command:req.command, success:true, body:req.arguments});
    process.stdout.write('Content-Length: ' + Buffer.byteLength(body) + '\r\n\r\n' + body);
  }
});"#;
        let mut dap = DapStdioClient::start("node", &["-e", script]).unwrap();
        dap.begin_launch(json!({"type":"fixture", "request":"attach", "processId":123})).unwrap();
        let receive = |client: &DapStdioClient| client.rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let DapEvent::Response { body, .. } = receive(&dap) else { panic!("no initialize") };
        assert_eq!(body["adapterID"], "fixture");
        assert_eq!(dap.disconnect_args()["terminateDebuggee"], false);
        dap.initialized(&json!({})).unwrap();
        assert!(matches!(receive(&dap), DapEvent::Response {command, body, ..} if command == "attach" && body["processId"] == 123));
    }

    #[test]
    fn stdio_launch_waits_for_initialization_and_tracks_nondefault_thread() {
        let script = r#"
const assert = require('node:assert/strict');
const expected = ['initialize', 'launch', 'setBreakpoints', 'configurationDone', 'stackTrace', 'scopes', 'variables'];
let incoming = Buffer.alloc(0);
function send(obj) {
  const body = JSON.stringify(obj);
  process.stdout.write('Content-Length: ' + Buffer.byteLength(body) + '\r\n\r\n' + body);
}
process.stdin.on('data', bytes => {
  incoming = Buffer.concat([incoming, bytes]);
  while (true) {
    const end = incoming.indexOf('\r\n\r\n');
    if (end < 0) return;
    const size = Number(incoming.toString('ascii', 0, end).split(':')[1]);
    if (incoming.length < end + 4 + size) return;
    const req = JSON.parse(incoming.toString('utf8', end + 4, end + 4 + size));
    incoming = incoming.subarray(end + 4 + size);
    if (req.command === 'disconnect') process.exit(0);
    assert.equal(req.command, expected.shift());
    const a = req.arguments;
    if (req.command === 'launch') assert.equal(a.program, 'example.py');
    if (req.command === 'setBreakpoints') assert.equal(a.breakpoints[0].line, 8);
    if (req.command === 'stackTrace') assert.equal(a.threadId, 73);
    if (req.command === 'scopes') assert.equal(a.frameId, 42);
    if (req.command === 'variables') assert.equal(a.variablesReference, 95);
    send({type:'response',request_seq:req.seq,command:req.command,success:true,body:{supportsConfigurationDoneRequest:true}});
    if (req.command === 'launch') send({type:'event',event:'initialized'});
    if (req.command === 'configurationDone') send({type:'event',event:'stopped',body:{threadId:73,reason:'breakpoint'}});
  }
});"#;
        if std::process::Command::new("node").arg("--version").output().is_err() { return; }
        let mut dap = DapStdioClient::start("node", &["-e", script]).unwrap();
        dap.begin_launch(json!({"program":"example.py"})).unwrap();
        let receive = |client: &DapStdioClient| client.rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let DapEvent::Response { command, body, .. } = receive(&dap) else { panic!("missing initialize response") };
        assert_eq!(command, "initialize");
        assert_eq!(dap.next_seq, 2);
        dap.initialized(&body).unwrap();
        assert!(matches!(receive(&dap), DapEvent::Response {command, ..} if command == "launch"));
        assert_eq!(receive(&dap), DapEvent::Initialized);
        dap.set_breakpoints("example.py", &[8]).unwrap();
        let next = dap.next_seq;
        dap.configuration_done().unwrap();
        assert_eq!(dap.next_seq, next, "configuration sent before the breakpoint response");
        let response = receive(&dap);
        assert!(matches!(&response, DapEvent::Response { command, .. } if command == "setBreakpoints"));
        dap.observe_event(&response).unwrap();
        dap.observe_event(&response).unwrap();
        assert_eq!(dap.next_seq, next + 1);
        assert!(matches!(receive(&dap), DapEvent::Response { command, .. } if command == "configurationDone"));
        let stopped = receive(&dap);
        dap.observe_event(&stopped).unwrap();
        dap.request_stack_trace().unwrap();
        dap.request_scopes(42).unwrap();
        dap.request_variables(95).unwrap();
        for command in ["stackTrace", "scopes", "variables"] {
            assert!(matches!(receive(&dap), DapEvent::Response { command: observed, .. } if command == observed));
        }
    }

    #[test]
    fn invalid_dap_lengths_are_rejected_without_waiting_for_more_data() {
        let frame = format!("Content-Length: {}\r\n\r\n", usize::MAX);
        assert!(decode_dap_message(frame.as_bytes()).is_err());
        assert!(decode_dap_message(&vec![b'x'; 8192]).is_err());
        assert!(decode_dap_message(b"Content-Length: 32\r\n\r\n{").unwrap().is_none());
    }

    #[test]
    fn dap_content_length_request_and_response_framing_roundtrips() {
        let mut session = DapDebugSession::default();
        let req = session.build_dap_request("initialize", json!({ "adapterID": "lldb" }));
        let resp = json!({
            "seq": 2,
            "type": "response",
            "request_seq": 1,
            "success": true,
            "command": "initialize",
            "body": { "supportsConfigurationDoneRequest": true }
        });
        let stopped = json!({
            "seq": 3,
            "type": "event",
            "event": "stopped",
            "body": { "reason": "breakpoint", "threadId": 7, "description": "Hit BP" }
        });

        let mut wire = encode_dap_message(&req);
        wire.extend_from_slice(&encode_dap_message(&resp));
        wire.extend_from_slice(&encode_dap_message(&stopped));

        // Partial frame yields Ok(None)
        assert!(decode_dap_message(&wire[..8]).unwrap().is_none());

        let (v1, c1) = decode_dap_message(&wire).unwrap().unwrap();
        assert_eq!(v1, req);
        assert_eq!(parse_dap_message(&v1), None);

        let (v2, c2) = decode_dap_message(&wire[c1..]).unwrap().unwrap();
        assert_eq!(
            parse_dap_message(&v2),
            Some(DapEvent::Response {
                request_seq: 1,
                command: "initialize".into(),
                success: true,
                message: None,
                body: json!({ "supportsConfigurationDoneRequest": true }),
            })
        );

        let (v3, c3) = decode_dap_message(&wire[c1 + c2..]).unwrap().unwrap();
        assert_eq!(
            parse_dap_message(&v3),
            Some(DapEvent::Stopped {
                reason: "breakpoint".into(),
                thread_id: Some(7),
                description: Some("Hit BP".into()),
            })
        );
        assert_eq!(c1 + c2 + c3, wire.len());
    }
}
