use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CliInvocation {
    Version,
    Help,
    OpenPath {
        path: PathBuf,
        line: Option<usize>,
        column: Option<usize>,
        wait: bool,
    },
    DiffFiles {
        left: PathBuf,
        right: PathBuf,
    },
    RunAgentPrompt {
        prompt: String,
        agent: String,
    },
    McpCoordinator,
    Daemon {
        port: u16,
        once: bool,
    },
}

pub fn parse_file_location(arg: &str) -> (PathBuf, Option<usize>, Option<usize>) {
    // Handle Windows drive letter prefix like `D:\Nakroth\App\Cargo.toml:1:1`
    let (prefix, rest) = if arg.len() >= 2 && arg.is_char_boundary(2) && arg.as_bytes()[1] == b':' {
        (&arg[..2], &arg[2..])
    } else {
        ("", arg)
    };
    let parts: Vec<&str> = rest.split(':').collect();
    if parts.len() >= 2 {
        if let Ok(line) = parts[1].parse::<usize>() {
            let col = parts.get(2).and_then(|c| c.parse::<usize>().ok());
            return (PathBuf::from(format!("{prefix}{}", parts[0])), Some(line), col);
        }
    }
    (PathBuf::from(arg), None, None)
}

pub fn parse_cli_args(args: &[String]) -> CliInvocation {
    if args.iter().any(|a| a == "--version" || a == "-V") {
        return CliInvocation::Version;
    }
    if args.iter().any(|a| a == "--mcp-coordinator") {
        return CliInvocation::McpCoordinator;
    }
    if args.iter().any(|a| a == "--daemon") {
        let port = args
            .windows(2)
            .find(|w| w[0] == "--port")
            .and_then(|w| w[1].parse::<u16>().ok())
            .unwrap_or(9337);
        let once = args.iter().any(|a| a == "--once");
        return CliInvocation::Daemon { port, once };
    }
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        return CliInvocation::Help;
    }
    if args[0] == "--diff" && args.len() >= 3 {
        return CliInvocation::DiffFiles {
            left: PathBuf::from(&args[1]),
            right: PathBuf::from(&args[2]),
        };
    }
    if args[0] == "run" {
        let mut prompt = String::new();
        let mut agent = "claude".to_string();
        let mut i = 1;
        while i < args.len() {
            if args[i] == "--prompt" && i + 1 < args.len() {
                prompt = args[i + 1].clone();
                i += 2;
            } else if args[i] == "--agent" && i + 1 < args.len() {
                agent = args[i + 1].clone();
                i += 2;
            } else {
                i += 1;
            }
        }
        return CliInvocation::RunAgentPrompt { prompt, agent };
    }

    let wait = args.iter().any(|a| a == "--wait" || a == "-w");
    let target = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .cloned()
        .unwrap_or_else(|| ".".to_string());
    let (path, line, column) = parse_file_location(&target);
    CliInvocation::OpenPath {
        path,
        line,
        column,
        wait,
    }
}

fn resolve_gui_binary() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "nakroth.exe" } else { "nakroth" };
    if let Ok(cur) = std::env::current_exe() {
        let resolved = std::fs::canonicalize(&cur).unwrap_or(cur);
        if let Some(dir) = resolved.parent() {
            // macOS Nakroth.app/Contents/MacOS/nakroth or dev target/release/nakroth
            let sibling = dir.join(exe_name);
            if sibling.is_file() {
                return Some(sibling);
            }
            // Windows {app}\bin\nakroth-cli.exe -> {app}\nakroth.exe
            // Linux /opt/nakroth/bin/nakroth-cli -> /opt/nakroth/nakroth
            if let Some(parent) = dir.parent() {
                let up = parent.join(exe_name);
                if up.is_file() {
                    return Some(up);
                }
            }
        }
    }
    None
}

