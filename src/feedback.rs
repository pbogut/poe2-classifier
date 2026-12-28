use crate::{history, state};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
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
pub enum Review {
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

fn group(saved: &history::Saved) -> String {
    let class = saved.class.as_deref().unwrap_or("Unknown");
    match saved.review_category.as_deref() {
        Some("isolated_defence") => format!("{class}: isolated defence rolls"),
        Some("isolated_mana") => "Jewellery: isolated mana rolls".into(),
        Some("low_dps_single_modifier") => "Weapons: low DPS with one strong modifier".into(),
        Some("few_affixes") => format!("{class}: fewer than four affixes"),
        _ => format!("{class}: {}", saved.rule),
    }
}

pub struct Assessment {
    source: Source,
    verdict: Verdict,
    pub review: Option<Review>,
}

impl Assessment {
    pub fn valuable(&self) -> bool {
        matches!(
            self.verdict,
            Verdict::Equip | Verdict::Keep | Verdict::Craft | Verdict::Sell
        )
    }
}

pub fn effective() -> io::Result<HashMap<String, Assessment>> {
    let mut effective = HashMap::<String, Assessment>::new();
    state::for_each("feedback", |number, record: Record| {
        let row = record.feedback;
        let Some(source) = row.source else {
            eprintln!("Skipping invalid feedback line {number}: missing source");
            return Ok(());
        };
        // Append order resolves same-source corrections even within a single second.
        if source == Source::User
            || effective
                .get(&row.id)
                .is_none_or(|a| a.source == Source::Ai)
        {
            effective.insert(
                row.id,
                Assessment {
                    source,
                    verdict: row.verdict,
                    review: row.review,
                },
            );
        }
        Ok(())
    })?;

    Ok(effective)
}

pub fn stats(since: Option<u64>, mut out: impl Write) -> io::Result<()> {
    let mut effective = effective()?;
    let mut total = 0usize;
    let mut unnecessary = 0usize;
    let mut justified = 0usize;
    let mut uncertain = 0usize;
    let mut unlabelled = 0usize;
    let mut valuable = 0usize;
    let mut groups = BTreeMap::new();
    let selection = history::Selection { since, rule: None };
    selection.for_each(|_, saved| {
        if saved.action != poe2_classifier::Action::Review {
            return Ok(());
        }
        let Some(assessment) = saved.id.as_ref().and_then(|id| effective.remove(id)) else {
            return Ok(());
        };
        total += 1;
        match assessment.review {
            Some(Review::Unnecessary) => {
                unnecessary += 1;
                *groups.entry(group(&saved)).or_insert(0usize) += 1;
            }
            Some(Review::Justified) => justified += 1,
            Some(Review::Uncertain) => uncertain += 1,
            None => unlabelled += 1,
        }
        if assessment.valuable() {
            valuable += 1;
        }
        Ok(())
    })?;
    writeln!(out, "Reviewed items: {total}")?;
    for (label, n) in [
        ("Unnecessary reviews", unnecessary),
        ("Justified reviews", justified),
        ("Uncertain reviews", uncertain),
        ("Unlabelled reviews", unlabelled),
        ("Valuable items", valuable),
    ] {
        let percent = 100.0 * n as f64 / total.max(1) as f64;
        writeln!(out, "{label}: {n} ({percent:.1}%)")?;
    }
    if !groups.is_empty() {
        writeln!(out, "\nMost unnecessary reviews:")?;
        let mut rows: Vec<_> = groups.into_iter().collect();
        rows.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for (group, count) in rows {
            writeln!(out, "{count:>6}  {group}")?;
        }
    }
    Ok(())
}
