use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

use crate::frontmatter;
use crate::index;
use crate::store;
use crate::update::split_index;

pub struct Hit {
    pub path: String,
    pub section: String,
    pub snippet: String,
    pub score: f64,
    pub related: Vec<String>,
}

pub struct Related {
    pub page: String,
    pub section: String,
    pub outgoing: Vec<String>,
    pub incoming: Vec<String>,
}

pub fn map(root: &Path) -> Result<String, String> {
    let mut out = String::new();
    write_map(root, root, 0, &mut out)?;
    Ok(out)
}

pub fn read_slice(
    root: &Path,
    name: &str,
    from: Option<usize>,
    lines: Option<usize>,
) -> Result<String, String> {
    let path = resolve(root, name)?;
    let text = fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
    if from.is_none() && lines.is_none() {
        return Ok(text);
    }
    let start = from.unwrap_or(1);
    if start == 0 {
        return Err("Line numbers start at 1.".to_string());
    }
    let collected: Vec<&str> = text.lines().collect();
    if start > collected.len() {
        return Err(format!(
            "Page {name} has {} lines, cannot start at {start}.",
            collected.len()
        ));
    }
    let end = match lines {
        Some(0) => return Err("Line count must be greater than 0.".to_string()),
        Some(count) => (start - 1 + count).min(collected.len()),
        None => collected.len(),
    };
    let mut out = collected[start - 1..end].join("\n");
    if end < collected.len() || text.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

pub fn search(
    root: &Path,
    query: &str,
    limit: usize,
    section: Option<&str>,
) -> Result<Vec<Hit>, String> {
    let section = normalize_section(section)?;
    let graph = link_graph(root)?;
    let found = index::search(root, query, limit, section.as_deref())?;
    let mut hits = Vec::new();
    for item in found {
        let name = item
            .path
            .strip_suffix(".md")
            .unwrap_or(&item.path)
            .to_string();
        hits.push(Hit {
            related: if item.section == "sessions" {
                Vec::new()
            } else {
                related_names(&graph, &name)
            },
            path: item.path,
            section: item.section,
            snippet: item.snippet,
            score: item.score,
        });
    }
    Ok(hits)
}

pub fn related(root: &Path, name: &str) -> Result<Related, String> {
    let path = resolve(root, name)?;
    let page = store::rel_name(root, &path);
    let graph = link_graph(root)?;
    let outgoing = graph.outgoing.get(&page).cloned().unwrap_or_default();
    let incoming = graph.incoming.get(&page).cloned().unwrap_or_default();
    Ok(Related {
        section: section_of(&rel(root, &path)),
        page,
        outgoing,
        incoming,
    })
}

pub fn page_links(text: &str) -> Result<Vec<String>, String> {
    let link_re = Regex::new(r"\[\[([^\]|#]+)(?:#[^\]|]+)?(?:\|[^\]]+)?\]\]")
        .map_err(|err| err.to_string())?;
    let path_re = Regex::new(r"`((?:skills|examples|projects|rules|logs|archive)/[^`]+)`")
        .map_err(|err| err.to_string())?;
    let mut targets = Vec::new();
    for caps in link_re.captures_iter(text) {
        push_target(&mut targets, &caps[1]);
    }
    for caps in path_re.captures_iter(text) {
        push_target(&mut targets, &caps[1]);
    }
    targets.sort();
    targets.dedup();
    Ok(targets)
}

pub fn page_exists(root: &Path, name: &str) -> bool {
    root.join(format!("{name}.md")).is_file() || root.join(name).join("_index.md").is_file()
}

pub fn is_index_page(root: &Path, path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()) == Some("_index.md")
        || path == root.join("_index.md")
}

pub fn match_pages(root: &Path, pattern: &str, lines: bool) -> Result<Vec<String>, String> {
    let regex = Regex::new(pattern).map_err(|err| format!("Invalid regex: {err}"))?;
    let mut hits = Vec::new();
    for path in store::markdown_files(root)? {
        let page = store::read_page(&path)?;
        let rel = rel(root, &path);
        let text = fs::read_to_string(&path).map_err(|err| err.to_string())?;
        if lines {
            for (i, line) in text.lines().enumerate() {
                if regex.is_match(line) {
                    hits.push(format!("{rel}:{}: {line}", i + 1));
                }
            }
        } else if regex.is_match(&page.body) || regex.is_match(&text) {
            hits.push(rel);
        }
    }
    Ok(hits)
}

