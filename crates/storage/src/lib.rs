pub mod checkpoint;

use anyhow::{Context, Result};
use chrono::Utc;
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub struct StateDb {
    path: PathBuf,
    conn: Arc<Mutex<Connection>>,
}

impl StateDb {
    pub fn open_default() -> Result<Self> {
        paths::ensure_all_dirs()?;
        Self::open(&paths::state_db_file())
    }

    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create db parent dir {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open sqlite db at {}", path.display()))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;
            ",
        )
        .context("failed to apply sqlite WAL pragmas")?;

        let db = Self {
            path: path.to_path_buf(),
            conn: Arc::new(Mutex::new(conn)),
        };
        db.run_migrations()?;
        Ok(db)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn journal_mode(&self) -> Result<String> {
        let conn = self.conn.lock();
        let mode: String = conn.query_row("PRAGMA journal_mode;", [], |row| row.get(0))?;
        Ok(mode)
    }

    fn run_migrations(&self) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                path TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                identity_color TEXT NOT NULL DEFAULT 'AbyssalCrimson',
                last_opened_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                project_id TEXT,
                workspace_mode TEXT NOT NULL DEFAULT 'Editor',
                window_bounds_json TEXT,
                clean_shutdown INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL,
                FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS chat_threads (
                id TEXT PRIMARY KEY,
                project_id TEXT,
                title TEXT NOT NULL,
                provider_kind TEXT NOT NULL,
                model_id TEXT NOT NULL,
                used_tokens INTEGER NOT NULL DEFAULT 0,
                max_tokens INTEGER NOT NULL DEFAULT 200000,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS chat_messages (
                id TEXT PRIMARY KEY,
                thread_id TEXT NOT NULL,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                thinking TEXT,
                tool_calls_json TEXT,
                checkpoint_id TEXT,
                created_at TEXT NOT NULL,
                FOREIGN KEY(thread_id) REFERENCES chat_threads(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS checkpoints (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                thread_id TEXT,
                message_id TEXT,
                git_tree_oid TEXT NOT NULL,
                summary TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS fleet_tasks (
                id TEXT PRIMARY KEY,
                project_id TEXT,
                parent_task_id TEXT,
                title TEXT NOT NULL,
                worktree_path TEXT,
                branch_name TEXT,
                status TEXT NOT NULL,
                decision_log_json TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS usage_ledger (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                provider_kind TEXT NOT NULL,
                model_id TEXT NOT NULL,
                input_tokens INTEGER NOT NULL DEFAULT 0,
                output_tokens INTEGER NOT NULL DEFAULT 0,
                saved_tokens INTEGER NOT NULL DEFAULT 0,
                recorded_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS usage_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                provider TEXT NOT NULL,
                model TEXT NOT NULL,
                is_subagent INTEGER NOT NULL DEFAULT 0,
                input_tokens INTEGER NOT NULL DEFAULT 0,
                cached_tokens INTEGER NOT NULL DEFAULT 0,
                output_tokens INTEGER NOT NULL DEFAULT 0,
                cost_usd REAL NOT NULL DEFAULT 0.0,
                recorded_at TEXT NOT NULL,
                epoch_secs INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS kv_store (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS fleet_task_spaces (
                project_path TEXT PRIMARY KEY,
                state_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS fleet_task_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                project_path TEXT NOT NULL,
                task_id TEXT,
                actor TEXT NOT NULL,
                kind TEXT NOT NULL,
                summary TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS fleet_captain_proposals (
                id TEXT PRIMARY KEY,
                project_path TEXT NOT NULL,
                goal TEXT NOT NULL,
                rows_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            ",
        )
        .context("failed to initialize Nakroth sqlite schema")?;
        Ok(())
    }

    pub fn kv_set(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO kv_store (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now],
        )?;
        Ok(())
    }

    pub fn kv_get(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let val = conn
            .query_row(
                "SELECT value FROM kv_store WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn upsert_project(
        &self,
        id: &str,
        path: &str,
        name: &str,
        identity_color: &str,
    ) -> Result<()> {
        let conn = self.conn.lock();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO projects (id, path, name, identity_color, last_opened_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(path) DO UPDATE SET
               name = excluded.name,
               identity_color = excluded.identity_color,
               last_opened_at = excluded.last_opened_at",
            params![id, path, name, identity_color, now],
        )?;
        Ok(())
    }

    pub fn get_project_color(&self, path: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let val = conn
            .query_row(
                "SELECT identity_color FROM projects WHERE path = ?1",
                params![path],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn with_connection<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> Result<T>,
    {
        let conn = self.conn.lock();
        f(&conn)
    }

    pub fn record_usage_event(&self, ev: &UsageEventRow) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO usage_events (session_id, provider, model, is_subagent, input_tokens, cached_tokens, output_tokens, cost_usd, recorded_at, epoch_secs)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                ev.session_id,
                ev.provider,
                ev.model,
                if ev.is_subagent { 1i64 } else { 0i64 },
                ev.input_tokens as i64,
                ev.cached_tokens as i64,
                ev.output_tokens as i64,
                ev.cost_usd,
                ev.recorded_at,
                ev.epoch_secs,
            ],
        )?;
        Ok(())
    }

    pub fn list_usage_events(&self, since_epoch_secs: i64) -> Result<Vec<UsageEventRow>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT session_id, provider, model, is_subagent, input_tokens, cached_tokens, output_tokens, cost_usd, recorded_at, epoch_secs
             FROM usage_events
             WHERE epoch_secs >= ?1
             ORDER BY epoch_secs ASC, id ASC",
        )?;
        let rows = stmt
            .query_map(params![since_epoch_secs], |row| {
                Ok(UsageEventRow {
                    session_id: row.get(0)?,
                    provider: row.get(1)?,
                    model: row.get(2)?,
                    is_subagent: row.get::<_, i64>(3)? != 0,
                    input_tokens: row.get::<_, i64>(4)?.max(0) as u64,
                    cached_tokens: row.get::<_, i64>(5)?.max(0) as u64,
                    output_tokens: row.get::<_, i64>(6)?.max(0) as u64,
                    cost_usd: row.get(7)?,
                    recorded_at: row.get(8)?,
                    epoch_secs: row.get(9)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(rows)
    }

    pub fn save_fleet_state_json(&self, project_path: &str, state_json: &str) -> Result<()> {
        let conn = self.conn.lock();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO fleet_task_spaces (project_path, state_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(project_path) DO UPDATE SET
               state_json = excluded.state_json,
               updated_at = excluded.updated_at",
            params![project_path, state_json, now],
        )?;
        Ok(())
    }

    pub fn load_fleet_state_json(&self, project_path: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let val = conn
            .query_row(
                "SELECT state_json FROM fleet_task_spaces WHERE project_path = ?1",
                params![project_path],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn append_fleet_task_event(
        &self,
        project_path: &str,
        task_id: Option<&str>,
        actor: &str,
        kind: &str,
        summary: &str,
    ) -> Result<()> {
        let conn = self.conn.lock();
        let now = Utc::now().format("%H:%M:%S").to_string();
        conn.execute(
            "INSERT INTO fleet_task_events (project_path, task_id, actor, kind, summary, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![project_path, task_id, actor, kind, summary, now],
        )?;
        Ok(())
    }

    pub fn list_fleet_task_events(
        &self,
        project_path: &str,
        limit: usize,
    ) -> Result<Vec<FleetTaskEventRow>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, task_id, actor, kind, summary, created_at
             FROM fleet_task_events
             WHERE project_path = ?1
             ORDER BY id DESC
             LIMIT ?2",
        )?;
        let mut rows: Vec<FleetTaskEventRow> = stmt
            .query_map(params![project_path, limit as i64], |row| {
                Ok(FleetTaskEventRow {
                    id: row.get(0)?,
                    task_id: row.get(1)?,
                    actor: row.get(2)?,
                    kind: row.get(3)?,
                    summary: row.get(4)?,
                    created_at: row.get(5)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        rows.reverse();
        Ok(rows)
    }

    pub fn save_fleet_proposal(
        &self,
        id: &str,
        project_path: &str,
        goal: &str,
        rows_json: &str,
    ) -> Result<()> {
        let conn = self.conn.lock();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO fleet_captain_proposals (id, project_path, goal, rows_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(id) DO UPDATE SET
               goal = excluded.goal,
               rows_json = excluded.rows_json,
               updated_at = excluded.updated_at",
            params![id, project_path, goal, rows_json, now],
        )?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FleetTaskEventRow {
    pub id: i64,
    pub task_id: Option<String>,
    pub actor: String,
    pub kind: String,
    pub summary: String,
    pub created_at: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UsageEventRow {
    pub session_id: String,
    pub provider: String,
    pub model: String,
    pub is_subagent: bool,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub recorded_at: String,
    pub epoch_secs: i64,
}

/// Estimates USD cost per 1M tokens for popular frontier & local models.
pub fn estimate_cost_usd(
    model: &str,
    input_tokens: u64,
    cached_tokens: u64,
    output_tokens: u64,
) -> f64 {
    let m = model.to_ascii_lowercase();
    if m.contains("free") || m.contains("ollama") || m.contains("local") {
        return 0.0;
    }
    // (input $/1M, cache_read $/1M, output $/1M)
    let (in_rate, cache_rate, out_rate) = if m.contains("opus") {
        (15.0, 1.5, 75.0)
    } else if m.contains("sonnet") {
        (3.0, 0.3, 15.0)
    } else if m.contains("haiku") {
        (0.8, 0.08, 4.0)
    } else if m.contains("gpt-5") || m.contains("o3") || m.contains("codex") {
        (2.5, 0.25, 10.0)
    } else if m.contains("mini") || m.contains("flash") {
        (0.15, 0.03, 0.6)
    } else if m.contains("gemini") {
        (1.25, 0.125, 5.0)
    } else if m.contains("deepseek") {
        (0.27, 0.07, 1.1)
    } else {
        (1.5, 0.15, 6.0)
    };
    let non_cached = input_tokens.saturating_sub(cached_tokens) as f64;
    (non_cached * in_rate + (cached_tokens as f64) * cache_rate + (output_tokens as f64) * out_rate)
        / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn opens_wal_database_and_persists_kv() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("nakroth-storage-{nanos}"));
        let db_path = tmp.join("state.sqlite");
        let db = StateDb::open(&db_path).expect("db should open");
        assert_eq!(db.journal_mode().unwrap().to_lowercase(), "wal");
        db.kv_set("theme", "nakroth-abyssal-crimson").unwrap();
        assert_eq!(
            db.kv_get("theme").unwrap().as_deref(),
            Some("nakroth-abyssal-crimson")
        );
        db.upsert_project("p1", r"D:\Nakroth\App", "Nakroth", "AbyssalCrimson")
            .unwrap();
        assert_eq!(
            db.get_project_color(r"D:\Nakroth\App").unwrap().as_deref(),
            Some("AbyssalCrimson")
        );
        drop(db);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn shadow_checkpoint_rewinds_files_deletes_new_files_and_supports_undo_rewind() {
        use checkpoint::{CheckpointManager, RewindMode};
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let ws = std::env::temp_dir().join(format!("nakroth-cp-ws-{nanos}"));
        let store = std::env::temp_dir().join(format!("nakroth-cp-store-{nanos}"));
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("a.rs"), "v1").unwrap();

        let mut mgr = CheckpointManager::new(store.clone());
        let cp1 = mgr.create_snapshot(&ws, "th-1", 1, "Before turn 2").unwrap();

        // Turn 2 modifies a.rs and creates extra.rs
        std::fs::write(ws.join("a.rs"), "v2_modified").unwrap();
        std::fs::write(ws.join("extra.rs"), "new_file").unwrap();

        // Rewind to cp1 -> restores v1 and deletes extra.rs
        mgr.rewind_to(&ws, &cp1.id, RewindMode::CodeAndConversation).unwrap();
        assert_eq!(std::fs::read_to_string(ws.join("a.rs")).unwrap(), "v1");
        assert!(!ws.join("extra.rs").exists());

        // Undo Rewind -> restores v2_modified and extra.rs!
        assert!(mgr.undo_rewind(&ws).unwrap());
        assert_eq!(std::fs::read_to_string(ws.join("a.rs")).unwrap(), "v2_modified");
        assert!(ws.join("extra.rs").exists());

        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&store);
    }

    #[test]
    fn persists_fleet_task_spaces_events_and_captain_proposals() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("nakroth-fleet-ledger-{nanos}"));
        let db = StateDb::open(&tmp.join("state.sqlite")).expect("db open");

        db.save_fleet_state_json(r"D:\Repo", r#"{"tasks":["t1"]}"#)
            .unwrap();
        assert_eq!(
            db.load_fleet_state_json(r"D:\Repo").unwrap().as_deref(),
            Some(r#"{"tasks":["t1"]}"#)
        );

        db.append_fleet_task_event(r"D:\Repo", Some("task-1"), "Radar", "conflict_radar", "Clean")
            .unwrap();
        db.append_fleet_task_event(r"D:\Repo", Some("task-1"), "User", "integrated", "Merged")
            .unwrap();
        let evs = db.list_fleet_task_events(r"D:\Repo", 10).unwrap();
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].kind, "conflict_radar");
        assert_eq!(evs[1].kind, "integrated");

        db.save_fleet_proposal("prop-1", r"D:\Repo", "Ship Fleet", r#"[{"title":"A"}]"#)
            .unwrap();

        drop(db);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
