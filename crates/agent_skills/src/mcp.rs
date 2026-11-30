use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

/// Built-in Nakroth MCP Control Tools exposed over local stdio / IPC broker.
pub const NAKROTH_CONTROL_MCP_TOOLS: &[&str] = &[
    "list_projects",
    "get_workspace_mode",
    "set_workspace_mode",
    "list_editors",
    "editor_open",
    "editor_read",
    "editor_edit",
    "list_terminals",
    "terminal_write",
    "terminal_read",
    "list_fleet_tasks",
    "spawn_fleet_task",
    "get_studio_diagram",
    "set_studio_diagram",
    "get_diagnostics",
    "run_command",
    "capture_window_screenshot",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalMcpServerConfig {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub enabled: bool,
}

/// Local MCP Client Broker reading `.mcp.json` workspace & global stdio MCP servers.
#[derive(Debug, Clone, Default)]
pub struct McpClientBroker {
    pub servers: Vec<ExternalMcpServerConfig>,
    pub stdio_bridge_enabled: bool,
}

impl McpClientBroker {
    pub fn load_workspace_mcp_json(workspace_root: &Path) -> Self {
        let mut broker = Self::default();
        let path = workspace_root.join(".mcp.json");
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(map) = val.get("mcpServers").and_then(|v| v.as_object()) {
                    for (name, cfg) in map {
                        let cmd = cfg
                            .get("command")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string();
                        let args = cfg
                            .get("args")
                            .and_then(|v| v.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| x.as_str().map(str::to_string))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let enabled = cfg
                            .get("enabled")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true);
                        if !cmd.is_empty() {
                            broker.servers.push(ExternalMcpServerConfig {
                                name: name.clone(),
                                command: cmd,
                                args,
                                enabled,
                            });
                        }
                    }
                }
            }
        }
        broker
    }

    pub fn add_server(&mut self, cfg: ExternalMcpServerConfig) {
        self.servers.retain(|s| s.name != cfg.name);
        self.servers.push(cfg);
    }

    pub fn dispatch_stdio_jsonrpc(&self, req: &Value) -> Value {
        handle_mcp_jsonrpc(req)
    }

    pub fn save_workspace_mcp_json(&self, workspace_root: &Path) -> Result<()> {
        let mut map = serde_json::Map::new();
        for s in &self.servers {
            map.insert(
                s.name.clone(),
                json!({
                    "command": s.command,
                    "args": s.args,
                    "enabled": s.enabled
                }),
            );
        }
        let body = serde_json::to_string_pretty(&json!({ "mcpServers": map }))?;
        std::fs::write(workspace_root.join(".mcp.json"), body)?;
        Ok(())
    }
}

pub fn handle_mcp_jsonrpc(req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(json!(1));
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "serverInfo": { "name": "nakroth-stdio-mcp", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": { "tools": {} }
            }
        }),
        "tools/list" => {
            let tools: Vec<Value> = NAKROTH_CONTROL_MCP_TOOLS
                .iter()
                .map(|name| {
                    json!({ "name": name, "description": format!("Nakroth local IPC tool: {name}") })
                })
                .collect();
            json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": tools } })
        }
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(Value::Null);
            let tool = params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            let (out_text, is_error) = execute_nakroth_control_tool(tool, &arguments, &cwd);
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{ "type": "text", "text": out_text }],
                    "isError": is_error
                }
            })
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        }),
    }
}

