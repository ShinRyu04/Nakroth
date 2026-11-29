use anyhow::Result;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagSearchHit {
    pub path: String,
    pub snippet: String,
    pub bm25_rank: Option<usize>,
    pub trigram_score: f64,
    pub rrf_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitedDocHit {
    pub file_name: String,
    pub full_path: String,
    pub section_label: String,
    pub snippet: String,
    pub rrf_score: f64,
}

/// Local SQLite FTS5 (BM25 + Trigram RRF) Hybrid Codebase RAG Indexer (Fase 76).
pub struct HybridRagIndex {
    conn: Connection,
}

impl HybridRagIndex {
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_schema(&conn)?;
        Ok(Self { conn })
    }

    pub fn open_file(db_path: &Path) -> Result<Self> {
        let conn = Connection::open(db_path)?;
        Self::init_schema(&conn)?;
        Ok(Self { conn })
    }

    fn init_schema(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS code_fts USING fts5(path, content, tokenize='porter unicode61');
             CREATE TABLE IF NOT EXISTS code_docs (path TEXT PRIMARY KEY, content TEXT NOT NULL);",
        )?;
        Ok(())
    }

    pub fn index_document(&self, path: &str, content: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM code_fts WHERE path = ?1", params![path])?;
        self.conn.execute(
            "INSERT INTO code_fts (path, content) VALUES (?1, ?2)",
            params![path, content],
        )?;
        self.conn.execute(
            "INSERT OR REPLACE INTO code_docs (path, content) VALUES (?1, ?2)",
            params![path, content],
        )?;
        Ok(())
    }

    pub fn index_workspace(&self, root: &Path, max_files: usize) -> Result<usize> {
        let mut stack = vec![root.to_path_buf()];
        let mut count = 0usize;
        while let Some(dir) = stack.pop() {
            if count >= max_files {
                break;
            }
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if p.is_dir() {
                    if !matches!(name.as_str(), ".git" | "target" | "node_modules" | "dist" | "vendor") {
                        stack.push(p);
                    }
                    continue;
                }
                if count >= max_files {
                    break;
                }
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                if !matches!(ext, "rs" | "ts" | "tsx" | "js" | "py" | "md" | "toml" | "sql" | "json") {
                    continue;
                }
                if entry.metadata().map(|m| m.len()).unwrap_or(0) > 160_000 {
                    continue;
                }
                if let Ok(text) = std::fs::read_to_string(&p) {
                    let rel = p.strip_prefix(root).unwrap_or(&p).display().to_string();
                    let _ = self.index_document(&rel, &text);
                    count += 1;
                }
            }
        }
        Ok(count)
    }

    /// Hybrid BM25 + Trigram Reciprocal Rank Fusion search (`k = 60`).
    pub fn search_hybrid(&self, query: &str, limit: usize) -> Result<Vec<RagSearchHit>> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let fts_query: String = q
            .split_whitespace()
            .map(|w| format!("\"{}\"", w.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" OR ");

        let mut bm25_ranks: HashMap<String, (usize, String)> = HashMap::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT path, snippet(code_fts, 1, '[', ']', '...', 18) FROM code_fts WHERE code_fts MATCH ?1 ORDER BY bm25(code_fts) LIMIT 40",
        ) {
            if let Ok(mut rows) = stmt.query(params![fts_query]) {
                let mut rank = 1usize;
                while let Ok(Some(row)) = rows.next() {
                    let p: String = row.get(0).unwrap_or_default();
                    let snip: String = row.get(1).unwrap_or_default();
                    bm25_ranks.insert(p, (rank, snip));
                    rank += 1;
                }
            }
        }

        let q_tris = trigrams(&q.to_ascii_lowercase());
        let mut tri_scored: Vec<(String, f64, String)> = Vec::new();
        let mut doc_stmt = self.conn.prepare("SELECT path, content FROM code_docs")?;
        let mut doc_rows = doc_stmt.query([])?;
        while let Some(row) = doc_rows.next()? {
            let p: String = row.get(0)?;
            let content: String = row.get(1)?;
            let score = trigram_overlap(&q_tris, &content.to_ascii_lowercase());
            if score > 0.05 || bm25_ranks.contains_key(&p) {
                let fallback_snip = content.lines().take(2).collect::<Vec<_>>().join(" ");
                tri_scored.push((p, score, fallback_snip));
            }
        }
        tri_scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        let mut hits = Vec::new();
        for (tri_idx, (path, tri_score, fallback_snip)) in tri_scored.into_iter().enumerate() {
            let bm25_entry = bm25_ranks.get(&path);
            let bm25_rank = bm25_entry.map(|(r, _)| *r);
            let snippet = bm25_entry
                .map(|(_, s)| s.clone())
                .unwrap_or(fallback_snip);
            let mut rrf = 1.0 / (60.0 + (tri_idx + 1) as f64);
            if let Some(r) = bm25_rank {
                rrf += 1.0 / (60.0 + r as f64);
            }
            hits.push(RagSearchHit {
                path,
                snippet,
                bm25_rank,
                trigram_score: tri_score,
                rrf_score: rrf,
            });
        }
        hits.sort_by(|a, b| b.rrf_score.partial_cmp(&a.rrf_score).unwrap_or(std::cmp::Ordering::Equal));
        hits.truncate(limit);
        Ok(hits)
    }

    /// v1.1.4 (#14): Indexes a study/research folder containing PDF, Word (.docx),
    /// Excel (.xlsx), PowerPoint (.pptx), Markdown, FluxDoc, and text files page-by-page
    /// so AI answers include exact file + page/slide/sheet citations.
    pub fn index_study_folder(&self, folder: &Path, max_files: usize) -> Result<(usize, usize)> {
        let mut stack = vec![folder.to_path_buf()];
        let mut files_indexed = 0usize;
        let mut chunks_indexed = 0usize;
        while let Some(dir) = stack.pop() {
            if files_indexed >= max_files {
                break;
            }
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if p.is_dir() {
                    if !matches!(name.as_str(), ".git" | "target" | "node_modules" | "dist") {
                        stack.push(p);
                    }
                    continue;
                }
                if files_indexed >= max_files {
                    break;
                }
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !matches!(ext.as_str(), "pdf" | "docx" | "xlsx" | "pptx" | "md" | "flux" | "txt") {
                    continue;
                }
                if let Ok((_title, sections)) = flux_viewers::study_suite::extract_any_study_document(&p) {
                    let rel = p.strip_prefix(folder).unwrap_or(&p).display().to_string();
                    for (sec_label, body) in sections {
                        if body.trim().is_empty() {
                            continue;
                        }
                        let key = format!("{rel} :: {sec_label}");
                        let _ = self.index_document(&key, &body);
                        chunks_indexed += 1;
                    }
                    files_indexed += 1;
                }
            }
        }
        Ok((files_indexed, chunks_indexed))
    }

    /// Searches indexed study documents and returns hits with exact `[filename · Page/Slide/Sheet]` citations.
    pub fn search_study_folder_cited(&self, query: &str, limit: usize) -> Result<Vec<CitedDocHit>> {
        let raw_hits = self.search_hybrid(query, limit)?;
        let mut out = Vec::with_capacity(raw_hits.len());
        for hit in raw_hits {
            let (file_part, sec_part) = hit
                .path
                .split_once(" :: ")
                .unwrap_or((hit.path.as_str(), "Document"));
            let file_name = Path::new(file_part)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(file_part)
                .to_string();
            out.push(CitedDocHit {
                file_name,
                full_path: file_part.to_string(),
                section_label: sec_part.to_string(),
                snippet: hit.snippet,
                rrf_score: hit.rrf_score,
            });
        }
        Ok(out)
    }
}

/// Formats multi-document RAG hits into a compact citation block ready to prepend to an AI prompt.
pub fn format_cited_rag_context(hits: &[CitedDocHit]) -> String {
    if hits.is_empty() {
        return String::new();
    }
    let mut out = String::from("[Nakroth Study Folder RAG — Cited Excerpts]\n");
    for (idx, h) in hits.iter().enumerate() {
        out.push_str(&format!(
            "{}. [{} · {}]\n   {}\n",
            idx + 1,
            h.file_name,
            h.section_label,
            h.snippet.replace('\n', " ")
        ));
    }
    out
}

fn trigrams(s: &str) -> HashSet<String> {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < 3 {
        return std::iter::once(s.to_string()).collect();
    }
    chars.windows(3).map(|w| w.iter().collect()).collect()
}

fn trigram_overlap(q_tris: &HashSet<String>, doc_lower: &str) -> f64 {
    if q_tris.is_empty() {
        return 0.0;
    }
    let hits = q_tris.iter().filter(|tri| doc_lower.contains(tri.as_str())).count();
    hits as f64 / q_tris.len() as f64
}
