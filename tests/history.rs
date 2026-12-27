use serde_json::Value;
use std::fs;
use std::process::Command;
use tempfile::TempDir;

const REAL: &str = include_str!("fixtures/real.txt");
const RING: &str = include_str!("fixtures/weak-ring.txt");
const LOG: &str = "poe2-classifier/history.jsonl";

fn command(tmp: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_poe2-classifier"));
    cmd.env_remove("XDG_DATA_HOME")
        .env("HOME", tmp.path())
        .env("XDG_STATE_HOME", tmp.path());
    cmd
}

#[test]
fn log_captures_each_decision_and_original_item_across_invocations() {
    let tmp = tempfile::tempdir().unwrap();
    let input = format!("ignore this\n{REAL}\n\n{RING}\n\n{RING}\n\nignore this");
    let output = command(&tmp)
        .args(["--json", "--text", &input])
        .output()
        .unwrap();
    assert!(output.status.success() && output.stderr.is_empty());
    let decisions: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    let second = command(&tmp)
        .args([
            "--text",
            RING,
            "--profile",
            "examples/profile.toml",
            "--rules",
            "config/rules.toml",
        ])
        .output()
        .unwrap();
    assert!(second.status.success() && second.stderr.is_empty());
    let log = tmp.path().join(LOG);
    let data = fs::read_to_string(&log).unwrap();
    assert!(!data.contains("ignore this"));
    let rows: Vec<Value> = data
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 5);
    assert_eq!(decisions.len(), 4);
    for (row, decision) in rows.iter().zip(&decisions) {
        assert!(row["timestamp"].as_u64().unwrap() > 0);
        assert_eq!(row["version"], env!("CARGO_PKG_VERSION"));
        assert!(row["profile"].is_null());
        assert!(!decision.as_object().unwrap().contains_key("text"));
        for (key, value) in decision.as_object().unwrap() {
            assert_eq!(&row[key], value);
        }
        assert_eq!(
            row["text"].as_str().unwrap().matches("Item Class:").count(),
            1
        );
    }
    assert_eq!(rows[0]["class"], "Bows");
    assert_eq!(rows[0]["level"], 65);
    assert_eq!(rows[2]["text"], rows[3]["text"]);
    assert_eq!(rows[4]["profile"], "examples/profile.toml");
    assert_eq!(rows[4]["rules"], "config/rules.toml");
    assert_eq!(rows[4]["rule"], "profile.match");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [log.as_path(), log.parent().unwrap()] {
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
    }
}

#[test]
#[cfg(unix)]
fn non_utf8_profile_path_does_not_prevent_logging() {
    use std::os::unix::ffi::OsStrExt;
    let tmp = tempfile::tempdir().unwrap();
    let profile = tmp
        .path()
        .join(std::ffi::OsStr::from_bytes(b"test-\xff.toml"));
    fs::copy("examples/profile.toml", &profile).unwrap();
    let output = command(&tmp)
        .args(["--text", RING, "--profile"])
        .arg(&profile)
        .output()
        .unwrap();
    assert!(output.status.success() && output.stderr.is_empty());
    let row: Value = serde_json::from_slice(&fs::read(tmp.path().join(LOG)).unwrap()).unwrap();
    assert_eq!(row["profile"], profile.to_string_lossy().as_ref());
    assert_eq!(row["rule"], "profile.match");
}

#[test]
fn only_classifications_are_logged_and_io_failures_do_not_change_stdout() {
    let tmp = tempfile::tempdir().unwrap();
    for args in [
        vec!["--text", "ignore me"],
        vec!["--data-version"],
        vec!["--no-history", "--text", REAL],
    ] {
        assert!(command(&tmp).args(args).output().unwrap().status.success());
    }
    assert!(!tmp.path().join(LOG).exists());
    let classify = || {
        command(&tmp)
            .env("XDG_STATE_HOME", "relative")
            .args(["--json", "--text", REAL])
            .output()
            .unwrap()
    };
    let first = classify();
    assert!(first.status.success() && first.stderr.is_empty());
    let log = tmp.path().join(".local/state").join(LOG);
    assert!(log.is_file());
    fs::remove_file(&log).unwrap();
    fs::create_dir(&log).unwrap();
    let second = classify();
    assert!(second.status.success());
    assert_eq!(first.stdout, second.stdout);
    assert!(String::from_utf8_lossy(&second.stderr).contains("Could not save classifier history"));
}
