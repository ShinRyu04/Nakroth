use anyhow::Result;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DbEngineKind {
    Sqlite,
    Postgres,
    MySql,
    Redis,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbConnectionProfile {
    pub name: String,
    pub engine: DbEngineKind,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub username: String,
    pub uri_masked: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryPlanAdvice {
    pub plan_lines: Vec<String>,
    pub findings: Vec<String>,
    pub suggested_indexes: Vec<String>,
    pub score: u8, // 0..100
}

pub fn parse_connection_uri(name: &str, uri: &str) -> DbConnectionProfile {
    let trimmed = uri.trim();
    let (engine, default_port) = if trimmed.starts_with("postgres://") || trimmed.starts_with("postgresql://") {
        (DbEngineKind::Postgres, 5432)
    } else if trimmed.starts_with("mysql://") {
        (DbEngineKind::MySql, 3306)
    } else if trimmed.starts_with("redis://") || trimmed.starts_with("rediss://") {
        (DbEngineKind::Redis, 6379)
    } else {
        (DbEngineKind::Sqlite, 0)
    };

    let after_scheme = trimmed
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(trimmed);
    let (auth, host_and_db) = after_scheme
        .split_once('@')
        .map(|(a, b)| (Some(a), b))
        .unwrap_or((None, after_scheme));
    let username = auth
        .and_then(|a| a.split(':').next())
        .unwrap_or("")
        .to_string();
    let (host_port, db) = host_and_db
        .split_once('/')
        .unwrap_or((host_and_db, ""));
    let (host, port) = host_port
        .split_once(':')
        .map(|(h, p)| (h.to_string(), p.parse::<u16>().unwrap_or(default_port)))
        .unwrap_or_else(|| (host_port.to_string(), default_port));

    let uri_masked = if auth.is_some() {
        format!("{}://{}:***@{}", engine_label(engine).to_ascii_lowercase(), username, host_and_db)
    } else {
        trimmed.to_string()
    };

    DbConnectionProfile {
        name: name.to_string(),
        engine,
        host,
        port,
        database: db.split('?').next().unwrap_or("").to_string(),
        username,
        uri_masked,
    }
}

pub fn engine_label(e: DbEngineKind) -> &'static str {
    match e {
        DbEngineKind::Sqlite => "SQLite",
        DbEngineKind::Postgres => "PostgreSQL",
        DbEngineKind::MySql => "MySQL",
        DbEngineKind::Redis => "Redis",
    }
}

/// Analyzes EXPLAIN QUERY PLAN output (from SQLite, Postgres EXPLAIN, or MySQL EXPLAIN) and generates concrete index advice.
pub fn analyze_explain_plan(sql: &str, plan_lines: &[String]) -> QueryPlanAdvice {
    let mut findings = Vec::new();
    let mut suggested_indexes = Vec::new();
    let mut penalty: u8 = 0;

    let upper_sql = sql.to_ascii_uppercase();
    for line in plan_lines {
        let up = line.to_ascii_uppercase();
        if up.contains("SCAN ") && !up.contains("USING INDEX") && !up.contains("USING COVERING INDEX") {
            penalty = penalty.saturating_add(35);
            findings.push(format!("Full Table Scan detected: {line}"));
            if let Some(tbl) = extract_table_after(&up, "SCAN ") {
                if let Some(where_col) = extract_first_where_column(&upper_sql) {
                    suggested_indexes.push(format!(
                        "CREATE INDEX idx_{}_{} ON {}({});",
                        tbl.to_ascii_lowercase(),
                        where_col.to_ascii_lowercase(),
                        tbl.to_ascii_lowercase(),
                        where_col.to_ascii_lowercase()
                    ));
                }
            }
        } else if up.contains("SEQ SCAN") {
            penalty = penalty.saturating_add(35);
            findings.push(format!("Sequential Scan (Postgres): {line}"));
        } else if up.contains("USE TEMP B-TREE") || up.contains("FILESORT") {
            penalty = penalty.saturating_add(20);
            findings.push(format!("Temporary sort allocation: {line} — add composite index matching ORDER BY/GROUP BY."));
        } else if up.contains("SEARCH") && up.contains("INDEX") {
            findings.push(format!("Optimal index seek: {line}"));
        }
    }
    if upper_sql.contains("SELECT *") {
        penalty = penalty.saturating_add(10);
        findings.push("Avoid `SELECT *` in hot paths so covering indexes can satisfy queries without heap lookups.".into());
    }
    if findings.is_empty() {
        findings.push("Query plan looks healthy — no sequential table scans or temp sorts detected.".into());
    }
    QueryPlanAdvice {
        plan_lines: plan_lines.to_vec(),
        findings,
        suggested_indexes,
        score: 100u8.saturating_sub(penalty),
    }
}

fn extract_table_after(upper_line: &str, marker: &str) -> Option<String> {
    let idx = upper_line.find(marker)? + marker.len();
    let rest = upper_line[idx..].trim();
    let rest = rest.strip_prefix("TABLE ").unwrap_or(rest);
    let tok = rest.split_whitespace().next()?;
    Some(tok.trim_matches('"').trim_matches('`').to_string())
}

fn extract_first_where_column(upper_sql: &str) -> Option<String> {
    let idx = upper_sql.find("WHERE ")? + 6;
    let rest = upper_sql[idx..].trim();
    let tok = rest
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.')
        .find(|s| !s.is_empty())?;
    let col = tok.rsplit('.').next().unwrap_or(tok);
    Some(col.to_string())
}

/// Runs real `EXPLAIN QUERY PLAN` against a local SQLite database file.
pub fn explain_sqlite_query(db_path: &Path, sql: &str) -> Result<QueryPlanAdvice> {
    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let explain_sql = format!("EXPLAIN QUERY PLAN {sql}");
    let mut stmt = conn.prepare(&explain_sql)?;
    let mut lines = Vec::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let detail: String = row.get(3).unwrap_or_default();
        if !detail.is_empty() {
            lines.push(detail);
        }
    }
    Ok(analyze_explain_plan(sql, &lines))
}
