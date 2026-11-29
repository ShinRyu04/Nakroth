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

/// Local MCP Client Broker reading `.mcp.json` workspace & global stdio MCP servers (Koma / Necoder).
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
                        if !cmd.is_empty() {
                            broker.servers.push(ExternalMcpServerConfig {
                                name: name.clone(),
                                command: cmd,
                                args,
                                enabled: true,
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
            let tool = req
                .get("params")
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{ "type": "text", "text": format!("nakroth stdio mcp ok: {tool}") }]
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

/// Generates stdio CLI MCP registration JSON snippet for `~/.claude.json`, `opencode.json`, etc.
pub fn cli_mcp_registration_entry() -> Value {
    json!({
        "nakroth": {
            "command": "nakroth",
            "args": ["mcp-stdio"]
        }
    })
}
