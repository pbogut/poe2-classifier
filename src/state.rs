use serde::de::DeserializeOwned;
use std::env;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn path(log: &str) -> io::Result<PathBuf> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let root = absolute("XDG_STATE_HOME")
        .or_else(|| absolute("HOME").map(|p| p.join(".local/state")))
        .ok_or_else(|| io::Error::other("set XDG_STATE_HOME or HOME to an absolute directory"))?;
    Ok(root.join("poe2-classifier").join(format!("{log}.jsonl")))
}

pub fn unix_seconds() -> io::Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs())
}

pub fn writer(log: &str) -> io::Result<File> {
    let path = path(log)?;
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
    Ok(file)
}

pub fn for_each<T: DeserializeOwned>(
    log: &str,
    mut visit: impl FnMut(usize, T) -> io::Result<()>,
) -> io::Result<()> {
    let file = match File::open(path(log)?) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    // Snapshot the append-only log without blocking writers while printing.
    file.lock_shared()?;
    let len = file.metadata()?.len();
    file.unlock()?;
    for (index, line) in BufReader::new(file.take(len)).split(b'\n').enumerate() {
        let number = index + 1;
        let line = line?;
        let Some(row) = str::from_utf8(&line)
            .ok()
            .and_then(|s| serde_json::from_str(s).ok())
        else {
            eprintln!("Skipping invalid {log} line {number}");
            continue;
        };
        visit(number, row)?;
    }
    Ok(())
}
