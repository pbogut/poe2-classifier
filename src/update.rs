use poe2_classifier::Catalogue;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{env, fs, io};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn path() -> Option<PathBuf> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let root =
        absolute("XDG_DATA_HOME").or_else(|| absolute("HOME").map(|p| p.join(".local/share")))?;
    Some(root.join("poe2-classifier/catalogue.json"))
}

pub fn load(path: Option<&Path>) -> Cow<'static, Catalogue> {
    if let Some(path) = path {
        match fs::read(path) {
            Ok(bytes) => match Catalogue::decode(&bytes) {
                Ok(data) => return Cow::Owned(data),
                Err(e) => eprintln!("Ignoring invalid local catalogue: {e}"),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => eprintln!("Cannot read local catalogue: {e}"),
        }
    }
    Cow::Borrowed(Catalogue::bundled())
}

fn download(file: &str) -> Result<(Vec<u8>, String)> {
    let url = format!("https://repoe-fork.github.io/poe2/{file}.json");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut response = agent.get(&url).call()?;
    if !response.status().is_success() {
        return Err(format!("{url}: {}", response.status()).into());
    }
    let version = response
        .headers()
        .get("last-modified")
        .or_else(|| response.headers().get("etag"))
        .ok_or("missing RePoE source version")?
        .to_str()?
        .to_owned();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()?;
    Ok((bytes, version))
}

fn install(path: &Path, bases: (Vec<u8>, String), mods: (Vec<u8>, String)) -> Result<Catalogue> {
    let updated = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();
    let data = Catalogue::from_sources(&bases.0, &mods.0, [bases.1, mods.1], updated)?;
    let dir = path.parent().ok_or("no data directory")?;
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    let bytes = serde_json::to_vec(&data)?;
    use std::io::Write;
    file.write_all(&bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(data)
}

pub fn run() -> Result<()> {
    let path = path().ok_or("set XDG_DATA_HOME or HOME to an absolute directory")?;
    let data = install(&path, download("base_items")?, download("mods")?)?;
    println!("Updated {}", path.display());
    version(&data, "local");
    Ok(())
}

pub fn version(data: &Catalogue, location: &str) {
    println!("RePoE (PoE2), {location}, catalogue format {}", data.format);
    println!("Base items: {} ({})", data.sources[0], data.bases.len());
    println!("Modifiers: {} ({})", data.sources[1], data.modifiers.len());
    println!("Updated (Unix seconds): {}", data.updated_unix);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_downloads_preserve_the_old_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("catalogue.json");
        let original = include_bytes!("../data/catalogue.json");
        fs::write(&path, original).unwrap();
        for bad in ["<html>", "{}", r#"{"item": {}}"#] {
            let source = (bad.as_bytes().to_vec(), "test".into());
            assert!(install(&path, source.clone(), source).is_err());
            assert_eq!(fs::read(&path).unwrap(), original);
        }
        assert!(matches!(load(Some(&path)), Cow::Owned(_)));
        fs::write(&path, b"{}").unwrap();
        assert!(matches!(load(Some(&path)), Cow::Borrowed(_)));
    }
}
