use anyhow::Result;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryRecord {
    pub id: String,
    pub scope: String,
    pub category: String,
    pub rule_text: String,
    pub created_at: String,
}

/// Persistent Cross-Session Agent Memory Bank & `/learn` Rule Engine (Fase 77).
pub struct AgentMemoryBank {
    conn: Connection,
}

impl AgentMemoryBank {
    pub fn open(db_path: &Path) -> Result<Self> {
        let conn = Connection::open(db_path)?;
        Self::init_schema(&conn)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_schema(&conn)?;
        Ok(Self { conn })
    }

    fn init_schema(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS agent_memories (
                id TEXT PRIMARY KEY,
                scope TEXT NOT NULL,
                category TEXT NOT NULL,
                rule_text TEXT NOT NULL,
                created_at TEXT NOT NULL
            );",
        )?;
        Ok(())
    }

    pub fn remember(&self, scope: &str, category: &str, rule_text: &str) -> Result<MemoryRecord> {
        let rec = MemoryRecord {
            id: Uuid::new_v4().to_string(),
            scope: scope.to_string(),
            category: category.to_string(),
            rule_text: rule_text.trim().to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        self.conn.execute(
            "INSERT INTO agent_memories (id, scope, category, rule_text, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![rec.id, rec.scope, rec.category, rec.rule_text, rec.created_at],
        )?;
        Ok(rec)
    }

    /// Parses `/learn [category:] rule text` and saves it cleanly.
    pub fn learn_from_command(&self, scope: &str, raw_cmd: &str) -> Result<MemoryRecord> {
        let stripped = raw_cmd.trim().strip_prefix("/learn").unwrap_or(raw_cmd).trim();
        let (cat, body) = if let Some((c, b)) = stripped.split_once(':') {
            if c.len() <= 24 && !c.contains(' ') {
                (c.trim(), b.trim())
            } else {
                ("preference", stripped)
            }
        } else {
            ("preference", stripped)
        };
        self.remember(scope, cat, body)
    }

    pub fn recall(&self, query: &str, limit: usize) -> Result<Vec<MemoryRecord>> {
        let like = format!("%{}%", query.trim());
        let mut stmt = self.conn.prepare(
            "SELECT id, scope, category, rule_text, created_at FROM agent_memories
             WHERE rule_text LIKE ?1 OR category LIKE ?1 OR scope LIKE ?1
             ORDER BY created_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![like, limit as i64], |r| {
            Ok(MemoryRecord {
                id: r.get(0)?,
                scope: r.get(1)?,
                category: r.get(2)?,
                rule_text: r.get(3)?,
                created_at: r.get(4)?,
            })
        })?;
        Ok(rows.flatten().collect())
    }

    pub fn forget(&self, id: &str) -> Result<usize> {
        Ok(self
            .conn
            .execute("DELETE FROM agent_memories WHERE id = ?1", params![id])?)
    }
}
