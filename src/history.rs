use crate::{feedback, feedback::Review, state};
use poe2_classifier::{Action, Catalogue, Classification, Item, Profile, Rules, classify_using};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io::{self, Write};
use std::path::Path;

#[derive(Serialize)]
struct Record<'a> {
    timestamp: u64,
    version: &'static str,
    catalogue_updated: u64,
    profile: Option<&'a str>,
    rules: Option<&'a str>,
    text: &'a str,
    class: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    review_category: Option<&'static str>,
    rarity: &'a str,
    level: Option<u8>,
    #[serde(flatten)]
    result: &'a Classification,
}

pub fn append(
    items: &[Item],
    results: &[Classification],
    catalogue: &Catalogue,
    profile: Option<&Path>,
    rules: Option<&Path>,
) -> io::Result<()> {
    assert_eq!(items.len(), results.len());
    let profile = profile.map(Path::to_string_lossy);
    let rules = rules.map(Path::to_string_lossy);
    let mut file = state::writer("history")?;
    let timestamp = state::unix_seconds()?;
    for (item, result) in items.iter().zip(results) {
        let mut line = serde_json::to_vec(&Record {
            timestamp,
            version: env!("CARGO_PKG_VERSION"),
            catalogue_updated: catalogue.updated_unix,
            profile: profile.as_deref(),
            rules: rules.as_deref(),
            text: &item.text,
            class: &item.class,
            review_category: result.review_category,
            rarity: &item.rarity,
            level: item.level,
            result,
        })?;
        line.push(b'\n');
        file.write_all(&line)?;
    }
    Ok(())
}

#[derive(clap::Args)]
pub struct Selection {
    /// Include the last N hours, days or weeks, e.g. 12h, 7d or 2w. Defaults to all time.
    #[arg(long, value_parser = duration)]
    pub since: Option<u64>,
    /// Select items by their original rule ID, e.g. review.unmatched.
    #[arg(long)]
    pub rule: Option<String>,
}

pub fn duration(value: &str) -> Result<u64, &'static str> {
    const ERROR: &str = "use a positive duration such as 12h, 7d or 2w";
    let seconds = match value.as_bytes().last() {
        Some(b'h') => 3600,
        Some(b'd') => 86400,
        Some(b'w') => 604800,
        _ => return Err(ERROR),
    };
    value[..value.len() - 1]
        .parse::<u64>()
        .ok()
        .filter(|&n| n > 0)
        .and_then(|n| n.checked_mul(seconds))
        .ok_or(ERROR)
}

#[derive(Deserialize)]
pub struct Saved {
    pub id: Option<String>,
    pub class: Option<String>,
    pub review_category: Option<String>,
    timestamp: u64,
    profile: Option<String>,
    rules: Option<String>,
    text: String,
    name: String,
    pub action: Action,
    pub rule: String,
    reasons: Vec<String>,
}

impl Selection {
    pub fn for_each(
        &self,
        mut visit: impl FnMut(usize, Saved) -> io::Result<()>,
    ) -> io::Result<()> {
        let cutoff = state::unix_seconds()?.saturating_sub(self.since.unwrap_or(u64::MAX));
        state::for_each("history", |number, saved: Saved| {
            if saved.timestamp >= cutoff && self.rule.as_ref().is_none_or(|r| *r == saved.rule) {
                visit(number, saved)?;
            }
            Ok(())
        })
    }
}

pub fn show(selection: &Selection, mut out: impl Write) -> io::Result<()> {
    let mut actions = BTreeMap::new();
    let mut reviews = BTreeMap::new();
    selection.for_each(|number, saved| {
        if selection.rule.is_some() {
            let id = saved
                .id
                .as_ref()
                .map(|id| format!(" · {id}"))
                .unwrap_or_default();
            writeln!(
                out,
                "#{number} · {} · {} · {} [{}]{id}\n{}\n",
                saved.action,
                saved.name,
                saved.reasons.join("; "),
                saved.rule,
                saved.text.trim_end()
            )?;
        }
        *actions.entry(saved.action).or_insert(0usize) += 1;
        if saved.action == Action::Review {
            *reviews.entry(saved.rule).or_insert(0usize) += 1;
        }
        Ok(())
    })?;
    let total: usize = actions.values().sum();
    writeln!(out, "Total items: {total}")?;
    for action in [
        Action::Review,
        Action::Invalid,
        Action::Vendor,
        Action::Disenchant,
        Action::Salvage,
    ] {
        let n = actions.get(&action).copied().unwrap_or_default();
        let percent = 100.0 * n as f64 / total.max(1) as f64;
        writeln!(out, "{action}: {n} ({percent:.1}%)")?;
    }
    if !reviews.is_empty() {
        writeln!(out, "\nReview rules:")?;
        let mut rows: Vec<_> = reviews.into_iter().collect();
        rows.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for (rule, count) in rows {
            writeln!(out, "{count:>6}  {rule}")?;
        }
    }
    Ok(())
}