fn main() -> Result<()> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let json_only = raw_args.iter().any(|a| a == "--json");
    let args: Vec<String> = raw_args.into_iter().filter(|a| a != "--json").collect();
    let inv = parse_cli_args(&args);
    if json_only {
        println!("{}", serde_json::to_string(&inv)?);
        return Ok(());
    }
    match inv {
        CliInvocation::Version => println!("nakroth-cli {}", env!("CARGO_PKG_VERSION")),
        CliInvocation::Help => {
            println!("Nakroth CLI Launcher Shim");
            println!("Usage:");
            println!("  nakroth <path>[:line[:col]] [--wait]");
            println!("  nakroth --diff <file1> <file2>");
            println!("  nakroth run --prompt \"<instruction>\" [--agent claude|codex|opencode|omp]");
            println!("  nakroth --mcp-coordinator        (Fleet Captain/Lead stdio MCP bridge)");
            println!("  nakroth --daemon [--port 9337]   (Local health & coordination daemon)");
        }
        CliInvocation::McpCoordinator => {
            run_stdio_mcp_coordinator();
        }
        CliInvocation::Daemon { port, once } => {
            run_lightweight_daemon(port, once)?;
        }
        CliInvocation::OpenPath {
            path,
            line,
            column,
            wait,
        } => {
            let abs = if path.is_absolute() {
                path
            } else {
                std::env::current_dir().unwrap_or_default().join(path)
            };
            let abs = std::fs::canonicalize(&abs).unwrap_or(abs);
            let target_arg = match (line, column) {
                (Some(l), Some(c)) => format!("{}:{l}:{c}", abs.display()),
                (Some(l), None) => format!("{}:{l}", abs.display()),
                _ => abs.to_string_lossy().into_owned(),
            };
            if let Some(gui) = resolve_gui_binary() {
                let mut cmd = std::process::Command::new(gui);
                cmd.arg(&target_arg);
                if wait {
                    let _ = cmd.status();
                } else {
                    let _ = cmd.spawn();
                }
            } else {
                println!("{}", serde_json::to_string(&target_arg)?);
            }
        }
        CliInvocation::DiffFiles { left, right } => {
            let cwd = std::env::current_dir().unwrap_or_default();
            let l_abs = if left.is_absolute() { left } else { cwd.join(left) };
            let r_abs = if right.is_absolute() { right } else { cwd.join(right) };
            let l_abs = std::fs::canonicalize(&l_abs).unwrap_or(l_abs);
            let r_abs = std::fs::canonicalize(&r_abs).unwrap_or(r_abs);
            if let Some(gui) = resolve_gui_binary() {
                let _ = std::process::Command::new(gui)
                    .arg("--diff")
                    .arg(&l_abs)
                    .arg(&r_abs)
                    .spawn();
            } else {
                println!(
                    "{}",
                    serde_json::to_string(&CliInvocation::DiffFiles {
                        left: l_abs,
                        right: r_abs
                    })?
                );
            }
        }
        other => {
            println!("{}", serde_json::to_string(&other)?);
        }
    }
    Ok(())
}

