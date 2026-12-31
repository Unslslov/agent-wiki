use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use regex::Regex;
use time::macros::format_description;
use time::Date;

pub fn review(
    root: &Path,
    today: Option<&str>,
    warn_days: i64,
    archive_days: i64,
) -> Result<(), String> {
    let today = match today {
        Some(value) => parse_date(value)?,
        None => time::OffsetDateTime::now_utc().date(),
    };
    let skills = skill_names(root)?;
    if skills.is_empty() {
        println!("Активных навыков нет. Шаблон skills/template в ревью не входит.");
        return Ok(());
    }
    let usage = last_usage(root)?;
    println!(
        "Проверка на {}. Команда ничего не меняет.",
        today
            .format(format_description!("[year]-[month]-[day]"))
            .map_err(|err| err.to_string())?
    );
    println!();
    for skill in skills {
        match usage.get(&skill) {
            None => println!("{skill}: вызовов нет. Кандидат в архив после согласия владельца."),
            Some((day, task)) => {
                let age = (today - *day).whole_days();
                let status = if age >= archive_days {
                    "кандидат в архив"
                } else if age >= warn_days {
                    "проверить"
                } else {
                    "активен"
                };
                let task_text = if task.is_empty() {
                    "задача не указана"
                } else {
                    task
                };
                println!(
                    "{skill}: последний вызов {} ({age} дн.), {status}. Задача: {task_text}.",
                    day.format(format_description!("[year]-[month]-[day]"))
                        .map_err(|err| err.to_string())?
                );
            }
        }
    }
    Ok(())
}

fn skill_names(root: &Path) -> Result<Vec<String>, String> {
    let dir = root.join("skills");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string();
        if stem == "_index" || stem == "template" {
            continue;
        }
        names.push(stem);
    }
    names.sort();
    Ok(names)
}

fn last_usage(root: &Path) -> Result<BTreeMap<String, (Date, String)>, String> {
    let path = root.join("logs/usage.md");
    let mut found = BTreeMap::new();
    if !path.is_file() {
        return Ok(found);
    }
    let text = fs::read_to_string(&path).map_err(|err| err.to_string())?;
    let row = Regex::new(r"^\|\s*(\d{4}-\d{2}-\d{2})\s*\|\s*([^|]+?)\s*\|\s*([^|]*?)\s*\|$")
        .map_err(|err| err.to_string())?;
    for line in text.lines() {
        let Some(caps) = row.captures(line.trim()) else {
            continue;
        };
        let day = parse_date(&caps[1])?;
        let skill = normalize_skill(&caps[2]);
        let task = caps[3].trim().to_string();
        match found.get(&skill) {
            Some((previous, _)) if *previous > day => {}
            _ => {
                found.insert(skill, (day, task));
            }
        }
    }
    Ok(found)
}

fn normalize_skill(value: &str) -> String {
    value
        .trim()
        .trim_matches('`')
        .trim_start_matches("skills/")
        .trim_end_matches(".md")
        .to_string()
}

fn parse_date(value: &str) -> Result<Date, String> {
    Date::parse(value, format_description!("[year]-[month]-[day]"))
        .map_err(|err| format!("Invalid date {value}: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_skill_names() {
        assert_eq!(
            normalize_skill("`skills/video-editing.md`"),
            "video-editing"
        );
    }
}
