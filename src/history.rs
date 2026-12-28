use poe2_classifier::{Action, Catalogue, Classification, Item, Profile, Rules, classify_using};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn path() -> io::Result<PathBuf> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let root = absolute("XDG_STATE_HOME")
        .or_else(|| absolute("HOME").map(|p| p.join(".local/state")))
        .ok_or_else(|| io::Error::other("set XDG_STATE_HOME or HOME to an absolute directory"))?;
    Ok(root.join("poe2-classifier/history.jsonl"))
}

fn unix_seconds() -> io::Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs())
}

#[derive(Serialize)]
struct Record<'a> {
    timestamp: u64,
    version: &'static str,
    catalogue_updated: u64,
    profile: Option<&'a str>,
    rules: Option<&'a str>,
    text: &'a str,
    class: &'a str,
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
    let path = path()?;
    let mut dir = DirBuilder::new();
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
        dir.mode(0o700);
        options.mode(0o600);
        if let Ok(meta) = std::fs::symlink_metadata(&path)
            && (!meta.is_file() || meta.permissions().mode() & 0o077 != 0)
        {
            return Err(io::Error::other(format!(
                "{} must be a private regular file",
                path.display()
            )));
        }
    }
    dir.recursive(true).create(path.parent().unwrap())?;
    let mut file = options.read(true).append(true).create(true).open(path)?;
    file.lock()?;
    // Keep an interrupted final record separate from the next successful append.
    if file.metadata()?.len() > 0 {
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        file.read_exact(&mut last)?;
        if last[0] != b'\n' {
            file.write_all(b"\n")?;
        }
    }
    let timestamp = unix_seconds()?;
    for (item, result) in items.iter().zip(results) {
        let mut line = serde_json::to_vec(&Record {
            timestamp,
            version: env!("CARGO_PKG_VERSION"),
            catalogue_updated: catalogue.updated_unix,
            profile: profile.as_deref(),
            rules: rules.as_deref(),
            text: &item.text,
            class: &item.class,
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
    since: Option<u64>,
    /// Select items by their original rule ID, e.g. review.unmatched.
    #[arg(long)]
    rule: Option<String>,
}

fn duration(value: &str) -> Result<u64, &'static str> {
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
struct Saved {
    id: Option<String>,
    timestamp: u64,
    profile: Option<String>,
    rules: Option<String>,
    text: String,
    name: String,
    action: Action,
    rule: String,
    reasons: Vec<String>,
}

impl Selection {
    fn for_each(&self, mut visit: impl FnMut(usize, Saved) -> io::Result<()>) -> io::Result<()> {
        let file = match File::open(path()?) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        // Snapshot the append-only log without blocking writers while printing.
        file.lock_shared()?;
        let len = file.metadata()?.len();
        file.unlock()?;
        let cutoff = unix_seconds()?.saturating_sub(self.since.unwrap_or(u64::MAX));
        for (index, line) in BufReader::new(file.take(len)).split(b'\n').enumerate() {
            let number = index + 1;
            let line = line?;
            let Some(saved) = str::from_utf8(&line)
                .ok()
                .and_then(|s| serde_json::from_str::<Saved>(s).ok())
            else {
                eprintln!("Skipping invalid history line {number}");
                continue;
            };
            if saved.timestamp >= cutoff && self.rule.as_ref().is_none_or(|r| *r == saved.rule) {
                visit(number, saved)?;
            }
        }
        Ok(())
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
    selection.for_each(|number, saved| {
        let results = classify_using(&saved.text, catalogue, rules, profile);
        let [current] = results.as_slice() else {
            eprintln!("Skipping history line {number}: expected one item");
            return Ok(());
        };
        total += 1;
        before += usize::from(saved.action == Action::Review);
        after += usize::from(current.action == Action::Review);
        if current.action != saved.action {
            changed += 1;
            left_review += usize::from(saved.action == Action::Review);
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
    writeln!(out, "Left REVIEW: {left_review}")
}
