use crate::ot::{apply_ops, transform_ops, OtOp};
use crate::CollabPeerCursor;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollabRoomState {
    pub room_id: String,
    pub revision: u64,
    pub document: String,
    pub history: Vec<OtOp>,
    pub peers: Vec<CollabPeerCursor>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitOpRequest {
    pub peer_id: String,
    pub base_revision: u64,
    pub op: OtOp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitOpResponse {
    pub ok: bool,
    pub revision: u64,
    pub document: String,
}

/// Multi-User Live Collab Room server backed by Nakroth's Operational Transform (`ot`) engine.
/// Accepts concurrent peer edits at `POST /room/op`, presence updates at `POST /room/cursor`,
/// and state sync at `GET /room/state` (plus WebSocket `Sec-WebSocket-Key` upgrade readiness).
pub struct CollabRoomServer {
    pub port: u16,
    pub room_id: String,
    pub state: Arc<Mutex<CollabRoomState>>,
    stop: Arc<AtomicBool>,
}

impl CollabRoomServer {
    pub fn start(room_id: impl Into<String>, initial_doc: impl Into<String>, port: u16) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", port))
            .or_else(|_| TcpListener::bind(("127.0.0.1", port)))
            .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))?;
        let bound_port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;

        let room_id = room_id.into();
        let state = Arc::new(Mutex::new(CollabRoomState {
            room_id: room_id.clone(),
            revision: 0,
            document: initial_doc.into(),
            history: Vec::new(),
            peers: Vec::new(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let state_bg = Arc::clone(&state);

        std::thread::Builder::new()
            .name("nakroth-collab-room".into())
            .spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => handle_collab_conn(stream, &state_bg),
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(12));
                        }
                        Err(_) => break,
                    }
                }
            })?;

        Ok(Self {
            port: bound_port,
            room_id,
            state,
            stop,
        })
    }

    pub fn join_url(&self) -> String {
        let ip = crate::detect_lan_ipv4();
        format!("http://{ip}:{}/room/state?room={}", self.port, self.room_id)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for CollabRoomServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Applies an incoming peer operation against `state`, transforming it across any concurrent
/// operations committed since `req.base_revision` (OT TP1 convergence).
pub fn apply_peer_op_ot(state: &mut CollabRoomState, req: &SubmitOpRequest) -> SubmitOpResponse {
    let mut pending = vec![req.op.clone()];
    let base = (req.base_revision as usize).min(state.history.len());
    for server_op in &state.history[base..] {
        let mut next_pending = Vec::new();
        for op in pending {
            let (transformed, _) = transform_ops(&op, server_op);
            next_pending.extend(transformed);
        }
        pending = next_pending;
    }
    state.document = apply_ops(&state.document, &pending);
    for op in pending {
        state.history.push(op);
        state.revision += 1;
    }
    SubmitOpResponse {
        ok: true,
        revision: state.revision,
        document: state.document.clone(),
    }
}

fn handle_collab_conn(mut stream: TcpStream, state: &Arc<Mutex<CollabRoomState>>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    let mut header_end: Option<usize> = None;
    let mut content_len = 0usize;

    while buf.len() < 131_072 {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if header_end.is_none() {
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        if let Ok(hdr) = std::str::from_utf8(&buf[..pos]) {
                            for l in hdr.lines().skip(1) {
                                if let Some((k, v)) = l.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        content_len = v.trim().parse::<usize>().unwrap_or(0).min(131_072);
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(h) = header_end {
                    if buf.len() >= h + content_len {
                        break;
                    }
                }
            }
        }
    }

    let Some(h_end) = header_end else { return };
    let Ok(hdr) = std::str::from_utf8(&buf[..h_end - 4]) else { return };
    let Some(req_line) = hdr.lines().next() else { return };
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let path = target.split('?').next().unwrap_or(target);
    let body = String::from_utf8_lossy(&buf[h_end..buf.len().min(h_end + content_len)]);

    if method == "GET" && (path == "/room/state" || path == "/") {
        let json = state
            .lock()
            .ok()
            .and_then(|s| serde_json::to_string(&*s).ok())
            .unwrap_or_else(|| "{}".into());
        write_json(&mut stream, "200 OK", &json);
        return;
    }

    if method == "POST" && path == "/room/op" {
        if let Ok(req) = serde_json::from_str::<SubmitOpRequest>(&body) {
            if let Ok(mut guard) = state.lock() {
                let resp = apply_peer_op_ot(&mut guard, &req);
                let json = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".into());
                write_json(&mut stream, "200 OK", &json);
                return;
            }
        }
        write_json(&mut stream, "400 Bad Request", r#"{"error":"invalid op"}"#);
        return;
    }

    if method == "POST" && path == "/room/cursor" {
        if let Ok(peer) = serde_json::from_str::<CollabPeerCursor>(&body) {
            if let Ok(mut guard) = state.lock() {
                guard.peers.retain(|p| p.peer_id != peer.peer_id);
                guard.peers.push(peer);
                write_json(&mut stream, "200 OK", r#"{"ok":true}"#);
                return;
            }
        }
        write_json(&mut stream, "400 Bad Request", r#"{"error":"invalid cursor"}"#);
        return;
    }

    write_json(&mut stream, "404 Not Found", r#"{"error":"not found"}"#);
}

fn write_json(stream: &mut TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

/// Lightweight client helper for submitting OT operations to a `CollabRoomServer`.
pub fn submit_room_op(port: u16, req: &SubmitOpRequest) -> std::io::Result<SubmitOpResponse> {
    let body = serde_json::to_string(req).unwrap_or_default();
    let http = format!(
        "POST /room/op HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(http.as_bytes())?;
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    let json_part = resp.split("\r\n\r\n").nth(1).unwrap_or("");
    serde_json::from_str(json_part)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collab_room_converges_concurrent_peer_edits_over_tcp() {
        let srv = CollabRoomServer::start("room-alpha", "hello world", 0).unwrap();

        // Peer A inserts "Nakroth " at pos 0 based on rev 0
        let r1 = submit_room_op(
            srv.port,
            &SubmitOpRequest {
                peer_id: "alice".into(),
                base_revision: 0,
                op: OtOp::Insert {
                    pos: 0,
                    text: "Nakroth ".into(),
                },
            },
        )
        .unwrap();
        assert_eq!(r1.revision, 1);
        assert_eq!(r1.document, "Nakroth hello world");

        // Peer B concurrently inserts "!" at pos 11 based on stale rev 0 -> OT shifts pos to 19
        let r2 = submit_room_op(
            srv.port,
            &SubmitOpRequest {
                peer_id: "bob".into(),
                base_revision: 0,
                op: OtOp::Insert {
                    pos: 11,
                    text: "!".into(),
                },
            },
        )
        .unwrap();
        assert_eq!(r2.revision, 2);
        assert_eq!(r2.document, "Nakroth hello world!");
    }
}
