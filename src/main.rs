mod doctor;
mod frontmatter;
mod hook;
mod index;
mod lint;
mod mcp;
mod query;
mod recipe;
mod remind;
mod review;
mod sessions;
mod store;
mod update;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "wiki", about = "Markdown knowledge wiki for this repository.")]
struct Cli {
    /// Wiki root. Defaults to the enclosing wiki or ./wiki.
    #[arg(long, global = true)]
    path: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a wiki root if it does not exist.
    Init {
        /// Display title for a new wiki.
        name: Option<String>,
    },
    /// Sync indexes, names, and headings with the files on disk.
    Update {
        /// Report pending changes without writing.
        #[arg(long)]
        check: bool,
    },
    /// Check wiki structure.
    Lint,
    /// Print the index tree.
    Map,
    /// Search pages by words through the FTS5 index.
    Search {
        query: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
        /// Limit hits to one folder: skills, examples, projects, rules, logs, archive, sessions.
        #[arg(long = "in")]
        section: Option<String>,
        /// Search wiki pages and saved sessions together.
        #[arg(long)]
        all: bool,
    },
    /// Rebuild the FTS5 index of wiki pages and saved sessions.
    Index,
    /// Print one page, or a line range from it.
    Read {
        name: String,
        /// First line to print, starting at 1.
        #[arg(long)]
        from: Option<usize>,
        /// How many lines to print.
        #[arg(long)]
        lines: Option<usize>,
    },
    /// Show pages linked to one page.
    Related { name: String },
    /// Match a regular expression.
    Match {
        pattern: String,
        #[arg(long)]
        lines: bool,
    },
    /// Show skills that have not been used recently.
    Review {
        #[arg(long)]
        today: Option<String>,
        #[arg(long, default_value_t = 7)]
        warn_days: i64,
        #[arg(long, default_value_t = 14)]
        archive_days: i64,
    },
    /// Save, list, or read an old agent session.
    Session {
        #[command(subcommand)]
        command: SessionCommand,
    },
    /// Count requests and say when the agent should reopen the wiki.
    Remind {
        /// Count one more request.
        #[arg(long)]
        tick: bool,
        /// Reset the counter after the wiki was reopened.
        #[arg(long)]
        reset: bool,
    },
    /// Inject wiki context for an agent hook. Reads JSON from stdin.
    Hook {
        /// Host format: auto, cursor, claude, codex, or plain.
        #[arg(long, default_value = "auto")]
        host: String,
        /// Prompt text when stdin is empty.
        #[arg(long)]
        prompt: Option<String>,
        /// Treat the call as a session start.
        #[arg(long)]
        session_start: bool,
    },
    /// Check the local Unity or Blender integration without starting the editor.
    Doctor {
        #[arg(value_parser = ["unity", "blender"])]
        editor: String,
        #[arg(long)]
        json: bool,
    },
    /// Serve wiki tools over MCP on stdio.
    Mcp,
    /// Write a short reproducible example after the owner agreed.
    Recipe {
        slug: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        desc: String,
        #[arg(long, default_value = "")]
        task: String,
        #[arg(long, default_value = "")]
        did: String,
        #[arg(long, default_value = "")]
        why: String,
        #[arg(long, default_value = "")]
        avoid: String,
        /// Related page, repeatable: skills/name or projects/name.
        #[arg(long = "related")]
        related: Vec<String>,
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
enum SessionCommand {
    /// Copy a .md or .txt transcript into the session store.
    Add {
        file: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    /// List saved sessions.
    List,
    /// Print one saved session.
    Read { name: String },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> Result<u8, String> {
    match cli.command {
        Command::Init { name } => {
            let root = store::init_root(cli.path.as_deref(), name.as_deref())?;
            println!("Initialized wiki at: {}", root.display());
            Ok(0)
        }
        Command::Update { check } => {
            let root = store::find_root(cli.path.as_deref())?;
            let changed = update::update(&root, check)?;
            if !check {
                index::rebuild(&root)?;
            }
            Ok(if check && changed { 1 } else { 0 })
        }
        Command::Lint => {
            let root = store::find_root(cli.path.as_deref())?;
            let issues = lint::lint(&root)?;
            if issues.is_empty() {
                println!("No issues found.");
                Ok(0)
            } else {
                for issue in &issues {
                    println!("{issue}");
                }
                println!("{} issues.", issues.len());
                Ok(1)
            }
        }
        Command::Map => {
            let root = store::find_root(cli.path.as_deref())?;
            print!("{}", query::map(&root)?);
            Ok(0)
        }
        Command::Search {
            query,
            limit,
            section,
            all,
        } => {
            let root = store::find_root(cli.path.as_deref())?;
            let hits = if all {
                query::search_all(&root, &query, limit)?
            } else {
                query::search(&root, &query, limit, section.as_deref())?
            };
            if hits.is_empty() {
                eprintln!("No matches found.");
                return Ok(1);
            }
            for (i, hit) in hits.iter().enumerate() {
                println!(
                    "{}. {:.3}  {}  [{}]",
                    i + 1,
                    hit.score,
                    hit.path,
                    hit.section
                );
                println!("   {}", hit.snippet);
                if !hit.related.is_empty() {
                    println!("   related: {}", hit.related.join(", "));
                }
            }
            Ok(0)
        }
        Command::Read { name, from, lines } => {
            let root = store::find_root(cli.path.as_deref())?;
            print!("{}", query::read_slice(&root, &name, from, lines)?);
            Ok(0)
        }
        Command::Related { name } => {
            let root = store::find_root(cli.path.as_deref())?;
            let related = query::related(&root, &name)?;
            println!("{}  [{}]", related.page, related.section);
            println!("outgoing: {}", join_or_dash(&related.outgoing));
            println!("incoming: {}", join_or_dash(&related.incoming));
            Ok(0)
        }
        Command::Match { pattern, lines } => {
            let root = store::find_root(cli.path.as_deref())?;
            let hits = query::match_pages(&root, &pattern, lines)?;
            if hits.is_empty() {
                eprintln!("No matches found.");
                return Ok(1);
            }
            for hit in hits {
                println!("{hit}");
            }
            Ok(0)
        }
        Command::Review {
            today,
            warn_days,
            archive_days,
        } => {
            let root = store::find_root(cli.path.as_deref())?;
            review::review(&root, today.as_deref(), warn_days, archive_days)?;
            Ok(0)
        }
        Command::Index => {
            let root = store::find_root(cli.path.as_deref())?;
            index::rebuild(&root)?;
            println!("Index rebuilt.");
            Ok(0)
        }
        Command::Session { command } => {
            let root = store::find_root(cli.path.as_deref())?;
            match command {
                SessionCommand::Add { file, name } => {
                    let saved = sessions::add(&root, &file, name.as_deref())?;
                    println!("Saved {saved}.");
                    println!("Sessions stay on this machine and are not committed to git.");
                }
                SessionCommand::List => {
                    let names = sessions::list(&root)?;
                    if names.is_empty() {
                        println!("No sessions saved on this machine.");
                        println!("Sessions stay in wiki/.wiki/sessions and are not committed to git.");
                    } else {
                        println!("Sessions on this machine. They are not committed to git.");
                        for name in names {
                            println!("{name}");
                        }
                    }
                }
                SessionCommand::Read { name } => {
                    print!("{}", sessions::read(&root, &name)?);
                }
            }
            Ok(0)
        }
        Command::Remind { tick, reset } => {
            let root = store::find_root(cli.path.as_deref())?;
            let text = if reset {
                remind::reset(&root)?
            } else if tick {
                remind::tick(&root)?
            } else {
                remind::status(&root)?
            };
            println!("{text}");
            Ok(0)
        }
        Command::Hook {
            host,
            prompt,
            session_start,
        } => {
            let root = hook::find_root(cli.path.as_deref())?;
            let host = if session_start { "session-start" } else { host.as_str() };
            print!("{}", hook::run(&root, host, prompt.as_deref())?);
            Ok(0)
        }
        Command::Doctor { editor, json } => doctor::run(&editor, json),
        Command::Mcp => {
            let root = mcp::find_root(cli.path.as_deref())?;
            mcp::serve(&root)?;
            Ok(0)
        }
        Command::Recipe {
            slug,
            title,
            desc,
            task,
            did,
            why,
            avoid,
            related,
            force,
        } => {
            let root = store::find_root(cli.path.as_deref())?;
            let name = recipe::write(
                &root,
                recipe::Recipe {
                    slug: &slug,
                    title: &title,
                    desc: &desc,
                    task: &task,
                    did: &did,
                    why: &why,
                    avoid: &avoid,
                    related: &related,
                    force,
                },
            )?;
            update::update(&root, false)?;
            println!("Wrote {name}.");
            Ok(0)
        }
    }
}

fn join_or_dash(items: &[String]) -> String {
    if items.is_empty() {
        "-".to_string()
    } else {
        items.join(", ")
    }
}
