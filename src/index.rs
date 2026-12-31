use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::{params, Connection};

use crate::store;

pub struct IndexHit {
    pub path: String,
    pub section: String,
    pub snippet: String,
    pub score: f64,
}

pub fn db_path(root: &Path) -> PathBuf {
    root.join(".wiki/fts.sqlite")
}

pub fn rebuild(root: &Path) -> Result<(), String> {
    let db = db_path(root);
    if let Some(parent) = db.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    if db.exists() {
        fs::remove_file(&db).map_err(|err| err.to_string())?;
    }
    let conn = Connection::open(&db).map_err(|err| err.to_string())?;
    conn.execute_batch(
        "
        CREATE VIRTUAL TABLE docs USING fts5(
            path UNINDEXED,
            section UNINDEXED,
            title,
            desc,
            body,
            tokenize = 'unicode61'
        );
        ",
    )
    .map_err(|err| err.to_string())?;

    for path in store::markdown_files(root)? {
        let page = store::read_page(&path)?;
        let rel = rel(root, &path);
        insert(
            &conn,
            &rel,
            &section_of(&rel),
            page.title.as_deref().unwrap_or(""),
            page.desc.as_deref().unwrap_or(""),
            &page.body,
        )?;
    }

    let sessions = sessions_dir(root);
    if sessions.is_dir() {
        for path in session_files(&sessions)? {
            let text = fs::read_to_string(&path).map_err(|err| err.to_string())?;
            let name = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("session");
            insert(
                &conn,
                &format!("sessions/{name}"),
                "sessions",
                name,
                "Сохранённая сессия агента.",
                &text,
            )?;
        }
    }
    Ok(())
}

pub fn ensure(root: &Path) -> Result<(), String> {
    let db = db_path(root);
    if !db.is_file() || is_stale(root, &db)? {
        rebuild(root)?;
    }
    Ok(())
}

pub fn search(
    root: &Path,
    query: &str,
    limit: usize,
    section: Option<&str>,
) -> Result<Vec<IndexHit>, String> {
    ensure(root)?;
    let match_query = fts_query(query)?;
    let conn = Connection::open(db_path(root)).map_err(|err| err.to_string())?;
    let mut sql = String::from(
        "SELECT path, section, snippet(docs, 4, '', '', '…', 16), bm25(docs)
         FROM docs
         WHERE docs MATCH ?1",
    );
    match section {
        Some(_) => sql.push_str(" AND section = ?2 ORDER BY bm25(docs) LIMIT ?3"),
        None => sql.push_str(" AND section != 'sessions' ORDER BY bm25(docs) LIMIT ?2"),
    }
    let mut stmt = conn.prepare(&sql).map_err(|err| err.to_string())?;
    let mut hits = Vec::new();
    if let Some(section) = section {
        let rows = stmt
            .query_map(params![match_query, section, limit as i64], read_hit)
            .map_err(|err| err.to_string())?;
        for row in rows {
            hits.push(row.map_err(|err| err.to_string())?);
        }
    } else {
        let rows = stmt
            .query_map(params![match_query, limit as i64], read_hit)
            .map_err(|err| err.to_string())?;
        for row in rows {
            hits.push(row.map_err(|err| err.to_string())?);
        }
    }
    Ok(hits)
}

pub fn sessions_dir(root: &Path) -> PathBuf {
    root.join(".wiki/sessions")
}

fn insert(
    conn: &Connection,
    path: &str,
    section: &str,
    title: &str,
    desc: &str,
    body: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO docs(path, section, title, desc, body) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![path, section, title, desc, body],
    )
    .map_err(|err| err.to_string())?;
    Ok(())
}

fn read_hit(row: &rusqlite::Row<'_>) -> rusqlite::Result<IndexHit> {
    let rank: f64 = row.get(3)?;
    Ok(IndexHit {
        path: row.get(0)?,
        section: row.get(1)?,
        snippet: row.get(2)?,
        score: -rank,
    })
}

fn fts_query(query: &str) -> Result<String, String> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(sanitize_term)
        .filter(|term| !term.is_empty())
        .map(|term| format!("\"{term}\"*"))
        .collect();
    if terms.is_empty() {
        return Err("Search query is empty.".to_string());
    }
    Ok(terms.join(" AND "))
}

fn sanitize_term(term: &str) -> String {
    term.chars()
        .filter(|ch| ch.is_alphanumeric() || *ch == '_' || *ch == '-')
        .collect::<String>()
        .to_lowercase()
}

fn is_stale(root: &Path, db: &Path) -> Result<bool, String> {
    let db_time = fs::metadata(db)
        .and_then(|meta| meta.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    for path in store::markdown_files(root)? {
        if modified(&path)? > db_time {
            return Ok(true);
        }
    }
    let sessions = sessions_dir(root);
    if sessions.is_dir() {
        for path in session_files(&sessions)? {
            if modified(&path)? > db_time {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn session_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        let path = entry.path();
        let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
        if path.is_file() && (ext == "md" || ext == "txt") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn modified(path: &Path) -> Result<SystemTime, String> {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .map_err(|err| err.to_string())
}

fn section_of(rel_path: &str) -> String {
    rel_path
        .split('/')
        .next()
        .filter(|part| !part.is_empty() && *part != rel_path)
        .unwrap_or("root")
        .trim_end_matches(".md")
        .to_string()
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
