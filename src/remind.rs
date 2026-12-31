use std::fs;
use std::path::{Path, PathBuf};

use serde_json_lite::{from_json, to_json};

const EVERY: u32 = 4;

pub fn tick(root: &Path) -> Result<String, String> {
    let mut state = load(root)?;
    state.ticks = state.ticks.saturating_add(1);
    save(root, &state)?;
    Ok(message(&state))
}

pub fn status(root: &Path) -> Result<String, String> {
    Ok(message(&load(root)?))
}

pub fn reset(root: &Path) -> Result<String, String> {
    let state = State { ticks: 0, every: EVERY };
    save(root, &state)?;
    Ok("Счётчик сверки сброшен. База только что открыта.".to_string())
}

fn message(state: &State) -> String {
    if state.ticks >= state.every {
        format!(
            "Запросов с прошлой сверки: {}. Пора снова открыть wiki: wiki map, затем поиск или чтение нужной страницы. После сверки вызови wiki remind --reset.",
            state.ticks
        )
    } else {
        format!(
            "Запросов с прошлой сверки: {} из {}.",
            state.ticks, state.every
        )
    }
}

fn path(root: &Path) -> PathBuf {
    root.join(".wiki/remind.json")
}

fn load(root: &Path) -> Result<State, String> {
    let file = path(root);
    if !file.is_file() {
        return Ok(State {
            ticks: 0,
            every: EVERY,
        });
    }
    let text = fs::read_to_string(&file).map_err(|err| err.to_string())?;
    from_json(&text)
}

fn save(root: &Path, state: &State) -> Result<(), String> {
    let file = path(root);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    fs::write(file, to_json(state)?).map_err(|err| err.to_string())
}

struct State {
    ticks: u32,
    every: u32,
}

mod serde_json_lite {
    use super::State;

    pub fn from_json(text: &str) -> Result<State, String> {
        let ticks = number_field(text, "ticks").unwrap_or(0);
        let every = number_field(text, "every").unwrap_or(super::EVERY);
        Ok(State { ticks, every })
    }

    pub fn to_json(state: &State) -> Result<String, String> {
        Ok(format!(
            "{{\n  \"ticks\": {},\n  \"every\": {}\n}}\n",
            state.ticks, state.every
        ))
    }

    fn number_field(text: &str, key: &str) -> Option<u32> {
        let needle = format!("\"{key}\"");
        let start = text.find(&needle)?;
        let rest = text[start + needle.len()..].trim_start();
        let rest = rest.strip_prefix(':')?.trim_start();
        let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
        digits.parse().ok()
    }
}
