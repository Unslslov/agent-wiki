use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::frontmatter::{self, Page};
use crate::store;

pub fn update(root: &Path, check: bool) -> Result<bool, String> {
    let planned = plan(root)?;
    if planned.is_empty() {
        println!("Nothing to update.");
        return Ok(false);
    }
    if check {
        for path in planned.keys() {
            println!("Would update: {}", rel(root, path));
        }
        println!("{} files would change.", planned.len());
        return Ok(true);
    }
    for (path, text) in &planned {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        fs::write(path, text).map_err(|err| err.to_string())?;
    }
    println!("Updated {} files.", planned.len());
    Ok(true)
}

pub fn plan(root: &Path) -> Result<BTreeMap<PathBuf, String>, String> {
    let mut files = store::markdown_files(root)?;
    for dir in wiki_dirs(root)? {
        let index = dir.join("_index.md");
        if !index.exists() && dir_has_content(&dir)? {
            files.push(index);
        }
    }
    files.sort();
    files.dedup();

    let mut pages = BTreeMap::new();
    for path in &files {
        if path.exists() {
            pages.insert(path.clone(), store::read_page(path)?);
        } else {
            pages.insert(path.clone(), Page::default());
        }
    }

    let now = store::now_stamp();
    for path in &files {
        let mut page = pages.get(path).cloned().unwrap_or_default();
        let name = page_name(root, path);
        adopt(&mut page, &name, is_index(path), &now);
        pages.insert(path.clone(), page);
    }

    let mut planned = BTreeMap::new();
    for path in &files {
        let mut page = pages.get(path).cloned().unwrap_or_default();
        if is_index(path) {
            page.body = rebuild_index(root, path, &page, &pages)?;
        }
        let rendered = frontmatter::render(&page);
        let before = fs::read_to_string(path).unwrap_or_default();
        if rendered != before {
            page.updated = Some(now.clone());
            if page.created.is_none() {
                page.created = Some(now.clone());
            }
            if is_index(path) {
                page.body = rebuild_index(root, path, &page, &pages)?;
            }
            planned.insert(path.clone(), frontmatter::render(&page));
        }
    }
    Ok(planned)
}

fn adopt(page: &mut Page, name: &str, is_index: bool, now: &str) {
    if !page.had_frontmatter {
        if let Some(existing) = frontmatter::heading(&page.body) {
            if existing != name && existing != "index" {
                page.title = Some(existing);
            }
        }
        page.created = Some(now.to_string());
        page.had_frontmatter = true;
    }
    page.name = Some(name.to_string());
    if page.created.is_none() {
        page.created = Some(now.to_string());
    }
    if page.desc.is_none() {
        page.desc = Some("...".to_string());
    }
    let heading = page
        .title
        .clone()
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| name.to_string());
    if is_index {
        let (_, content) = split_index(&page.body);
        let mut body = format!("# {heading}\n\n***\n");
        if !content.trim().is_empty() {
            body.push('\n');
            body.push_str(content.trim_start_matches('\n'));
            if !body.ends_with('\n') {
                body.push('\n');
            }
        }
        page.body = body;
    } else {
        page.body = frontmatter::set_heading(&page.body, &heading);
    }
}

fn rebuild_index(
    root: &Path,
    path: &Path,
    page: &Page,
    pages: &BTreeMap<PathBuf, Page>,
) -> Result<String, String> {
    let dir = path.parent().unwrap_or(root);
    let heading = page
        .title
        .clone()
        .filter(|title| !title.is_empty())
        .or_else(|| page.name.clone())
        .unwrap_or_else(|| page_name(root, path));
    let (_, content) = split_index(&page.body);
    let mut children = Vec::new();
    if dir.exists() {
        for entry in fs::read_dir(dir).map_err(|err| err.to_string())? {
            let entry = entry.map_err(|err| err.to_string())?;
            let child = entry.path();
            let file_name = entry.file_name();
            let file_name = file_name.to_string_lossy();
            if file_name.starts_with('.') || file_name == "_index.md" {
                continue;
            }
            if child.is_dir()
                && (child.join("_index.md").is_file()
                    || pages.contains_key(&child.join("_index.md")))
            {
                children.push(Child::Folder(child));
            } else if child.extension().and_then(|ext| ext.to_str()) == Some("md") {
                children.push(Child::Page(child));
            }
        }
    }
    children.sort_by_key(|child| child.label());
    let mut rows = Vec::new();
    for child in children {
        let (target, label, desc) = match child {
            Child::Folder(folder) => {
                let index = folder.join("_index.md");
                let desc = pages
                    .get(&index)
                    .and_then(|page| page.desc.clone())
                    .unwrap_or_else(|| "...".to_string());
                let label = format!(
                    "{}/",
                    folder
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("")
                );
                (
                    format!("{}_index", folder_prefix(root, &folder)),
                    label,
                    desc,
                )
            }
            Child::Page(file) => {
                let desc = pages
                    .get(&file)
                    .and_then(|page| page.desc.clone())
                    .unwrap_or_else(|| "...".to_string());
                let label = file
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or("")
                    .to_string();
                (store::rel_name(root, &file), label, desc)
            }
        };
        rows.push(format!("[[{target}|{label}]]: {desc}"));
    }
    let mut body = format!("# {heading}\n");
    if path != root.join("_index.md") {
        body.push_str("\n[[_index|..]]\n");
    }
    body.push('\n');
    for row in rows {
        body.push_str(&row);
        body.push_str("\n\n");
    }
    body.push_str("***\n");
    if !content.trim().is_empty() {
        body.push('\n');
        body.push_str(content.trim_start_matches('\n'));
        if !body.ends_with('\n') {
            body.push('\n');
        }
    }
    Ok(body)
}

fn wiki_dirs(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut dirs = vec![root.to_path_buf()];
    let mut i = 0;
    while i < dirs.len() {
        let dir = dirs[i].clone();
        i += 1;
        if !dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&dir).map_err(|err| err.to_string())? {
            let entry = entry.map_err(|err| err.to_string())?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if entry.path().is_dir() {
                dirs.push(entry.path());
            }
        }
    }
    Ok(dirs)
}

fn dir_has_content(dir: &Path) -> Result<bool, String> {
    if !dir.is_dir() {
        return Ok(false);
    }
    for entry in fs::read_dir(dir).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() || path.extension().and_then(|ext| ext.to_str()) == Some("md") {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn split_index(body: &str) -> (String, String) {
    if let Some(pos) = body.find("\n***\n") {
        (body[..pos].to_string(), body[pos + 5..].to_string())
    } else if let Some(stripped) = body.strip_suffix("\n***") {
        (stripped.to_string(), String::new())
    } else if body.trim() == "***" {
        (String::new(), String::new())
    } else {
        (body.to_string(), String::new())
    }
}

fn page_name(root: &Path, path: &Path) -> String {
    if path == root.join("_index.md") {
        if let Ok(page) = store::read_page(path) {
            if let Some(name) = page.name {
                return name;
            }
        }
        return store::root_name(root);
    }
    store::rel_name(root, path)
}

fn folder_prefix(root: &Path, folder: &Path) -> String {
    let rel = folder.strip_prefix(root).unwrap_or(folder);
    let text = rel.to_string_lossy().replace('\\', "/");
    if text.is_empty() {
        String::new()
    } else {
        format!("{text}/")
    }
}

fn is_index(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()) == Some("_index.md")
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

enum Child {
    Folder(PathBuf),
    Page(PathBuf),
}

impl Child {
    fn label(&self) -> String {
        match self {
            Child::Folder(path) | Child::Page(path) => path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string(),
        }
    }
}
