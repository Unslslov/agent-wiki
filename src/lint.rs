use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::frontmatter;
use crate::query;
use crate::store;
use crate::update;

pub fn lint(root: &Path) -> Result<Vec<String>, String> {
    let mut issues = Vec::new();
    let files = store::markdown_files(root)?;
    let mut incoming_from_pages: BTreeSet<String> = BTreeSet::new();

    for path in &files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let page = store::read_page(path)?;
        if !page.had_frontmatter {
            issues.push(format!(
                "{rel}: Bare page (no frontmatter); update will adopt it"
            ));
            continue;
        }
        let expected = store::rel_name(root, path);
        if page.name.as_deref() != Some(expected.as_str()) && path != &root.join("_index.md") {
            issues.push(format!(
                "{rel}: name is {:?}, expected {expected}",
                page.name.as_deref().unwrap_or("")
            ));
        }
        match page.desc.as_deref() {
            None | Some("") => issues.push(format!("{rel}: Needs desc")),
            Some("...") => {}
            Some(desc) if !desc.ends_with('.') => {
                issues.push(format!("{rel}: Description must end with a period"));
            }
            Some(_) => {}
        }
        if path.file_name().and_then(|name| name.to_str()) == Some("_index.md")
            && !page.body.contains("***")
        {
            issues.push(format!("{rel}: Index is missing the *** delimiter"));
        }
        if let Some(heading) = frontmatter::heading(&page.body) {
            let expected_heading = page
                .title
                .clone()
                .filter(|title| !title.is_empty())
                .unwrap_or(expected);
            if path != &root.join("_index.md") && heading != expected_heading {
                issues.push(format!(
                    "{rel}: Heading is {heading:?}, expected {expected_heading:?}"
                ));
            }
        }
        if rel.starts_with("projects/")
            && path.file_name().and_then(|name| name.to_str()) != Some("_index.md")
        {
            for heading in [
                "## Референсы",
                "## Открытые баги",
                "## Решения",
                "## Журнал",
            ] {
                if !page.body.contains(heading) {
                    issues.push(format!("{rel}: Needs section {heading}"));
                }
            }
        }

        let text = fs::read_to_string(path).map_err(|err| err.to_string())?;
        let template = is_template(path);
        if !template {
            for target in query::page_links(&text)? {
                if is_placeholder(&target) {
                    continue;
                }
                if !query::page_exists(root, &target) {
                    issues.push(format!("{rel}: Broken link {target}"));
                } else if !query::is_index_page(root, path) {
                    incoming_from_pages.insert(target);
                }
            }
        }

        if needs_sources(&rel, path) && page.sources.is_empty() {
            issues.push(format!("{rel}: Empty sources"));
        }
    }

    for path in &files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        if !needs_orphan_check(&rel, path) {
            continue;
        }
        let name = store::rel_name(root, path);
        if !incoming_from_pages.contains(&name) {
            issues.push(format!("{rel}: Orphan page"));
        }
    }

    let planned = update::plan(root)?;
    for path in planned.keys() {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        issues.push(format!("{rel}: Requires update"));
    }
    issues.sort();
    issues.dedup();
    Ok(issues)
}

fn is_template(path: &Path) -> bool {
    path.file_stem().and_then(|name| name.to_str()) == Some("template")
}

fn is_placeholder(target: &str) -> bool {
    target.contains("...")
}

fn needs_sources(rel: &str, path: &Path) -> bool {
    if query::is_index_page(path, path) || is_template(path) {
        return false;
    }
    rel.starts_with("skills/") || rel.starts_with("examples/") || rel.starts_with("projects/")
}

fn needs_orphan_check(rel: &str, path: &Path) -> bool {
    needs_sources(rel, path)
}
