use std::fs;
use std::path::Path;

use crate::frontmatter::{self, Page};
use crate::index;
use crate::store;

pub struct Recipe<'a> {
    pub slug: &'a str,
    pub title: &'a str,
    pub desc: &'a str,
    pub task: &'a str,
    pub did: &'a str,
    pub why: &'a str,
    pub avoid: &'a str,
    pub related: &'a [String],
    pub force: bool,
}

pub fn write(root: &Path, recipe: Recipe<'_>) -> Result<String, String> {
    let slug = sanitize_slug(recipe.slug)?;
    if recipe.title.trim().is_empty() || recipe.desc.trim().is_empty() {
        return Err("Recipe needs --title and --desc.".to_string());
    }
    if !recipe.desc.trim().ends_with('.') {
        return Err("Description must end with a period.".to_string());
    }
    let dir = root.join("examples");
    fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let path = dir.join(format!("{slug}.md"));
    if path.exists() && !recipe.force {
        return Err(format!(
            "Example already exists: examples/{slug}. Pass --force to replace it."
        ));
    }
    let now = store::now_stamp();
    let mut related = String::new();
    if recipe.related.is_empty() {
        related.push_str("- навык: `skills/...`\n- проект: `projects/...`\n");
    } else {
        for item in recipe.related {
            related.push_str(&format!("- `{item}`\n"));
        }
    }
    let body = format!(
        "# {}\n\n## Задача\n\n{}\n\n## Что сделали\n\n{}\n\n## Почему это удачный пример\n\n{}\n\n## Что не повторять\n\n{}\n\n## Связанные страницы\n\n{}",
        recipe.title.trim(),
        empty_as(recipe.task, "Что нужно было получить."),
        empty_as(recipe.did, "Короткий ход работы."),
        empty_as(recipe.why, "Что стоит повторять."),
        empty_as(recipe.avoid, "Слабые места, даже если итог приняли."),
        related
    );
    let page = Page {
        name: Some(format!("examples/{slug}")),
        title: Some(recipe.title.trim().to_string()),
        desc: Some(recipe.desc.trim().to_string()),
        tags: vec!["examples".to_string(), "recipe".to_string()],
        created: Some(now.clone()),
        updated: Some(now),
        body,
        had_frontmatter: true,
        ..Page::default()
    };
    fs::write(&path, frontmatter::render(&page)).map_err(|err| err.to_string())?;
    index::rebuild(root)?;
    Ok(format!("examples/{slug}"))
}

fn sanitize_slug(slug: &str) -> Result<String, String> {
    let cleaned: String = slug
        .trim()
        .trim_start_matches("examples/")
        .trim_end_matches(".md")
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('-').to_string();
    if cleaned.is_empty() || cleaned == "template" {
        return Err("Recipe slug is empty or reserved.".to_string());
    }
    Ok(cleaned)
}

fn empty_as<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    if value.trim().is_empty() {
        fallback
    } else {
        value.trim()
    }
}
