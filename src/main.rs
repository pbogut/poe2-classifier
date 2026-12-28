mod feedback;
mod history;
mod state;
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
    #[command(flatten)]
    settings: Settings,
    /// Fetch, validate and atomically install RePoE data.
    #[arg(long, exclusive = true)]
    update: bool,
    /// Show active source versions and catalogue counts.
    #[arg(long, exclusive = true)]
    data_version: bool,
}

#[derive(clap::Args)]
struct Settings {
    /// External TOML profile with additional review criteria.
    #[arg(long)]
    profile: Option<PathBuf>,
    /// Full TOML rules file to use instead of the bundled thresholds.
    #[arg(long)]
    rules: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Record a verdict for a logged classification or a batch from --stdin.
    Feedback(feedback::Args),
    /// Summarize feedback on items originally marked REVIEW.
    FeedbackStats {
        /// Include items classified in the last N hours, days or weeks, e.g. 7d.
        #[arg(long, value_parser = history::duration)]
        since: Option<u64>,
    },
    /// Summarize logged decisions. Use --rule to inspect individual items.
    History(history::Selection),
    /// Compare saved actions with current settings. Defaults to bundled rules and no profile.
    Replay {
        #[command(flatten)]
        selection: history::Selection,
        #[command(flatten)]
        settings: Settings,
    },
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let (settings, replay) = match cli.command {
        Some(Command::Feedback(args)) => return feedback::record(args),
        Some(Command::FeedbackStats { since }) => {
            return Ok(feedback::stats(since, io::stdout().lock())?);
        }
        Some(Command::History(selection)) => {
            return Ok(history::show(&selection, io::stdout().lock())?);
        }
        Some(Command::Replay {
            selection,
            settings,
        }) => (settings, Some(selection)),
        None => (cli.settings, None),
    };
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
    let profile = match &settings.profile {
        Some(path) => Profile::parse(&std::fs::read_to_string(path)?)?,
        None => Profile::default(),
    };
    let rules = match &settings.rules {
        Some(path) => Rules::parse(&std::fs::read_to_string(path)?)?,
        None => Rules::default(),
    };
    if let Some(selection) = replay {
        return Ok(history::replay(
            &selection,
            &data,
            &rules,
            &profile,
            io::stdout().lock(),
        )?);
    }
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
            settings.profile.as_deref(),
            settings.rules.as_deref(),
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
