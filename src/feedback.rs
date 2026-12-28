use crate::{history, state};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{self, Write};

#[derive(Clone, Copy, ValueEnum, Deserialize, Serialize)]
#[value(rename_all = "UPPERCASE")]
#[serde(rename_all = "UPPERCASE")]
enum Verdict {
    Equip,
    Keep,
    Craft,
    Sell,
    Salvage,
    Disenchant,
    Vendor,
}

#[derive(Clone, Copy, ValueEnum, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Review {
    Unnecessary,
    Justified,
    Uncertain,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Source {
    Ai,
    User,
}

#[derive(clap::Args)]
pub struct Args {
    /// Classification ID from --json or history --rule.
    #[arg(required_unless_present = "stdin")]
    id: Option<String>,
    #[arg(required_unless_present = "stdin")]
    verdict: Option<Verdict>,
    /// Was a closer look worthwhile?
    #[arg(long)]
    review: Option<Review>,
    /// Estimated value in Exalted Orbs.
    #[arg(long)]
    price: Option<f64>,
    /// Short explanation of the verdict.
    #[arg(long)]
    reason: Option<String>,
    /// Author of the feedback. Defaults to user. Applies to the entire batch.
    #[arg(long)]
    source: Option<Source>,
    /// Read a JSON array of verdicts from standard input.
    #[arg(long, conflicts_with_all = ["id", "verdict", "review", "price", "reason"])]
    stdin: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Feedback {
    id: String,
    verdict: Verdict,
    review: Option<Review>,
    price: Option<f64>,
    reason: Option<String>,
    source: Option<Source>,
}

#[derive(Deserialize, Serialize)]
struct Record {
    timestamp: u64,
    #[serde(flatten)]
    feedback: Feedback,
}

pub fn record(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    let mut rows: Vec<Feedback> = if args.stdin {
        serde_json::from_reader(io::stdin().lock())?
    } else {
        vec![Feedback {
            id: args.id.unwrap(),
            verdict: args.verdict.unwrap(),
            review: args.review,
            price: args.price,
            reason: args.reason,
            source: args.source,
        }]
    };
    if rows.is_empty() {
        return Err("expected at least one feedback record".into());
    }
    let mut unknown = HashSet::new();
    for row in &mut rows {
        if row.price.is_some_and(|p| !p.is_finite() || p < 0.) {
            return Err(format!(
                "invalid price for {}: expected a nonnegative amount",
                row.id
            )
            .into());
        }
        if args.source.is_some() && row.source.is_some() && args.source != row.source {
            return Err(format!("source for {} conflicts with --source", row.id).into());
        }
        row.source = Some(row.source.or(args.source).unwrap_or(Source::User));
        unknown.insert(row.id.as_str());
    }
    state::for_each("history", |_, saved: history::Saved| {
        if let Some(id) = saved.id {
            unknown.remove(id.as_str());
        }
        Ok(())
    })?;
    if let Some(id) = unknown.into_iter().next() {
        return Err(format!("unknown classification ID: {id}").into());
    }
    let mut file = state::writer("feedback")?;
    let timestamp = state::unix_seconds()?;
    let count = rows.len();
    for feedback in rows {
        let mut line = serde_json::to_vec(&Record {
            timestamp,
            feedback,
        })?;
        line.push(b'\n');
        file.write_all(&line)?;
    }
    drop(file);
    writeln!(io::stdout().lock(), "Recorded feedback: {count}")?;
    Ok(())
}
