use std::io::{self, Read};
use std::path::Path;

use serde_json::{json, Value};

use crate::query;
use crate::remind;
use crate::store;

pub fn run(root: &Path, host: &str, prompt: Option<&str>) -> Result<String, String> {
    let stdin = read_stdin()?;
    let payload = parse_payload(&stdin);
    let event = detect_event(host, &payload);
    let prompt_text = prompt
        .map(str::to_string)
        .or_else(|| prompt_from_payload(&payload))
        .unwrap_or_default();
    let context = build_context(root, &event, &prompt_text)?;
    Ok(render(host, &event, &payload, &context))
}

fn read_stdin() -> Result<String, String> {
    let mut buf = String::new();
    io::stdin()
        .read_to_string(&mut buf)
        .map_err(|err| err.to_string())?;
    Ok(buf)
}

fn parse_payload(stdin: &str) -> Value {
    let trimmed = stdin.trim();
    if trimmed.is_empty() {
        return json!({});
    }
    serde_json::from_str(trimmed).unwrap_or_else(|_| json!({ "prompt": trimmed }))
}

fn detect_event(host: &str, payload: &Value) -> String {
    if let Some(name) = payload.get("hook_event_name").and_then(Value::as_str) {
        return name.to_string();
    }
    if host == "session-start" {
        return "sessionStart".to_string();
    }
    if payload.get("prompt").is_some() {
        return "prompt".to_string();
    }
    if payload.get("session_id").is_some() || payload.get("composer_mode").is_some() {
        return "sessionStart".to_string();
    }
    "prompt".to_string()
}

fn prompt_from_payload(payload: &Value) -> Option<String> {
    payload
        .get("prompt")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn build_context(root: &Path, event: &str, prompt: &str) -> Result<String, String> {
    let session_start = matches!(event, "sessionStart" | "SessionStart");
    let mut remind_text = remind::status(root)?;
    if !session_start {
        remind_text = remind::tick(root)?;
    }

    let mut out = String::new();
    out.push_str("База знаний этого репозитория — единственный канон. ");
    out.push_str("Читать можно всегда. Писать можно только после явного согласия владельца.\n");
    out.push_str("Маршрут: wiki map, затем wiki search или wiki read, затем wiki related.\n");
    out.push_str("В контекст кладут только нужные страницы.\n\n");
    out.push_str(&remind_text);
    out.push('\n');

    if remind_text.contains("Пора снова открыть wiki") {
        let _ = remind::reset(root)?;
        out.push_str("Хук уже открыл карту и поиск по текущему запросу.\n");
    }

    out.push_str("\nКарта:\n");
    out.push_str(&query::map(root)?);

    let query_text = search_query(prompt);
    if !query_text.is_empty() {
        out.push_str("\nСтраницы по текущему запросу:\n");
        match query::search(root, &query_text, 5, None) {
            Ok(hits) if hits.is_empty() => {
                out.push_str("Совпадений нет. Если нужной страницы нет, скажи об этом и не выдумывай навык.\n");
            }
            Ok(hits) => {
                for hit in hits {
                    let name = hit.path.strip_suffix(".md").unwrap_or(&hit.path);
                    out.push_str(&format!("- {name} [{}]: {}\n", hit.section, hit.snippet));
                    if !hit.related.is_empty() {
                        out.push_str(&format!("  related: {}\n", hit.related.join(", ")));
                    }
                }
                out.push_str("Открой нужную страницу целиком: wiki read NAME.\n");
            }
            Err(_) => {
                out.push_str("Поиск по запросу не собрался. Открой wiki map и wiki search сам.\n");
            }
        }
    } else if session_start {
        out.push_str("\nПеред задачей открой rules/access и rules/workflow, если ещё не читал их в этой сессии.\n");
    }

    Ok(out)
}

fn search_query(prompt: &str) -> String {
    let mut terms = Vec::new();
    for raw in prompt.split(|ch: char| !ch.is_alphanumeric() && ch != '-' && ch != '_') {
        let term = raw.trim().to_lowercase();
        if term.chars().count() < 3 {
            continue;
        }
        if STOPWORDS.contains(&term.as_str()) {
            continue;
        }
        if !terms.iter().any(|seen| seen == &term) {
            terms.push(term);
        }
        if terms.len() == 6 {
            break;
        }
    }
    terms.join(" ")
}

fn render(host: &str, event: &str, payload: &Value, context: &str) -> String {
    let host = if host == "auto" {
        detect_host(payload)
    } else {
        host
    };
    match host {
        "cursor" => {
            if event == "beforeSubmitPrompt" {
                json!({ "continue": true }).to_string()
            } else {
                json!({ "additional_context": context }).to_string()
            }
        }
        "claude" | "codex" => {
            let event_name = if event == "sessionStart" || event == "SessionStart" {
                "SessionStart"
            } else {
                "UserPromptSubmit"
            };
            json!({
                "hookSpecificOutput": {
                    "hookEventName": event_name,
                    "additionalContext": context
                }
            })
            .to_string()
        }
        _ => context.to_string(),
    }
}

fn detect_host(payload: &Value) -> &'static str {
    if payload.get("cursor_version").is_some() || payload.get("composer_mode").is_some() {
        return "cursor";
    }
    if let Some(name) = payload.get("hook_event_name").and_then(Value::as_str) {
        if matches!(name, "sessionStart" | "beforeSubmitPrompt") {
            return "cursor";
        }
        if matches!(name, "SessionStart" | "UserPromptSubmit") {
            return "claude";
        }
    }
    if payload.get("session_id").is_some() && payload.get("prompt").is_none() {
        return "cursor";
    }
    "plain"
}

const STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "this", "that", "from", "what", "when", "how", "you", "your",
    "как", "что", "это", "для", "или", "при", "без", "над", "под", "про", "надо", "нужно",
    "сделай", "сделать", "пожалуйста", "агент", "вики", "wiki",
];

pub fn find_root(explicit: Option<&Path>) -> Result<std::path::PathBuf, String> {
    store::find_root(explicit)
}
