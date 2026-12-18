mod export;
mod mem;

use std::collections::BTreeMap;
use std::process::ExitCode;

use anyhow::{Result, ensure};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;
use serde_json::json;

use export::{Entry, Export, has_native_capture};
use mem::{Mem, Plan};

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
struct Cli {
    #[arg(long, hide = true, exclusive = true)]
    recall_extension_manifest: bool,
    #[command(subcommand)]
    command: Option<Action>,
}

#[derive(Subcommand)]
enum Action {
    #[command(about = "Import this repository's indexed conversations into local Nowledge Mem")]
    Backfill(Options),
}

#[derive(clap::Args)]
#[command(
    after_help = "By default, backfill skips sources with native capture. Use --source to include one explicitly. This can create a second copy. Backfill writes unless you specify --dry-run."
)]
struct Options {
    #[arg(long, help = "Preview changes without sending conversation text or writing threads")]
    dry_run: bool,
    #[arg(long, help = "Select one Recall source ID, even if Nowledge Mem captures it")]
    source: Option<String>,
    #[arg(long, help = "Limit Recall history to today, 7d, week, 30d, month or all")]
    time: Option<String>,
    #[arg(long, help = "Select a Space by name or alias (default Space ID: default)")]
    space: Option<String>,
    #[arg(long, default_value_t = 14242, value_parser = clap::value_parser!(u16).range(1..),
        help = "Connect to Nowledge Mem on 127.0.0.1 at this port")]
    port: u16,
    #[arg(
        long,
        help = "Request distillation for changed threads. The configured model can receive the conversation"
    )]
    distill: bool,
    #[arg(long, value_enum, default_value = "text")]
    format: Format,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
}

#[derive(Default, Serialize)]
struct Report {
    dry_run: bool,
    repository: String,
    server: String,
    space_id: String,
    created: usize,
    appended: usize,
    new_messages: usize,
    unchanged: usize,
    conflicts: usize,
    skipped: usize,
    native_skipped: BTreeMap<String, usize>,
    failed: usize,
    distillation_requested: usize,
    distillation_failed: usize,
}

impl Report {
    fn print(&self, format: Format) -> Result<()> {
        if matches!(format, Format::Json) {
            println!("{}", serde_json::to_string(self)?);
            return Ok(());
        }
        let label = if self.dry_run { "Preview" } else { "Backfill" };
        println!("{label}  {} → {}  Space {}", self.repository, self.server, self.space_id);
        println!(
            "New threads {}  Extended threads {}  New messages {}  Unchanged {}",
            self.created, self.appended, self.new_messages, self.unchanged
        );
        println!(
            "Conflicts {}  Failed {}  Other skips {}",
            self.conflicts, self.failed, self.skipped
        );
        for (source, count) in &self.native_skipped {
            println!(
                "Skipped {count} {source} sessions to avoid duplicate capture. Use --source {source} to include only this source."
            );
        }
        if self.distillation_requested + self.distillation_failed > 0 {
            println!(
                "Distillation requests {}  Failed {}",
                self.distillation_requested, self.distillation_failed
            );
        }
        Ok(())
    }
}

fn backfill(options: Options) -> Result<ExitCode> {
    if let Some(source) = options.source.as_deref() {
        ensure!(
            !source.is_empty()
                && source
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
            "Use one exact Recall source ID with --source."
        );
        if has_native_capture(source) {
            eprintln!(
                "Nowledge Mem can capture {source} directly. This import can create a second copy."
            );
        }
    }
    let export = Export::open(&options)?;
    let mem = Mem::connect(options.port, options.space.as_deref())?;
    let mut report = Report {
        dry_run: options.dry_run,
        repository: export.repository.clone(),
        server: mem.url.clone(),
        space_id: mem.space.clone(),
        ..Report::default()
    };
    for entry in export.entries(&mem.space, options.source.as_deref()) {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                eprintln!("Stopped while reading the Recall export. {error:#}");
                report.failed += 1;
                break;
            }
        };
        let thread = match entry {
            Entry::Skip => {
                report.skipped += 1;
                continue;
            }
            Entry::Native(source) => {
                *report.native_skipped.entry(source).or_default() += 1;
                continue;
            }
            Entry::Import(thread) => thread,
        };
        let id = &thread.id;
        let offset = match mem.plan(&thread) {
            Ok(Plan::Conflict) => {
                eprintln!(
                    "Conflict in {id}. The saved conversation differs from Recall. No changes made to this thread."
                );
                report.conflicts += 1;
                continue;
            }
            Ok(Plan::Unchanged) => {
                report.unchanged += 1;
                continue;
            }
            Ok(Plan::Write(offset)) => offset,
            Err(error) => {
                eprintln!("Cannot compare {id}. {error:#}");
                report.failed += 1;
                break;
            }
        };
        if !options.dry_run
            && let Err(error) = mem.import(&thread, offset)
        {
            eprintln!("Stopped at {id}. {error:#}");
            report.failed += 1;
            break;
        }
        if offset == 0 {
            report.created += 1;
        } else {
            report.appended += 1;
        }
        report.new_messages += thread.messages.len() - offset;
        if options.distill && !options.dry_run {
            match mem.distill(id) {
                Ok(()) => report.distillation_requested += 1,
                Err(error) => {
                    report.distillation_failed += 1;
                    eprintln!(
                        "Saved {id}. Cannot confirm distillation. {error:#} Inspect the thread and model settings in Nowledge Mem before retrying."
                    );
                }
            }
        }
    }
    report.print(options.format)?;
    Ok(if report.conflicts + report.failed + report.distillation_failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    if cli.recall_extension_manifest {
        println!(
            "{}",
            json!({"name":"nowledge","version":env!("CARGO_PKG_VERSION"),"protocol":2,"min_recall":"1.1.0-rc.1"})
        );
        return Ok(ExitCode::SUCCESS);
    }
    let Some(Action::Backfill(options)) = cli.command else {
        anyhow::bail!("Use recall-nowledge backfill --help.");
    };
    backfill(options)
}