fn write_map(root: &Path, dir: &Path, depth: usize, out: &mut String) -> Result<(), String> {
    let index = dir.join("_index.md");
    let page = store::read_page(&index)?;
    let (generated, _) = split_index(&page.body);
    for line in generated.lines() {
        let Some(row) = parse_row(line) else {
            continue;
        };
        let indent = "  ".repeat(depth);
        let words = entry_words(root, &row.target)?;
        out.push_str(&format!("{indent}{} ({words}): {}\n", row.label, row.desc));
        if row.label.ends_with('/') {
            let folder = root.join(row.target.trim_end_matches("/_index"));
            write_map(root, &folder, depth + 1, out)?;
        }
    }
    Ok(())
}

fn entry_words(root: &Path, target: &str) -> Result<String, String> {
    if let Some(folder) = target.strip_suffix("/_index") {
        let dir = root.join(folder);
        let own = word_count(&store::read_page(&dir.join("_index.md"))?.body);
        let tree = tree_words(root, &dir)?;
        Ok(format!("{own}/{tree}"))
    } else {
        let path = root.join(format!("{target}.md"));
        Ok(word_count(&store::read_page(&path)?.body).to_string())
    }
}

fn tree_words(root: &Path, dir: &Path) -> Result<usize, String> {
    let mut total = 0;
    for path in store::markdown_files(root)? {
        if path.starts_with(dir) {
            total += word_count(&store::read_page(&path)?.body);
        }
    }
    Ok(total)
}

fn word_count(body: &str) -> usize {
    body.split_whitespace().count()
}

fn normalize_section(section: Option<&str>) -> Result<Option<String>, String> {
    let Some(section) = section else {
        return Ok(None);
    };
    let trimmed = section.trim().trim_matches('/').to_lowercase();
    if trimmed.is_empty() {
        return Err("Section is empty.".to_string());
    }
    Ok(Some(trimmed))
}

pub fn search_all(root: &Path, query: &str, limit: usize) -> Result<Vec<Hit>, String> {
    let mut hits = search(root, query, limit, None)?;
    hits.extend(search(root, query, limit, Some("sessions"))?);
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    hits.truncate(limit);
    Ok(hits)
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

struct LinkGraph {
    outgoing: std::collections::BTreeMap<String, Vec<String>>,
    incoming: std::collections::BTreeMap<String, Vec<String>>,
}

fn link_graph(root: &Path) -> Result<LinkGraph, String> {
    let mut outgoing = std::collections::BTreeMap::new();
    let mut incoming = std::collections::BTreeMap::new();
    for path in store::markdown_files(root)? {
        let from = store::rel_name(root, &path);
        let text = fs::read_to_string(&path).map_err(|err| err.to_string())?;
        let mut targets = page_links(&text)?;
        targets.retain(|target| target != &from && page_exists(root, target));
        for target in &targets {
            incoming
                .entry(target.clone())
                .or_insert_with(Vec::new)
                .push(from.clone());
        }
        outgoing.insert(from, targets);
    }
    for list in incoming.values_mut() {
        list.sort();
        list.dedup();
    }
    Ok(LinkGraph { outgoing, incoming })
}

fn push_target(targets: &mut Vec<String>, raw: &str) {
    let mut name = raw.trim().trim_end_matches(".md").replace('\\', "/");
    if let Some(stripped) = name.strip_suffix("/_index") {
        name = stripped.to_string();
    }
    if name.is_empty() || name == ".." || name == "_index" {
        return;
    }
    targets.push(name);
}

fn related_names(graph: &LinkGraph, page: &str) -> Vec<String> {
    let mut names = graph.outgoing.get(page).cloned().unwrap_or_default();
    if let Some(incoming) = graph.incoming.get(page) {
        names.extend(incoming.iter().cloned());
    }
    names.sort();
    names.dedup();
    names.truncate(8);
    names
}

fn resolve(root: &Path, name: &str) -> Result<PathBuf, String> {
    let trimmed = name.trim().trim_end_matches(".md");
    let candidates = if trimmed.is_empty() || trimmed == "_index" {
        vec![root.join("_index.md")]
    } else {
        vec![
            root.join(format!("{trimmed}.md")),
            root.join(trimmed).join("_index.md"),
        ]
    };
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| format!("Page not found: {name}"))
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

struct Row {
    target: String,
    label: String,
    desc: String,
}

fn parse_row(line: &str) -> Option<Row> {
    let line = line.trim();
    let rest = line.strip_prefix("[[")?;
    let (link, desc) = rest.split_once("]]: ")?;
    let (target, label) = link.split_once('|')?;
    Some(Row {
        target: target.to_string(),
        label: label.to_string(),
        desc: desc.to_string(),
    })
}

#[allow(dead_code)]
fn heading_of(body: &str) -> Option<String> {
    frontmatter::heading(body)
}
