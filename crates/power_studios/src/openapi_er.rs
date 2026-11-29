use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpListener;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenApiEndpoint {
    pub path: String,
    pub method: String,
    pub summary: String,
    pub sample_response_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErColumn {
    pub name: String,
    pub col_type: String,
    pub is_pk: bool,
    pub fk_target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErTable {
    pub name: String,
    pub columns: Vec<ErColumn>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErDiagram {
    pub tables: Vec<ErTable>,
    pub relations: Vec<(String, String, String)>, // (from_table, to_table, label)
}

/// Parses an OpenAPI 3.0/3.1 JSON document into structured endpoints for visual exploration & mock serving (Fase 83).
pub fn parse_openapi_json(raw: &str) -> Result<Vec<OpenApiEndpoint>, String> {
    let val: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let Some(paths) = val.get("paths").and_then(|v| v.as_object()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (path, ops) in paths {
        let Some(op_map) = ops.as_object() else {
            continue;
        };
        for (method, detail) in op_map {
            let m_up = method.to_ascii_uppercase();
            if !matches!(m_up.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
                continue;
            }
            let summary = detail
                .get("summary")
                .or_else(|| detail.get("operationId"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let sample_response_json = format!(
                "{{\"mock\":true,\"method\":\"{}\",\"path\":\"{}\"}}",
                m_up, path
            );
            out.push(OpenApiEndpoint {
                path: path.clone(),
                method: m_up,
                summary,
                sample_response_json,
            });
        }
    }
    Ok(out)
}

/// Starts a lightweight background loopback HTTP mock server on `127.0.0.1:0` serving OpenAPI endpoints (Fase 83).
pub fn start_mock_openapi_server(endpoints: Vec<OpenApiEndpoint>) -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut s = stream;
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let first = req.lines().next().unwrap_or("GET / HTTP/1.1");
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or("GET");
            let path = parts.next().unwrap_or("/");
            let body = endpoints
                .iter()
                .find(|e| e.method.eq_ignore_ascii_case(method) && e.path == path)
                .map(|e| e.sample_response_json.clone())
                .unwrap_or_else(|| format!("{{\"ok\":true,\"path\":\"{path}\",\"endpoints\":{}}}", endpoints.len()));
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes());
        }
    });
    Ok(port)
}

/// Parses SQL DDL (`CREATE TABLE ...`) or Prisma `model ... {}` schemas into an ER Diagram (Fase 84).
pub fn parse_schema_to_er_diagram(src: &str) -> ErDiagram {
    let mut tables = Vec::new();
    let mut relations = Vec::new();
    let mut cur_table: Option<ErTable> = None;

    for raw in src.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with("--") || t.starts_with("//") {
            continue;
        }
        let up = t.to_ascii_uppercase();
        if up.starts_with("CREATE TABLE") {
            let after = t[12..].trim().trim_start_matches("IF NOT EXISTS").trim();
            let name = after
                .split(|c: char| c.is_whitespace() || c == '(')
                .next()
                .unwrap_or("table")
                .trim_matches('"')
                .trim_matches('`')
                .to_string();
            cur_table = Some(ErTable {
                name,
                columns: Vec::new(),
            });
            continue;
        }
        if let Some(rest) = t.strip_prefix("model ") {
            let name = rest.split_whitespace().next().unwrap_or("Model").to_string();
            cur_table = Some(ErTable {
                name,
                columns: Vec::new(),
            });
            continue;
        }
        if t.starts_with(')') || t.starts_with('}') {
            if let Some(tbl) = cur_table.take() {
                tables.push(tbl);
            }
            continue;
        }
        if let Some(tbl) = &mut cur_table {
            let clean = t.trim_end_matches(',');
            let parts: Vec<&str> = clean.split_whitespace().collect();
            if parts.len() >= 2 && !parts[0].eq_ignore_ascii_case("PRIMARY") && !parts[0].eq_ignore_ascii_case("FOREIGN") {
                let col_name = parts[0].trim_matches('"').trim_matches('`').to_string();
                let col_type = parts[1].to_string();
                let is_pk = up.contains("PRIMARY KEY") || t.contains("@id");
                let fk_target = if let Some(idx) = up.find("REFERENCES ") {
                    let target = t[idx + 11..]
                        .split(|c: char| c == '(' || c.is_whitespace())
                        .next()
                        .unwrap_or("")
                        .trim_matches('"')
                        .to_string();
                    if !target.is_empty() {
                        relations.push((tbl.name.clone(), target.clone(), col_name.clone()));
                        Some(target)
                    } else {
                        None
                    }
                } else {
                    None
                };
                tbl.columns.push(ErColumn {
                    name: col_name,
                    col_type,
                    is_pk,
                    fk_target,
                });
            }
        }
    }
    if let Some(tbl) = cur_table {
        tables.push(tbl);
    }
    ErDiagram { tables, relations }
}

pub fn er_diagram_to_mermaid(diagram: &ErDiagram) -> String {
    let mut out = String::from("erDiagram\n");
    for tbl in &diagram.tables {
        out.push_str(&format!("    {} {{\n", tbl.name));
        for col in &tbl.columns {
            let tag = if col.is_pk { " PK" } else if col.fk_target.is_some() { " FK" } else { "" };
            out.push_str(&format!("        {} {}{}\n", col.col_type, col.name, tag));
        }
        out.push_str("    }\n");
    }
    for (from, to, lbl) in &diagram.relations {
        out.push_str(&format!("    {} }}o--|| {} : \"{}\"\n", from, to, lbl));
    }
    out
}
