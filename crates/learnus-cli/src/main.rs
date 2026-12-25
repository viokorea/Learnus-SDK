//! Read-only, explicit offline CLI. It never takes credential arguments.
use clap::{Parser, Subcommand, error::ErrorKind};
use learnus_core::{CourseFilter, DetailOptions, Fault, LearnUsClient, Result};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    name = "learnus",
    version,
    about = "Explore LearnUs read-only. Standalone login is unavailable. Use --synthetic for the bundled example.",
    after_help = "Use only your own authorized materials for personal backup. Do not redistribute course content."
)]
struct Args {
    /// Use synthetic enrollments and files with no network.
    #[arg(long, global = true)]
    synthetic: bool,
    /// Read a synthetic v1 fixture JSON from stdin. No live fallback.
    #[arg(long, global = true, conflicts_with = "synthetic")]
    replay: bool,
    /// Emit one JSON object on stdout, including on failure.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Report offline capabilities without contacting a server.
    Doctor,
    /// Validate only the fixture dashboard. Reads no history.
    Check,
    /// Discover enrollments and merge history.
    Courses {
        /// Exact term such as 2026-2 or 2025-Winter.
        #[arg(long)]
        semester: Option<String>,
    },
    /// List activities, posts and board counts.
    Course { id: String },
    /// Show one notice, post or assignment by key (example 42:a:21).
    Detail {
        key: String,
        /// Request permitted personal submission references.
        #[arg(long)]
        submissions: bool,
        #[arg(long)]
        no_attachments: bool,
    },
    /// Inspect file headers only. A missing length means unknown.
    Metadata {
        key: String,
        #[arg(long)]
        attachment: Option<String>,
    },
    /// Hash permitted bytes without saving them.
    Verify {
        key: String,
        #[arg(long)]
        attachment: Option<String>,
    },
}
fn run(args: Args) -> Result<Value> {
    if matches!(args.command, Command::Doctor) {
        return Ok(
            json!({"version":env!("CARGO_PKG_VERSION"),"synthetic":true,"replay":true,"standalone_login":false,"network":false}),
        );
    }
    let c = if args.replay {
        let mut raw = Vec::new();
        io::stdin()
            .lock()
            .take(learnus_core::HTML_LIMIT + 1)
            .read_to_end(&mut raw)
            .map_err(|_| Fault::Invalid)?;
        LearnUsClient::builder().replay(&raw)?
    } else if args.synthetic {
        LearnUsClient::synthetic()?
    } else {
        return Err(Fault::Auth);
    };
    if matches!(args.command, Command::Check) {
        c.check_session()?;
        return Ok(json!({"verified":true}));
    }
    if let Command::Courses { semester } = args.command {
        return Ok(json!(c.courses(CourseFilter { semester })?));
    }
    c.courses(Default::default())?;
    let prepare = |key: &str, attachment: bool| -> Result<()> {
        let (id, _) = key.split_once(':').ok_or(Fault::Missing)?;
        c.classroom(id)?;
        if attachment {
            c.detail(key, Default::default())?;
        }
        Ok(())
    };
    Ok(match args.command {
        Command::Course { id } => json!(c.classroom(&id)?),
        Command::Detail {
            key,
            submissions,
            no_attachments,
        } => {
            prepare(&key, false)?;
            json!(c.detail(
                &key,
                DetailOptions {
                    attachments: !no_attachments,
                    submissions
                }
            )?)
        }
        Command::Metadata { key, attachment } => {
            prepare(&key, attachment.is_some())?;
            json!(c.metadata(&key, attachment.as_deref())?)
        }
        Command::Verify { key, attachment } => {
            prepare(&key, attachment.is_some())?;
            json!(c.stream(&key, attachment.as_deref(), |_| Ok(()))?)
        }
        _ => return Err(Fault::Invalid),
    })
}
fn human(value: &Value) -> String {
    let mut lines = vec![];
    let field = |s: &Value| {
        s.as_str()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
    };
    if let Some(rows) = value["courses"].as_array() {
        for row in rows {
            lines.push(format!(
                "{}  {}  {}",
                field(&row["id"]),
                field(&row["semester"]),
                field(&row["name"])
            ))
        }
        if rows.is_empty() {
            lines.push("No courses".into())
        }
    } else if let Some(rows) = value["activities"].as_array() {
        for row in rows {
            lines.push(format!(
                "{}  {}  {}  {}{}",
                field(&row["key"]),
                field(&row["type"]),
                field(&row["week"]),
                field(&row["name"]),
                if row["restricted"] == true {
                    "  [restricted]"
                } else {
                    ""
                }
            ))
        }
        if let Some(boards) = value["boards"].as_array() {
            for b in boards {
                lines.push(format!("{}  {} posts", field(&b["label"]), b["count"]))
            }
        }
        if lines.is_empty() {
            lines.push("No activities".into())
        }
    } else if let Some(fields) = value.as_object() {
        for (k, v) in fields {
            if !v.is_null() {
                lines.push(format!(
                    "{k}  {}",
                    if k == "body" && v.is_string() {
                        v.as_str()
                            .unwrap_or_default()
                            .lines()
                            .map(|line| {
                                line.chars().filter(|c| !c.is_control()).collect::<String>()
                            })
                            .collect::<Vec<_>>()
                            .join("\n      ")
                    } else if v.is_string() {
                        field(v)
                    } else {
                        v.to_string()
                    }
                ))
            }
        }
        if lines.is_empty() {
            lines.push("Metadata unknown".into())
        }
    }
    if let Some(code) = value["warning"].as_str() {
        lines.push(format!("Warning  {code}"))
    }
    lines.join("\n")
}
fn main() -> ExitCode {
    let json_mode = std::env::args_os().any(|v| v == "--json");
    let result = match Args::try_parse() {
        Ok(args) => run(args),
        Err(e) if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) => {
            let _ = e.print();
            return ExitCode::SUCCESS;
        }
        Err(_) => Err(Fault::Invalid),
    };
    let (output, status) = match result {
        Ok(v) => (
            if json_mode { v.to_string() } else { human(&v) },
            ExitCode::SUCCESS,
        ),
        Err(e) => {
            let msg = if json_mode {
                json!({"error":e}).to_string()
            } else {
                match e {
                    Fault::Auth => "Standalone login unavailable. Use --synthetic.".into(),
                    Fault::Invalid => "Invalid arguments. See learnus --help.".into(),
                    _ => format!("LearnUs error  {e}"),
                }
            };
            if !json_mode {
                let _ = writeln!(io::stderr(), "{msg}");
                return ExitCode::from(2);
            }
            (msg, ExitCode::from(2))
        }
    };
    if writeln!(io::stdout(), "{output}").is_err() {
        return ExitCode::FAILURE;
    }
    status
}
