use clap::Parser;
use std::io::{self, Read, Write};

/// Classify English Path of Exile 2 item descriptions offline.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Item text or batch. Defaults to standard input.
    #[arg(long, allow_hyphen_values = true)]
    text: Option<String>,
    /// Emit one JSON array, including for a single item.
    #[arg(long)]
    json: bool,
    /// Fetch, validate and atomically install RePoE data.
    #[arg(long, exclusive = true)]
    update: bool,
    /// Show active source versions and catalogue counts.
    #[arg(long, exclusive = true)]
    data_version: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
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
    let input = match cli.text {
        Some(text) => text,
        None => {
            let mut text = String::new();
            io::stdin().read_to_string(&mut text)?;
            text
        }
    };
    let results = poe2_classifier::classify_with(&input, &data);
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
mod update;
