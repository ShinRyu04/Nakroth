use anyhow::{bail, Result};
use rusqlite::{types::ValueRef, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::Instant;

pub const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SqliteSchemaEntry {
    pub kind: String, // table | view | index
    pub name: String,
    pub sql: Option<String>,
    pub row_count: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SqliteQueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub elapsed_ms: f64,
}

pub fn is_sqlite_file(path: &Path) -> bool {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        if matches!(ext.to_ascii_lowercase().as_str(), "db" | "sqlite" | "sqlite3" | "db3") {
            return true;
        }
    }
    if let Ok(mut f) = File::open(path) {
        let mut buf = [0u8; 16];
        if f.read_exact(&mut buf).is_ok() {
            return &buf == SQLITE_MAGIC;
        }
    }
    false
}

pub struct SqliteStudio {
    conn: Connection,
}

impl SqliteStudio {
    pub fn open_read_only(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Ok(Self { conn })
    }

    /// Opens a SQLite database in read-write mode for inline cell edits & SQL execution (Fase 62).
    pub fn open_read_write(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Ok(Self { conn })
    }

    /// Executes any SQL query (SELECT/PRAGMA/EXPLAIN returns rows; INSERT/UPDATE/DELETE returns affected row count).
    pub fn execute_any(&self, sql: &str, max_rows: usize) -> Result<SqliteQueryResult> {
        let upper = sql.trim().to_ascii_uppercase();
        if upper.starts_with("SELECT")
            || upper.starts_with("PRAGMA")
            || upper.starts_with("EXPLAIN")
            || upper.starts_with("WITH")
        {
            return self.query_read_only(sql, max_rows);
        }
        let t0 = Instant::now();
        let affected = self.conn.execute(sql, [])?;
        Ok(SqliteQueryResult {
            columns: vec!["status".into(), "rows_affected".into()],
            rows: vec![vec!["OK".into(), affected.to_string()]],
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        })
    }

    pub fn list_schema(&self) -> Result<Vec<SqliteSchemaEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT type, name, sql FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;

        let mut entries = Vec::new();
        for r in rows {
            let (kind, name, sql) = r?;
            let row_count = if kind == "table" || kind == "view" {
                let escaped = name.replace('"', "\"\"");
                self.conn
                    .query_row(&format!("SELECT COUNT(*) FROM \"{escaped}\""), [], |row| {
                        row.get::<_, u64>(0)
                    })
                    .ok()
            } else {
                None
            };
            entries.push(SqliteSchemaEntry {
                kind,
                name,
                sql,
                row_count,
            });
        }
        Ok(entries)
    }

    pub fn query_read_only(&self, sql: &str, max_rows: usize) -> Result<SqliteQueryResult> {
        let trimmed = sql.trim().to_ascii_uppercase();
        if !(trimmed.starts_with("SELECT")
            || trimmed.starts_with("PRAGMA")
            || trimmed.starts_with("EXPLAIN")
            || trimmed.starts_with("WITH"))
        {
            bail!("SQLite Studio runner only allows read-only SELECT/PRAGMA/EXPLAIN/WITH queries");
        }
        let t0 = Instant::now();
        let mut stmt = self.conn.prepare(sql)?;
        let columns: Vec<String> = stmt.column_names().iter().map(|s| (*s).to_string()).collect();
        let col_count = columns.len();
        let mut out_rows = Vec::new();
        let mut raw_rows = stmt.query([])?;
        while let Some(row) = raw_rows.next()? {
            if out_rows.len() >= max_rows {
                break;
            }
            let mut vals = Vec::with_capacity(col_count);
            for i in 0..col_count {
                let s = match row.get_ref(i)? {
                    ValueRef::Null => "NULL".to_string(),
                    ValueRef::Integer(v) => v.to_string(),
                    ValueRef::Real(v) => format!("{v}"),
                    ValueRef::Text(b) => String::from_utf8_lossy(b).into_owned(),
                    ValueRef::Blob(b) => format!("<BLOB {} bytes>", b.len()),
                };
                vals.push(s);
            }
            out_rows.push(vals);
        }
        Ok(SqliteQueryResult {
            columns,
            rows: out_rows,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        })
    }

    pub fn format_ddl_for_ai_agent(&self) -> Result<String> {
        let schema = self.list_schema()?;
        let mut out = String::from("SQLite Database Schema (DDL):\n```sql\n");
        for item in schema {
            if let Some(sql) = item.sql {
                out.push_str(&sql);
                out.push_str(";\n");
            }
        }
        out.push_str("```\n");
        Ok(out)
    }
}
