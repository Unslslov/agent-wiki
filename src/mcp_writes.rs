use crate::{frontmatter, index, lint, store, update};
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::fs::{self, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

const OPS: &[(&str, &str, &[&str])] = &[
    (
        "wiki_write",
        "Create a new Markdown page including frontmatter. Never replaces existing pages.",
        &["name", "content"],
    ),
    (
        "wiki_edit",
        "Replace one unique exact fragment. Get revision using wiki_read with_revision=true.",
        &["name", "revision", "old", "new"],
    ),
    (
        "wiki_append",
        "Append Markdown on a new line. Get revision using wiki_read with_revision=true.",
        &["name", "revision", "content"],
    ),
    (
        "wiki_update",
        "Normalize pages and regenerate indexes and local search.",
        &[],
    ),
    (
        "wiki_lint",
        "Check pages, links and indexes without writing.",
        &[],
    ),
    (
        "wiki_pull",
        "Fast-forward clean main from origin/main. Only wiki Markdown changes allowed.",
        &[],
    ),
    (
        "wiki_push",
        "Commit and publish listed wiki pages to origin/main. Requires separate owner approval.",
        &["pages", "message"],
    ),
];

pub(super) fn supports(name: &str) -> bool {
    OPS.iter().any(|op| op.0 == name)
}

pub(super) fn tools() -> Vec<Value> {
    OPS.iter().map(|&(name,desc,fields)|{
 let mut props=json!({});
 let mut required=fields.to_vec();
 if name!="wiki_lint"{
 props["confirmed"]=json!({"type":"boolean","enum":[true],"description":"Only after the owner explicitly approves this operation."});
 required.push("confirmed");
 }
 for &key in fields{
 props[key]=match key{
 "pages"=>json!({"type":"array","items":{"type":"string"},"minItems":1,"uniqueItems":true,"description":"Explicit page names, including changed indexes, e.g. skills/_index."}),
 "name"=>json!({"type":"string","description":"Section/slug, e.g. skills/example, without .md."}),
 _=>json!({"type":"string"})
 };
 }
 super::tool(name,desc,json!({"type":"object","properties":props,"required":required,"additionalProperties":false}))
 }).collect()
}

// Optimistic concurrency token, never an authorization credential.
pub(super) fn revision(text: &str) -> String {
    let mut hash = DefaultHasher::new();
    text.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args[key]
        .as_str()
        .filter(|v| !v.trim().is_empty() && !v.contains('\0'))
        .ok_or_else(|| format!("Missing or empty {key}"))
}

fn slug(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn valid(name: &str, indexes: bool) -> bool {
    if indexes && name == "_index" {
        return true;
    }
    let Some((section, page)) = name.split_once('/') else {
        return false;
    };
    matches!(
        section,
        "examples" | "projects" | "skills" | "logs" | "rules" | "archive"
    ) && slug(page)
        && (indexes || page != "_index")
}

pub(super) fn check_read(name: &str) -> Result<(), String> {
    let name = name.trim().trim_end_matches(".md");
    if name.is_empty() || name.split('/').all(slug) {
        Ok(())
    } else {
        Err("Invalid wiki path".into())
    }
}

// update and lint also traverse directories. Refuse linked trees before walking.
fn check_tree(path: &Path) -> Result<(), String> {
    for entry in fs::read_dir(path).map_err(io)? {
        let e = entry.map_err(io)?;
        let t = e.file_type().map_err(io)?;
        if t.is_symlink() {
            return Err(format!("Linked wiki path: {}", e.path().display()));
        }
        if t.is_dir() {
            check_tree(&e.path())?;
        }
    }
    Ok(())
}

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn save(path: &Path, before: Option<&str>, content: &str) -> Result<(), String> {
    let tmp = path.with_extension("md.mcp-tmp");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(io)?;
    let _cleanup = Cleanup(tmp.clone());
    file.write_all(content.as_bytes()).map_err(io)?;
    file.sync_all().map_err(io)?;
    drop(file);
    if let Some(expected) = before {
        if fs::read_to_string(path).map_err(io)? != expected {
            return Err("Concurrent edit. Read page again.".into());
        }
        fs::rename(tmp, path).map_err(io)
    } else {
        // Publish without ever overwriting an existing file.
        fs::hard_link(tmp, path).map_err(io)
    }
}

fn write_page(root: &Path, op: &str, args: &Value) -> Result<String, String> {
    let name = arg(args, "name")?;
    if !valid(name, false) {
        return Err("Expected section/slug. Indexes are generated by wiki_update.".into());
    }
    let path = root.join(format!("{name}.md"));
    let mut before = None;
    let text = if op == "wiki_write" {
        if path.exists() {
            return Err("Page already exists.".into());
        }
        arg(args, "content")?.to_owned()
    } else {
        let current = fs::read_to_string(&path).map_err(io)?;
        if revision(&current) != arg(args, "revision")? {
            return Err("Stale revision. Read page again.".into());
        }
        let next = if op == "wiki_edit" {
            let old = arg(args, "old")?;
            let new = arg(args, "new")?;
            if current.find(old).is_none() || current.find(old) != current.rfind(old) {
                return Err("Expected exactly one matching fragment.".into());
            }
            current.replacen(old, new, 1)
        } else {
            format!(
                "{}{}{}\n",
                current,
                if current.ends_with('\n') { "" } else { "\n" },
                arg(args, "content")?.trim_end()
            )
        };
        before = Some(current);
        next
    };
    let mut page = frontmatter::parse(&text);
    if !page.had_frontmatter
        || page.name.as_deref() != Some(name)
        || page.body.trim().is_empty()
        || page.desc.as_deref().unwrap_or("").trim().is_empty()
    {
        return Err(
            "Supply Markdown with matching name, desc and nonempty body. See the section template."
                .into(),
        );
    }
    let now = store::now_stamp();
    page.created.get_or_insert(now.clone());
    page.updated = Some(now);
    let rendered = frontmatter::render(&page);
    fs::create_dir_all(path.parent().unwrap()).map_err(io)?;
    save(&path, before.as_deref(), &rendered)?;
    Ok(
        json!({"name":name,"revision":revision(&rendered),"next":"wiki_update then wiki_lint"})
            .to_string(),
    )
}

pub(super) fn run(root: &Path, op: &str, args: &Value) -> Result<String, String> {
    let root = root.canonicalize().map_err(io)?;
    if op != "wiki_lint" && args["confirmed"] != true {
        return Err("Explicit owner confirmation required.".into());
    }
    check_tree(&root)?;
    if op == "wiki_lint" {
        let issues = lint::lint(&root)?;
        return Ok(json!({"ok":issues.is_empty(),"issues":issues}).to_string());
    }
    let lock = root.join(".wiki/mcp-write.lock");
    fs::create_dir_all(lock.parent().unwrap()).map_err(io)?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock)
        .map_err(|e| format!("Cannot lock wiki: {e}"))?;
    let _guard = Cleanup(lock);
    match op {
        "wiki_write" | "wiki_edit" | "wiki_append" => write_page(&root, op, args),
        "wiki_update" => {
            let mut originals = std::collections::BTreeMap::new();
            for file in store::markdown_files(&root)? {
                let text = fs::read_to_string(&file).map_err(io)?;
                originals.insert(file, text);
            }
            let plan = update::plan(&root)?;
            for (path, text) in &plan {
                let old = originals.remove(path);
                save(path, old.as_deref(), text)?;
            }
            index::rebuild(&root)?;
            Ok(format!("Updated {} files and rebuilt search.", plan.len()))
        }
        "wiki_pull" | "wiki_push" => sync(&root, op, args),
        _ => Err("Unknown operation".into()),
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(args)
        .output()
        .map_err(io)?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
}

fn sync(root: &Path, op: &str, args: &Value) -> Result<String, String> {
    let repo = root.parent().ok_or("Missing repository")?;
    if root.file_name().and_then(|n| n.to_str()) != Some("wiki")
        || !repo.join(".git").is_dir()
        || git(repo, &["symbolic-ref", "--short", "HEAD"])? != "main"
    {
        return Err("Expected repository/wiki on main.".into());
    }
    if !git(repo, &["diff", "--cached", "--name-only"])?.is_empty() {
        return Err("Staged changes present. Resolve them manually first.".into());
    }
    let head = git(repo, &["rev-parse", "HEAD"])?;
    git(repo, &["fetch", "--no-tags", "origin", "refs/heads/main"])?;
    let remote = git(repo, &["rev-parse", "FETCH_HEAD"])?;
    if op == "wiki_pull" {
        if head == remote {
            return Ok(head);
        }
        if !git(repo, &["status", "--porcelain", "--untracked-files=no"])?.is_empty() {
            return Err("Commit or move local changes before pulling.".into());
        }
        git(repo, &["merge-base", "--is-ancestor", &head, &remote])?;
        for row in git(repo, &["diff", "--raw", "--no-renames", &head, &remote])?.lines() {
            let (meta, path) = row.split_once('\t').ok_or("Invalid git diff")?;
            let name = path
                .strip_prefix("wiki/")
                .and_then(|p| p.strip_suffix(".md"));
            if !name.is_some_and(|s| valid(s, true))
                || meta.split_whitespace().nth(1) != Some("100644")
            {
                return Err(
                    "Remote changes include code, deletions or non-page files. Pull manually."
                        .into(),
                );
            }
        }
        git(
            repo,
            &["merge", "--ff-only", "--no-overwrite-ignore", &remote],
        )?;
        index::rebuild(root)?;
        return Ok(remote);
    }
    if head != remote {
        return Err("Local HEAD differs from origin/main. Sync manually to avoid publishing unrelated commits.".into());
    }
    let message = arg(args, "message")?;
    let pages = args["pages"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or("List the pages to publish.")?;
    let mut paths = Vec::new();
    for page in pages {
        let name = page.as_str().ok_or("Invalid page")?;
        let path = format!("wiki/{name}.md");
        if !valid(name, true) || !repo.join(&path).is_file() || paths.contains(&path) {
            return Err("Expected unique existing wiki page names.".into());
        }
        paths.push(path);
    }
    let issues = lint::lint(root)?;
    if !issues.is_empty() {
        return Err(issues.join("\n"));
    }
    if git(repo, &["rev-parse", "HEAD"])? != head {
        return Err("HEAD changed. Review before publishing.".into());
    }
    let mut add = vec!["add", "--"];
    add.extend(paths.iter().map(String::as_str));
    git(repo, &add)?;
    if git(repo, &["diff", "--cached", "--name-only"])?.is_empty() {
        return Err("No changes to publish.".into());
    }
    let mut commit = vec!["commit", "--only", "-m", message, "--"];
    commit.extend(paths.iter().map(String::as_str));
    git(repo, &commit)?;
    let sha = git(repo, &["rev-parse", "HEAD"])?;
    if git(repo, &["show", "-s", "--format=%P", &sha])? != head
        || git(repo, &["diff", "--name-only", "--no-renames", &head, &sha])?
            .lines()
            .any(|p| !paths.iter().any(|v| v == p))
    {
        return Err(format!(
            "Unexpected commit contents. Inspect {sha} locally. Nothing pushed."
        ));
    }
    git(repo, &["push", "origin", &format!("{sha}:refs/heads/main")])
        .map_err(|e| format!("Local commit {sha} exists. Verify remote before retrying. {e}"))?;
    Ok(sha)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> PathBuf {
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir()
            .join(format!("wiki-test-{}-{id}", std::process::id()))
            .join("wiki");
        store::init_root(Some(&root), None).unwrap()
    }
    fn create() -> Value {
        json!({"confirmed":true,"name":"logs/test","content":"---\nname: logs/test\ntitle: Test\ndesc: Test page.\n---\n\n# Test\n\nFirst line\n"})
    }
    #[test]
    fn edit_append_and_reindex() {
        let root = setup();
        let args = create();
        run(&root, "wiki_write", &args).unwrap();
        assert!(run(&root, "wiki_write", &args).is_err());
        let read = super::super::call_tool(
            &root,
            &json!({"name":"wiki_read","arguments":{"name":"logs/test","with_revision":true}}),
        )
        .unwrap();
        let data: Value =
            serde_json::from_str(read["content"][0]["text"].as_str().unwrap()).unwrap();
        let mut edit = json!({"name":"logs/test","confirmed":true,"revision":data["revision"],"old":"Test","new":"Other"});
        assert!(run(&root, "wiki_edit", &edit).is_err());
        edit["old"] = json!("First line");
        let result = run(&root, "wiki_edit", &edit).unwrap();
        let mut append = json!({"name":"logs/test","confirmed":true,"revision":data["revision"],"content":"Second"});
        assert!(run(&root, "wiki_append", &append).is_err());
        append["revision"] = serde_json::from_str::<Value>(&result).unwrap()["revision"].clone();
        run(&root, "wiki_append", &append).unwrap();
        run(&root, "wiki_update", &json!({"confirmed":true})).unwrap();
        assert!(fs::read_to_string(root.join("logs/test.md"))
            .unwrap()
            .contains("Other\nSecond"));
        assert!(fs::read_to_string(root.join("logs/_index.md"))
            .unwrap()
            .contains("[[logs/test|test]]"));
        assert!(index::db_path(&root).exists());
        let report = run(&root, "wiki_lint", &json!({})).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&report).unwrap()["ok"],
            true,
            "{report}"
        );
    }
    #[test]
    fn reject_unsafe_writes() {
        let root = setup();
        for &(op, _, _) in OPS {
            if op != "wiki_lint" {
                assert!(run(&root, op, &json!({}))
                    .unwrap_err()
                    .contains("confirmation"))
            }
        }
        for name in [
            "../escape",
            "logs/../test",
            "logs/_index",
            "/etc/test",
            "logs/test.md",
            ".wiki/settings",
            "logs/back\\slash",
        ] {
            let mut args = create();
            args["name"] = json!(name);
            assert!(run(&root, "wiki_write", &args).is_err());
        }
        assert!(check_read("../Cargo.toml").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.parent().unwrap(), root.join("logs")).unwrap();
            assert!(run(&root, "wiki_write", &create()).is_err());
            assert!(!root.parent().unwrap().join("test.md").exists());
        }
    }
    #[test]
    fn git_only_publishes_selected_pages() {
        let root = setup();
        let repo = root.parent().unwrap();
        git(repo, &["init", "-b", "main"]).unwrap();
        git(repo, &["config", "user.name", "Test"]).unwrap();
        git(repo, &["config", "user.email", "wiki@example.invalid"]).unwrap();
        git(repo, &["add", "wiki"]).unwrap();
        git(repo, &["commit", "-m", "init"]).unwrap();
        git(repo, &["init", "--bare", "remote.git"]).unwrap();
        git(repo, &["remote", "add", "origin", "./remote.git"]).unwrap();
        git(repo, &["push", "origin", "main"]).unwrap();
        let first = git(repo, &["rev-parse", "HEAD"]).unwrap();
        run(&root, "wiki_write", &create()).unwrap();
        run(&root, "wiki_update", &json!({"confirmed":true})).unwrap();
        fs::write(repo.join("private.txt"), "local").unwrap();
        let args =
            json!({"confirmed":true,"pages":["logs/test","logs/_index","_index"],"message":"test"});
        git(repo, &["add", "private.txt"]).unwrap();
        assert!(run(&root, "wiki_push", &args).is_err());
        git(repo, &["restore", "--staged", "private.txt"]).unwrap();
        let commit = run(&root, "wiki_push", &args).unwrap();
        assert!(git(
            repo,
            &["ls-tree", "-r", "--name-only", &commit, "private.txt"]
        )
        .unwrap()
        .is_empty());
        let second = repo.join("copy");
        git(repo, &["clone", "-b", "main", "./remote.git", "copy"]).unwrap();
        git(&second, &["switch", "-C", "main", &first]).unwrap();
        let pulled = run(
            &second.join("wiki"),
            "wiki_pull",
            &json!({"confirmed":true}),
        )
        .unwrap();
        assert_eq!(pulled, commit);
        assert!(second.join("wiki/logs/test.md").is_file());
    }
}
