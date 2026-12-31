use std::fs;
use std::path::{Path, PathBuf};

use crate::index;

pub fn add(root: &Path, source: &Path, name: Option<&str>) -> Result<String, String> {
    if !source.is_file() {
        return Err(format!("Session file not found: {}", source.display()));
    }
    let ext = source
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext != "md" && ext != "txt" {
        return Err("Session file must be .md or .txt.".to_string());
    }
    let stem = match name {
        Some(value) => sanitize_name(value)?,
        None => sanitize_name(
            source
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("session"),
        )?,
    };
    let dir = index::sessions_dir(root);
    fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let dest = dir.join(format!("{stem}.{ext}"));
    fs::copy(source, &dest).map_err(|err| err.to_string())?;
    index::rebuild(root)?;
    Ok(format!("sessions/{stem}"))
}

pub fn list(root: &Path) -> Result<Vec<String>, String> {
    let dir = index::sessions_dir(root);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            names.push(format!("sessions/{stem}"));
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

pub fn read(root: &Path, name: &str) -> Result<String, String> {
    let path = resolve(root, name)?;
    fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))
}

fn resolve(root: &Path, name: &str) -> Result<PathBuf, String> {
    let stem = name
        .trim()
        .trim_start_matches("sessions/")
        .trim_end_matches(".md")
        .trim_end_matches(".txt");
    let stem = sanitize_name(stem)?;
    let dir = index::sessions_dir(root);
    for ext in ["md", "txt"] {
        let path = dir.join(format!("{stem}.{ext}"));
        if path.is_file() {
            return Ok(path);
        }
    }
    Err(format!("Session not found: {name}"))
}

fn sanitize_name(name: &str) -> Result<String, String> {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('-').to_string();
    if cleaned.is_empty() {
        return Err("Session name is empty.".to_string());
    }
    Ok(cleaned)
}
