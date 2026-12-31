#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub name: Option<String>,
    pub title: Option<String>,
    pub desc: Option<String>,
    pub tags: Vec<String>,
    pub sources: Vec<String>,
    pub created: Option<String>,
    pub updated: Option<String>,
    pub extra: Vec<(String, String)>,
    pub body: String,
    pub had_frontmatter: bool,
}

pub fn parse(text: &str) -> Page {
    let normalized = text.replace("\r\n", "\n");
    if !normalized.starts_with("---\n") {
        return Page {
            body: normalized,
            ..Page::default()
        };
    }
    let rest = &normalized[4..];
    let Some(end) = rest.find("\n---\n") else {
        return Page {
            body: normalized,
            ..Page::default()
        };
    };
    let raw = &rest[..end];
    let mut body = rest[end + 5..].to_string();
    if let Some(stripped) = body.strip_prefix('\n') {
        body = stripped.to_string();
    }
    let mut page = Page {
        body,
        had_frontmatter: true,
        ..Page::default()
    };
    for line in raw.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "name" => page.name = some_text(value),
            "title" => page.title = some_text(value),
            "desc" => page.desc = some_text(value),
            "tags" => page.tags = parse_list(value),
            "sources" => page.sources = parse_list(value),
            "created" => page.created = some_text(value),
            "updated" => page.updated = some_text(value),
            _ => page.extra.push((key.to_string(), value.to_string())),
        }
    }
    page
}

pub fn render(page: &Page) -> String {
    let mut out = String::from("---\n");
    if let Some(name) = &page.name {
        out.push_str(&format!("name: {name}\n"));
    }
    if let Some(title) = &page.title {
        out.push_str(&format!("title: {}\n", yaml_scalar(title)));
    }
    if let Some(desc) = &page.desc {
        out.push_str(&format!("desc: {}\n", yaml_scalar(desc)));
    }
    out.push_str(&format!("tags: {}\n", render_list(&page.tags)));
    out.push_str(&format!("sources: {}\n", render_list(&page.sources)));
    for (key, value) in &page.extra {
        out.push_str(&format!("{key}: {value}\n"));
    }
    if let Some(created) = &page.created {
        out.push_str(&format!("created: {created}\n"));
    }
    if let Some(updated) = &page.updated {
        out.push_str(&format!("updated: {updated}\n"));
    }
    out.push_str("---\n\n");
    out.push_str(page.body.trim_start_matches('\n'));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

pub fn heading(body: &str) -> Option<String> {
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        return trimmed
            .strip_prefix("# ")
            .map(|text| text.trim().to_string());
    }
    None
}

pub fn set_heading(body: &str, heading: &str) -> String {
    let mut lines: Vec<String> = body.lines().map(|line| line.to_string()).collect();
    let mut index = 0;
    while index < lines.len() && lines[index].trim().is_empty() {
        index += 1;
    }
    if index < lines.len() && lines[index].starts_with("# ") {
        lines[index] = format!("# {heading}");
    } else {
        lines.insert(index, format!("# {heading}"));
        if index + 1 < lines.len() && !lines[index + 1].trim().is_empty() {
            lines.insert(index + 1, String::new());
        }
    }
    let mut text = lines.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn some_text(value: &str) -> Option<String> {
    let parsed = unquote(value);
    if parsed.is_empty() || parsed == "null" {
        None
    } else {
        Some(parsed)
    }
}

fn parse_list(value: &str) -> Vec<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "[]" || trimmed == "null" {
        return Vec::new();
    }
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|text| text.strip_suffix(']'))
        .unwrap_or(trimmed);
    inner
        .split(',')
        .map(|item| unquote(item.trim()))
        .filter(|item| !item.is_empty())
        .collect()
}

fn render_list(items: &[String]) -> String {
    if items.is_empty() {
        "[]".to_string()
    } else {
        format!("[{}]", items.join(", "))
    }
}

fn unquote(value: &str) -> String {
    let trimmed = value.trim();
    if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
    {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn yaml_scalar(value: &str) -> String {
    if value.contains(": ") || value.contains(" #") || value.starts_with(['"', '\'', '[', '{']) {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_existing_page() {
        let page = parse(
            "---\nname: rules/access\ntitle: Доступ\ndesc: Кто может читать.\ntags: [rules, access]\nsources: []\ncreated: 2026-12-26T09:47:55Z\nupdated: 2026-12-26T09:48:07Z\n---\n\n# Доступ\n\nТекст.\n",
        );
        assert_eq!(page.name.as_deref(), Some("rules/access"));
        assert_eq!(page.title.as_deref(), Some("Доступ"));
        assert_eq!(page.tags, vec!["rules", "access"]);
        assert!(page.body.contains("Текст."));
    }

    #[test]
    fn replaces_heading() {
        let body = set_heading("# Старое\n\nТекст.\n", "Новое");
        assert!(body.starts_with("# Новое\n"));
        assert!(body.contains("Текст."));
    }
}