pub fn replay(
    selection: &Selection,
    catalogue: &Catalogue,
    rules: &Rules,
    profile: &Profile,
    mut out: impl Write,
) -> io::Result<()> {
    let mut total = 0usize;
    let mut changed = 0usize;
    let mut before = 0usize;
    let mut after = 0usize;
    let mut left_review = 0usize;
    let feedback = feedback::effective()?;
    let mut counted = HashSet::new();
    let mut unnecessary = 0;
    let mut avoided = 0;
    let mut justified = 0;
    let mut uncertain = 0;
    let mut unassessed = 0;
    let mut valuable = 0;
    let mut missed = 0;
    let mut invalid = 0;
    let mut valuable_invalid = 0;
    selection.for_each(|number, saved| {
        let results = classify_using(&saved.text, catalogue, rules, profile);
        let [current] = results.as_slice() else {
            eprintln!("Skipping history line {number}: expected one item");
            return Ok(());
        };
        total += 1;
        before += usize::from(saved.action == Action::Review);
        after += usize::from(current.action == Action::Review);
        // Keep the action totals per occurrence, but count feedback once per ID.
        let entry = saved.id.as_ref().and_then(|id| feedback.get_key_value(id));
        let first = entry.is_none_or(|(id, _)| counted.insert(id));
        let label = entry.map(|(_, assessment)| assessment);
        let discard = matches!(
            current.action,
            Action::Vendor | Action::Salvage | Action::Disenchant
        );
        invalid += usize::from(current.action == Action::Invalid);
        if first && label.is_some_and(feedback::Assessment::valuable) {
            valuable += 1;
            if discard {
                missed += 1;
                writeln!(
                    out,
                    "WARNING: #{number} · {} · valuable item marked {}",
                    saved.name, current.action
                )?;
            } else if current.action == Action::Invalid {
                valuable_invalid += 1;
                writeln!(
                    out,
                    "WARNING: #{number} · {} · valuable item could not be verified",
                    saved.name
                )?;
            }
        }
        if first && saved.action == Action::Review {
            match label.and_then(|a| a.review) {
                Some(Review::Unnecessary) => {
                    unnecessary += 1;
                    avoided += usize::from(discard);
                }
                Some(Review::Justified) => justified += usize::from(discard),
                Some(Review::Uncertain) => uncertain += usize::from(discard),
                None => unassessed += usize::from(discard),
            }
        }
        if current.action != saved.action {
            changed += 1;
            left_review += usize::from(saved.action == Action::Review && discard);
            writeln!(
                out,
                "#{number} · {} -> {} · {}",
                saved.action, current.action, saved.name
            )?;
            if let Some(path) = saved.profile {
                writeln!(out, "Original profile: {path}")?;
            }
            if let Some(path) = saved.rules {
                writeln!(out, "Original rules: {path}")?;
            }
            writeln!(out, "Was: {} [{}]", saved.reasons.join("; "), saved.rule)?;
            writeln!(
                out,
                "Now: {} [{}]",
                current.reasons.join("; "),
                current.rule
            )?;
            writeln!(out, "{}\n", saved.text.trim_end())?;
        }
        Ok(())
    })?;
    writeln!(out, "Replayed: {total}")?;
    writeln!(out, "Changed actions: {changed}")?;
    writeln!(out, "REVIEW: {before} -> {after}")?;
    writeln!(out, "Left REVIEW: {left_review}")?;
    writeln!(out, "INVALID: {invalid} ({valuable_invalid} valuable)")?;
    writeln!(out, "Unnecessary reviews avoided: {avoided}/{unnecessary}")?;
    writeln!(out, "Justified reviews removed: {justified}")?;
    writeln!(out, "Uncertain reviews removed: {uncertain}")?;
    writeln!(out, "Reviews removed without assessment: {unassessed}")?;
    writeln!(
        out,
        "Valuable items marked for disposal: {missed}/{valuable}"
    )
}
