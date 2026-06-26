use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextItem {
    #[serde(rename = "type")]
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input: u64,
    pub output: u64,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Entry {
    pub id: i64,
    pub prompt: String,
    pub context: Vec<ContextItem>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Review {
    pub id: i64,
    pub entry_id: i64,
    pub agent_output: String,
    pub token_usage: Option<TokenUsage>,
    pub duration_ms: Option<i64>,
    pub created_at: String,
}

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open() -> Result<Self> {
        let data_dir = dirs::data_local_dir()
            .context("cannot find local data dir")?
            .join("knowledge-base");
        std::fs::create_dir_all(&data_dir)?;
        let db_path = data_dir.join("knowledge.db");
        let conn = Connection::open(&db_path)
            .with_context(|| format!("failed to open database at {}", db_path.display()))?;
        let db = Self { conn };
        db.init()?;
        Ok(db)
    }

    fn init(&self) -> Result<()> {
        self.conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS entries (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 prompt TEXT NOT NULL,
                 context TEXT NOT NULL DEFAULT '[]',
                 created_at TEXT NOT NULL DEFAULT (datetime('now')),
                 updated_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE TABLE IF NOT EXISTS reviews (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
                 agent_output TEXT NOT NULL,
                 token_usage TEXT,
                 duration_ms INTEGER,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );",
        )?;
        Ok(())
    }

    pub fn insert_entry(&self, prompt: &str, context: &[ContextItem]) -> Result<i64> {
        let ctx_json = serde_json::to_string(context)?;
        self.conn.execute(
            "INSERT INTO entries (prompt, context) VALUES (?1, ?2)",
            params![prompt, ctx_json],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_entries(&self, filter: Option<&str>) -> Result<Vec<Entry>> {
        let mut stmt = match filter {
            Some(q) if !q.is_empty() => {
                let pattern = format!("%{}%", q);
                let mut s = self.conn.prepare(
                    "SELECT id, prompt, context, created_at, updated_at FROM entries WHERE prompt LIKE ?1 ORDER BY created_at DESC"
                )?;
                let rows = s.query_map(params![pattern], Self::row_to_entry)?;
                return Ok(rows.filter_map(|r| r.ok()).collect());
            }
            _ => self.conn.prepare(
                "SELECT id, prompt, context, created_at, updated_at FROM entries ORDER BY created_at DESC"
            )?,
        };
        let rows = stmt.query_map([], Self::row_to_entry)?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn get_entry(&self, id: i64) -> Result<Option<Entry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, prompt, context, created_at, updated_at FROM entries WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], Self::row_to_entry)?;
        Ok(rows.next().and_then(|r| r.ok()))
    }

    pub fn delete_entry(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM entries WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn update_entry(&self, id: i64, prompt: &str, context: &[ContextItem]) -> Result<()> {
        let ctx_json = serde_json::to_string(context)?;
        self.conn.execute(
            "UPDATE entries SET prompt = ?1, context = ?2, updated_at = datetime('now') WHERE id = ?3",
            params![prompt, ctx_json, id],
        )?;
        Ok(())
    }

    pub fn insert_review(
        &self,
        entry_id: i64,
        agent_output: &str,
        token_usage: Option<&TokenUsage>,
        duration_ms: Option<i64>,
    ) -> Result<i64> {
        let usage_json = token_usage
            .map(|u| serde_json::to_string(u).unwrap_or_default());
        self.conn.execute(
            "INSERT INTO reviews (entry_id, agent_output, token_usage, duration_ms) VALUES (?1, ?2, ?3, ?4)",
            params![entry_id, agent_output, usage_json, duration_ms],
        )?;
        self.conn.execute(
            "UPDATE entries SET updated_at = datetime('now') WHERE id = ?1",
            params![entry_id],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_reviews(&self, entry_id: i64) -> Result<Vec<Review>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, entry_id, agent_output, token_usage, duration_ms, created_at FROM reviews WHERE entry_id = ?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![entry_id], Self::row_to_review)?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    #[allow(dead_code)]
    pub fn get_review(&self, id: i64) -> Result<Option<Review>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, entry_id, agent_output, token_usage, duration_ms, created_at FROM reviews WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], Self::row_to_review)?;
        Ok(rows.next().and_then(|r| r.ok()))
    }

    pub fn delete_review(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM reviews WHERE id = ?1", params![id])?;
        Ok(())
    }

    #[allow(dead_code)]
    pub fn latest_review(&self, entry_id: i64) -> Result<Option<Review>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, entry_id, agent_output, token_usage, duration_ms, created_at FROM reviews WHERE entry_id = ?1 ORDER BY created_at DESC LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![entry_id], Self::row_to_review)?;
        Ok(rows.next().and_then(|r| r.ok()))
    }

    fn row_to_entry(row: &rusqlite::Row) -> rusqlite::Result<Entry> {
        let ctx_str: String = row.get(2)?;
        let context: Vec<ContextItem> =
            serde_json::from_str(&ctx_str).unwrap_or_default();
        Ok(Entry {
            id: row.get(0)?,
            prompt: row.get(1)?,
            context,
            created_at: row.get(3)?,
            updated_at: row.get(4)?,
        })
    }

    fn row_to_review(row: &rusqlite::Row) -> rusqlite::Result<Review> {
        let usage_str: Option<String> = row.get(3)?;
        let token_usage = usage_str
            .and_then(|s| serde_json::from_str(&s).ok());
        Ok(Review {
            id: row.get(0)?,
            entry_id: row.get(1)?,
            agent_output: row.get(2)?,
            token_usage,
            duration_ms: row.get(4)?,
            created_at: row.get(5)?,
        })
    }
}
