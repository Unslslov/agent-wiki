use std::fs;
use std::path::{Path, PathBuf};

use crate::frontmatter::{self, Page};

pub fn find_root(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return canonical_wiki(path);
    }
    let cwd = std::env::current_dir().map_err(|err| err.to_string())?;
    let mut cursor = cwd.as_path();
    loop {
        if is_wiki_root(cursor) {
            return Ok(cursor.to_path_buf());
        }
        let nested = cursor.join("wiki");
        if is_wiki_root(&nested) {
            return Ok(nested);
        }
        match cursor.parent() {
            Some(parent) => cursor = parent,
            None => break,
        }
    }
    Err("Wiki root not found. Run wiki init or pass --path.".to_string())
}

pub fn init_root(explicit: Option<&Path>, title: Option<&str>) -> Result<PathBuf, String> {
    let root = match explicit {
        Some(path) => path.to_path_buf(),
        None => std::env::current_dir()
            .map_err(|err| err.to_string())?
            .join("wiki"),
    };
    fs::create_dir_all(root.join(".wiki")).map_err(|err| err.to_string())?;
    let settings = root.join(".wiki/settings.json");
    if !settings.exists() {
        fs::write(
            &settings,
            "{\n  \"naming\": {\n    \"validate\": []\n  }\n}\n",
        )
        .map_err(|err| err.to_string())?;
    }
    let index = root.join("_index.md");
    if !index.exists() {
        let display = title.unwrap_or("База знаний");
        let now = now_stamp();
        let page = Page {
            name: Some(root_name(&root)),
            title: Some(display.to_string()),
            desc: Some("...".to_string()),
            created: Some(now.clone()),
            updated: Some(now),
            body: format!("# {display}\n\n***\n"),
            had_frontmatter: true,
            ..Page::default()
        };
        fs::write(&index, frontmatter::render(&page)).map_err(|err| err.to_string())?;
    }
    Ok(root)
}

pub fn is_wiki_root(path: &Path) -> bool {
    path.join("_index.md").is_file()
        && (path.join(".wiki/settings.json").is_file() || path.join("_index.md").is_file())
}

pub fn canonical_wiki(path: &Path) -> Result<PathBuf, String> {
    if is_wiki_root(path) {
        return Ok(path.to_path_buf());
    }
    let nested = path.join("wiki");
    if is_wiki_root(&nested) {
        return Ok(nested);
    }
    Err(format!("Not a wiki root: {}", path.display()))
}

pub fn root_name(root: &Path) -> String {
    root.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("wiki")
        .to_string()
}

pub fn now_stamp() -> String {
    let now = time::OffsetDateTime::now_utc();
    now.format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
        .replace("+00:00", "Z")
}

pub fn rel_name(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let text = rel.to_string_lossy().replace('\\', "/");
    if text == "_index.md" {
        return root_name(root);
    }
    if let Some(stripped) = text.strip_suffix("/_index.md") {
        return stripped.to_string();
    }
    text.strip_suffix(".md").unwrap_or(&text).to_string()
}

pub fn markdown_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    files.sort();
    Ok(files)
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|err| err.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|err| err.to_string())?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, files)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
            files.push(path);
        }
    }
    let _ = root;
    Ok(())
}

pub fn read_page(path: &Path) -> Result<Page, String> {
    let text = fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(frontmatter::parse(&text))
}
