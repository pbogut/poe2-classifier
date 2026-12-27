use poe2_classifier::{Catalogue, Classification, Item};
use serde::Serialize;
use std::env;
use std::fs::{DirBuilder, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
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