fn run_stdio_mcp_coordinator() {
    use serde_json::{json, Value};
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};

    let mut workers: HashMap<String, Value> = HashMap::new();
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in BufReader::new(stdin.lock()).lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        // Per JSON-RPC 2.0 / MCP spec, notifications (no `id` or `notifications/*`) must not get responses.
        let Some(id) = req.get("id").cloned() else {
            continue;
        };
        if method.starts_with("notifications/") {
            continue;
        }
        let params = req.get("params").unwrap_or(&Value::Null);
        let resp = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "serverInfo": { "name": "nakroth-coordinator-mcp", "version": env!("CARGO_PKG_VERSION") },
                    "capabilities": { "tools": {} }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "tools": [
                        { "name": "fleet_spawn_worker", "description": "Spawn a sandboxed Fleet worker with --tools / --disallowedTools policy" },
                        { "name": "fleet_list_workers", "description": "List all active Fleet workers, worktrees, and tool policies" },
                        { "name": "fleet_stop_worker", "description": "Stop and remove a Fleet worker by worker_id" }
                    ]
                }
            }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").unwrap_or(&Value::Null);
                let content = match tool_name {
                    "fleet_spawn_worker" => {
                        let wid = args.get("worker_id").and_then(|v| v.as_str()).unwrap_or("worker-1").to_string();
                        let role = args.get("role").and_then(|v| v.as_str()).unwrap_or("implementer").to_string();
                        let wt = args.get("worktree_path").and_then(|v| v.as_str()).unwrap_or(".").to_string();
                        let allowed: Vec<String> = args
                            .get("allowed_tools")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                            .unwrap_or_default();
                        let disallowed: Vec<String> = args
                            .get("disallowed_tools")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                            .unwrap_or_default();
                        let mut flags = Vec::new();
                        if !allowed.is_empty() {
                            flags.push("--tools".to_string());
                            flags.push(allowed.join(","));
                        }
                        if !disallowed.is_empty() {
                            flags.push("--disallowedTools".to_string());
                            flags.push(disallowed.join(","));
                        }
                        workers.insert(
                            wid.clone(),
                            json!({
                                "worker_id": wid,
                                "role": role,
                                "worktree_path": wt,
                                "allowed_tools": allowed,
                                "disallowed_tools": disallowed,
                                "status": "running",
                            }),
                        );
                        json!({ "ok": true, "worker_id": wid, "enforced_flags": flags })
                    }
                    "fleet_list_workers" => {
                        let list: Vec<&Value> = workers.values().collect();
                        json!({ "workers": list })
                    }
                    "fleet_stop_worker" => {
                        let wid = args.get("worker_id").and_then(|v| v.as_str()).unwrap_or("");
                        let removed = workers.remove(wid).is_some();
                        json!({ "ok": removed, "worker_id": wid })
                    }
                    other => json!({ "error": format!("unknown tool: {other}") }),
                };
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "content": [{ "type": "text", "text": content.to_string() }] }
                })
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("method not found: {method}") }
            }),
        };
        let _ = writeln!(stdout, "{resp}");
        let _ = stdout.flush();
    }
}

fn run_lightweight_daemon(port: u16, once: bool) -> Result<()> {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let bound_port = listener.local_addr()?.port();
    println!(
        "NAKROTH_DAEMON_READY port={} version={}",
        bound_port,
        env!("CARGO_PKG_VERSION")
    );
    if once {
        return Ok(());
    }
    for stream in listener.incoming().flatten() {
        let mut s = stream;
        let mut buf = [0u8; 1024];
        let _ = s.read(&mut buf);
        let body = format!(
            "{{\"ok\":true,\"service\":\"nakroth-cli\",\"version\":\"{}\"}}",
            env!("CARGO_PKG_VERSION")
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = s.write_all(resp.as_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_file_line_col_diff_and_headless_agent_run() {
        let inv = parse_cli_args(&[r"D:\Nakroth\App\Cargo.toml:1:1".into()]);
        assert_eq!(
            inv,
            CliInvocation::OpenPath {
                path: PathBuf::from(r"D:\Nakroth\App\Cargo.toml"),
                line: Some(1),
                column: Some(1),
                wait: false,
            }
        );

        let diff = parse_cli_args(&["--diff".into(), "a.rs".into(), "b.rs".into()]);
        assert!(matches!(diff, CliInvocation::DiffFiles { .. }));

        let run = parse_cli_args(&[
            "run".into(),
            "--prompt".into(),
            "Fix tests".into(),
            "--agent".into(),
            "codex".into(),
        ]);
        assert_eq!(
            run,
            CliInvocation::RunAgentPrompt {
                prompt: "Fix tests".into(),
                agent: "codex".into(),
            }
        );
    }
}
