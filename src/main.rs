mod history;
mod update;

use clap::{Parser, Subcommand};
use poe2_classifier::{Profile, Rules};
use std::io::{self, Read, Write};
use std::path::PathBuf;

/// Classify English Path of Exile 2 item descriptions offline.
#[derive(Parser)]
#[command(version, args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Item text or batch. Defaults to standard input.
    #[arg(long, allow_hyphen_values = true)]
    text: Option<String>,
    /// Emit one JSON array, including for a single item.
    #[arg(long)]
    json: bool,
    /// Skip the local decision log for this invocation.
    #[arg(long)]
    no_history: bool,
    /// External TOML profile with additional review criteria.
    #[arg(long)]
    profile: Option<PathBuf>,
    /// Full TOML rules file to use instead of the bundled thresholds.
    #[arg(long)]
    rules: Option<PathBuf>,
    /// Fetch, validate and atomically install RePoE data.
    #[arg(long, exclusive = true)]
    update: bool,
    /// Show active source versions and catalogue counts.
    #[arg(long, exclusive = true)]
    data_version: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Summarize logged decisions. Use --rule to inspect individual items.
    History(history::Selection),
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    if let Some(Command::History(selection)) = cli.command {
        return Ok(history::show(&selection, io::stdout().lock())?);
    }
    if cli.update {
        return update::run();
    }
    let data = update::load(update::path().as_deref());
    if cli.data_version {
        let source = match data {
            std::borrow::Cow::Owned(_) => "local",
            std::borrow::Cow::Borrowed(_) => "embedded",
        };
        update::version(&data, source);
        return Ok(());
    }
    let profile = match &cli.profile {
        Some(path) => Profile::parse(&std::fs::read_to_string(path)?)?,
        None => Profile::default(),
    };
    let rules = match &cli.rules {
        Some(path) => Rules::parse(&std::fs::read_to_string(path)?)?,
        None => Rules::default(),
    };
    let input = match cli.text {
        Some(text) => text,
        None => {
            let mut text = String::new();
            io::stdin().read_to_string(&mut text)?;
            text
        }
    };
    let items = poe2_classifier::parse(&input);
    let results = poe2_classifier::classify_items(&items, &data, &rules, &profile);
    if !cli.no_history
        && !items.is_empty()
        && let Err(error) = history::append(
            &items,
            &results,
            &data,
            cli.profile.as_deref(),
            cli.rules.as_deref(),
        )
    {
        eprintln!("Could not save classifier history: {error}");
    }
    let mut out = io::stdout().lock();
    if cli.json {
        serde_json::to_writer(&mut out, &results)?;
        writeln!(out)?;
    } else {
        for result in results {
            writeln!(
                out,
                "{} · {} · {} [{}]",
                result.action,
                result.name,
                result.reasons.join("; "),
                result.rule
            )?;
        }
    }
    Ok(())
}
