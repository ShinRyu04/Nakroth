// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/main_thread_github.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
use serde_json::{json, Value};
use std::process::Command;

pub(super) fn fetch_gist(id: &str) -> Value {
    if id.is_empty() || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return error("validation", "Invalid gist identifier");
    }
    let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let result = cmd.args(["-q", "--silent", "--max-time", "12", "--max-filesize", "8388608",
        "-H", "Accept: application/vnd.github+json", "-H", "X-GitHub-Api-Version: 2022-11-28",
        "--write-out", "\n%{http_code}"]).arg(format!("https://api.github.com/gists/{id}")).output();
    let Ok(output) = result else { return error("network", "GitHub transport unavailable") };
    if !output.status.success() { return error("network", "Could not fetch gist"); }
    let raw = String::from_utf8_lossy(&output.stdout);
    let Some((body, status)) = raw.rsplit_once('\n') else { return error("invalidResponse", "Missing status") };
    let status = status.parse::<u16>().unwrap_or(0);
    if status != 200 {
        let code = match status {
            401 => "authentication", 403 => "authorization", 404 => "notFound", 422 => "validation",
            429 => "rateLimit", 500.. => "server", _ => "unknown",
        };
        return json!({"kind":"error","error":{"code":code,"message":format!("GitHub request failed with status {status}"),"status":status}});
    }
    match serde_json::from_str::<Value>(body) {
        Ok(gist) if gist["files"].is_object() => json!({"kind":"ok","value":gist_dto(&gist)}),
        _ => error("invalidResponse", "Invalid gist response"),
    }
}

fn gist_dto(gist: &Value) -> Value {
    let files: Vec<Value> = gist["files"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(_, file)| json!({ "content": file["content"].as_str().unwrap_or_default(), "isBinary": file["encoding"] == "base64", "truncated": file["truncated"] == true }))
        .collect();
    json!({ "id": gist["id"], "htmlUrl": gist["html_url"], "files": files })
}

pub(super) fn error(code: &str, message: &str) -> Value {
    json!({ "kind": "error", "error": { "code": code, "message": message } })
}