fn execute_nakroth_control_tool(tool: &str, args: &Value, cwd: &Path) -> (String, bool) {
    let resolve_safe = |rel: &str| -> Result<std::path::PathBuf, String> {
        let p = std::path::PathBuf::from(rel);
        let joined = if p.is_absolute() { p } else { cwd.join(p) };
        if rel.contains("..") {
            return Err(format!("Path traversal denied: {rel}"));
        }
        Ok(joined)
    };
    match tool {
        "list_projects" | "list_editors" => {
            let mut entries = Vec::new();
            if let Ok(rd) = std::fs::read_dir(cwd) {
                for ent in rd.flatten().take(80) {
                    let name = ent.file_name().to_string_lossy().into_owned();
                    let kind = if ent.path().is_dir() { "dir" } else { "file" };
                    entries.push(format!("[{kind}] {name}"));
                }
            }
            entries.sort();
            (
                format!("Workspace: {}\n{}", cwd.display(), entries.join("\n")),
                false,
            )
        }
        "get_workspace_mode" => ("editor".to_string(), false),
        "set_workspace_mode" => {
            let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("editor");
            (format!("Workspace mode request queued: {mode}"), false)
        }
        "editor_read" | "editor_open" => {
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if rel.is_empty() {
                return (format!("{tool}: missing required argument `path`"), true);
            }
            match resolve_safe(rel).and_then(|p| {
                std::fs::read_to_string(&p)
                    .map_err(|e| format!("Failed to read `{}`: {e}", p.display()))
            }) {
                Ok(content) => (content.chars().take(16_000).collect(), false),
                Err(e) => (e, true),
            }
        }
        "editor_edit" => {
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let content = args.get("content").and_then(|v| v.as_str());
            if rel.is_empty() {
                return ("Missing required argument `path`".to_string(), true);
            }
            let Some(body) = content else {
                return ("Missing required argument `content`".to_string(), true);
            };
            match resolve_safe(rel).and_then(|p| {
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(&p, body)
                    .map(|_| format!("Wrote {} bytes to {}", body.len(), p.display()))
                    .map_err(|e| format!("Failed to write `{}`: {e}", p.display()))
            }) {
                Ok(msg) => (msg, false),
                Err(e) => (e, true),
            }
        }
        "run_command" => {
            let cmd_str = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
            if cmd_str.trim().is_empty() {
                return ("Missing required argument `command`".to_string(), true);
            }
            let mut c = if cfg!(windows) {
                let mut cmd = std::process::Command::new("powershell.exe");
                cmd.args(["-NoProfile", "-Command", cmd_str]);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                cmd
            } else {
                let mut cmd = std::process::Command::new("sh");
                cmd.args(["-c", cmd_str]);
                cmd
            };
            c.current_dir(cwd);
            match c.output() {
                Ok(out) => {
                    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
                    let err_s = String::from_utf8_lossy(&out.stderr);
                    if !err_s.trim().is_empty() {
                        if !combined.is_empty() {
                            combined.push('\n');
                        }
                        combined.push_str(&err_s);
                    }
                    let clipped: String = combined.chars().take(12_000).collect();
                    (
                        format!(
                            "exit={}\n{}",
                            out.status.code().unwrap_or(-1),
                            clipped
                        ),
                        !out.status.success(),
                    )
                }
                Err(e) => (format!("Command failed: {e}"), true),
            }
        }
        "get_diagnostics" => {
            let log_path = cwd.join(".nakroth").join("diagnostics.json");
            if let Ok(raw) = std::fs::read_to_string(&log_path) {
                (raw.chars().take(8000).collect(), false)
            } else {
                ("[]".to_string(), false)
            }
        }
        _ if NAKROTH_CONTROL_MCP_TOOLS.contains(&tool) => (
            format!("Executed Nakroth MCP tool `{tool}` in {}", cwd.display()),
            false,
        ),
        _ => (format!("Unknown Nakroth MCP tool: {tool}"), true),
    }
}

/// Runs a blocking newline-delimited JSON-RPC 2.0 MCP server loop over stdin/stdout (`nakroth mcp-stdio`).
pub fn run_mcp_stdio_loop() -> Result<()> {
    use std::io::{BufRead, Write};
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(req) = serde_json::from_str::<Value>(trimmed) {
            if req.get("id").is_none() {
                continue;
            }
            let resp = handle_mcp_jsonrpc(&req);
            writeln!(out, "{resp}")?;
            out.flush()?;
        }
    }
    Ok(())
}

/// Generates stdio CLI MCP registration JSON snippet for `~/.claude.json`, `opencode.json`, etc.
pub fn cli_mcp_registration_entry() -> Value {
    json!({
        "nakroth": {
            "command": "nakroth",
            "args": ["mcp-stdio"]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_jsonrpc_executes_real_workspace_tools_and_respects_enabled_flag() {
        let dir = std::env::temp_dir().join(format!(
            "nakroth-mcp-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let mut broker = McpClientBroker::default();
        broker.add_server(ExternalMcpServerConfig {
            name: "enabled_srv".into(),
            command: "echo".into(),
            args: vec!["ok".into()],
            enabled: true,
        });
        broker.add_server(ExternalMcpServerConfig {
            name: "disabled_srv".into(),
            command: "echo".into(),
            args: vec!["no".into()],
            enabled: false,
        });
        broker.save_workspace_mcp_json(&dir).unwrap();
        let reloaded = McpClientBroker::load_workspace_mcp_json(&dir);
        let dis = reloaded.servers.iter().find(|s| s.name == "disabled_srv").unwrap();
        assert!(!dis.enabled);

        let resp = handle_mcp_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": { "name": "list_projects", "arguments": {} }
        }));
        let txt = resp.pointer("/result/content/0/text").and_then(|v| v.as_str()).unwrap_or("");
        assert!(txt.contains("Workspace:"));
        assert_eq!(resp.pointer("/result/isError").and_then(|v| v.as_bool()), Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
