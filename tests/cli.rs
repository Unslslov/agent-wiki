use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_wiki"))
}

fn temp_repo() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("wiki-cli-{stamp}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(dir: &PathBuf, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(bin())
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(2),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

#[test]
fn init_update_read_and_review() {
    let dir = temp_repo();
    let (code, out, err) = run(&dir, &["init", "Проба"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Initialized wiki"));

    fs::write(dir.join("wiki/note.md"), "# Заметка\n\nТекст про монтаж.\n").unwrap();
    let (code, _, err) = run(&dir, &["update"]);
    assert_eq!(code, 0, "{err}");

    let (code, out, err) = run(&dir, &["read", "note"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("name: note"));
    assert!(out.contains("title: Заметка"));
    assert!(out.contains("Текст про монтаж."));

    let (code, out, err) = run(&dir, &["search", "монтаж"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("note.md"));
    assert!(out.contains("[root]"), "{out}");

    let (code, out, err) = run(&dir, &["read", "note", "--from", "11", "--lines", "3"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Заметка"), "{out}");
    assert!(out.contains("Текст про монтаж."), "{out}");
    assert!(!out.contains("name: note"), "{out}");

    let (code, out, err) = run(&dir, &["lint"]);
    assert_eq!(code, 0, "{out}{err}");

    fs::create_dir_all(dir.join("wiki/skills")).unwrap();
    fs::write(
        dir.join("wiki/skills/video-editing.md"),
        "# Монтаж\n\nКак монтировать. Пример: `examples/clip`.\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("wiki/examples")).unwrap();
    fs::write(
        dir.join("wiki/examples/clip.md"),
        "# Клип\n\nУдачный монтаж ролика.\n",
    )
    .unwrap();
    let (code, _, err) = run(&dir, &["update"]);
    assert_eq!(code, 0, "{err}");

    let (code, out, err) = run(&dir, &["search", "монтаж", "--in", "skills"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("skills/video-editing.md"), "{out}");
    assert!(out.contains("[skills]"), "{out}");
    assert!(out.contains("related: examples/clip"), "{out}");
    assert!(!out.contains("note.md"), "{out}");

    let (code, out, err) = run(&dir, &["related", "skills/video-editing"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("outgoing: examples/clip"), "{out}");

    let usage = dir.join("wiki/logs/usage.md");
    fs::create_dir_all(dir.join("wiki/logs")).unwrap();
    fs::write(
        &usage,
        "| Дата | Навык | Задача |\n| --- | --- | --- |\n| 2026-12-10 | video-editing | Ролик |\n",
    )
    .unwrap();
    let (code, out, err) = run(&dir, &["review", "--today", "2026-12-26"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("кандидат в архив"), "{out}");

    let session = dir.join("talk.txt");
    fs::write(&session, "Вчера чинили указатель и меню.\n").unwrap();
    let (code, out, err) = run(&dir, &["session", "add", session.to_str().unwrap(), "--name", "yesterday"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("sessions/yesterday"), "{out}");
    assert!(out.contains("not committed to git"), "{out}");

    let (code, out, err) = run(&dir, &["session", "list"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("sessions/yesterday"), "{out}");
    assert!(out.contains("not committed to git"), "{out}");

    let (code, out, err) = run(&dir, &["search", "указатель", "--in", "sessions"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("sessions/yesterday"), "{out}");
    assert!(out.contains("[sessions]"), "{out}");

    let (code, out, err) = run(&dir, &["search", "указатель"]);
    assert_eq!(code, 1, "{out}{err}");

    let (code, out, err) = run(&dir, &["remind", "--tick"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("1 из 4"), "{out}");
    for _ in 0..3 {
        let (code, _, err) = run(&dir, &["remind", "--tick"]);
        assert_eq!(code, 0, "{err}");
    }
    let (code, out, err) = run(&dir, &["remind"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Пора снова открыть wiki"), "{out}");

    let (code, out, err) = run(
        &dir,
        &[
            "recipe",
            "pointer-fix",
            "--title",
            "Починка указателя",
            "--desc",
            "Короткий рецепт удачной правки указателя.",
            "--task",
            "Попасть указателем в кнопку.",
            "--did",
            "Сверили окно и повторили клик.",
            "--why",
            "Шаги можно повторить без исходников.",
            "--avoid",
            "Не сохранять сырой лог.",
            "--related",
            "skills/video-editing",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(dir.join("wiki/examples/pointer-fix.md").is_file());
    let (code, out, err) = run(&dir, &["search", "указателем", "--in", "examples"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("examples/pointer-fix.md"), "{out}");

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn lint_reports_broken_links_orphans_and_empty_sources() {
    let dir = temp_repo();
    let (code, _, err) = run(&dir, &["init", "Проба"]);
    assert_eq!(code, 0, "{err}");

    fs::create_dir_all(dir.join("wiki/skills")).unwrap();
    fs::create_dir_all(dir.join("wiki/examples")).unwrap();
    fs::write(
        dir.join("wiki/skills/lonely.md"),
        "---\ntitle: Одинокий навык\ndesc: Навык без ссылок и источников.\nsources: []\n---\n\n# Одинокий навык\n\nСмотри `examples/missing`.\n",
    )
    .unwrap();
    fs::write(
        dir.join("wiki/examples/clip.md"),
        "---\ntitle: Клип\ndesc: Пример со ссылкой на навык.\nsources: [https://example.com]\n---\n\n# Клип\n\nНавык: `skills/lonely`.\n",
    )
    .unwrap();
    let (code, _, err) = run(&dir, &["update"]);
    assert_eq!(code, 0, "{err}");

    let (code, out, err) = run(&dir, &["lint"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Broken link examples/missing"), "{out}");
    assert!(out.contains("skills/lonely.md: Empty sources"), "{out}");
    assert!(out.contains("examples/clip.md: Orphan page"), "{out}");
    assert!(!out.contains("skills/lonely.md: Orphan page"), "{out}");

    fs::write(
        dir.join("wiki/skills/lonely.md"),
        "---\ntitle: Одинокий навык\ndesc: Навык со ссылкой и источником.\nsources: [https://example.com]\n---\n\n# Одинокий навык\n\nПример: `examples/clip`.\n",
    )
    .unwrap();
    let (code, _, err) = run(&dir, &["update"]);
    assert_eq!(code, 0, "{err}");
    let (code, out, err) = run(&dir, &["lint"]);
    assert_eq!(code, 0, "{out}{err}");

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn hook_injects_map_and_search_hits() {
    let dir = temp_repo();
    let (code, _, err) = run(&dir, &["init", "Проба"]);
    assert_eq!(code, 0, "{err}");
    fs::write(
        dir.join("wiki/note.md"),
        "---\ntitle: Заметка\ndesc: Страница про монтаж ролика.\nsources: []\n---\n\n# Заметка\n\nТекст про монтаж.\n",
    )
    .unwrap();
    let (code, _, err) = run(&dir, &["update"]);
    assert_eq!(code, 0, "{err}");

    let (code, out, err) = run(
        &dir,
        &["hook", "--host", "plain", "--prompt", "монтаж"],
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Карта:"), "{out}");
    assert!(out.contains("note"), "{out}");
    assert!(out.contains("Запросов с прошлой сверки: 1 из 4"), "{out}");

    let (code, out, err) = run(&dir, &["hook", "--host", "claude", "--prompt", "монтаж"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("additionalContext"), "{out}");
    assert!(out.contains("UserPromptSubmit"), "{out}");

    let _ = fs::remove_dir_all(dir);
}
