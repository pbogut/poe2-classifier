use std::io::Write;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_poe2-classifier");
const REAL: &str = include_str!("fixtures/real.txt");

fn command() -> Command {
    let mut cmd = Command::new(BIN);
    cmd.env_remove("XDG_DATA_HOME")
        .env_remove("XDG_STATE_HOME")
        .env_remove("HOME");
    cmd
}

#[test]
fn text_and_stdin_produce_the_same_array() {
    let mut child = command()
        .args(["--no-history", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(REAL.as_bytes())
        .unwrap();
    let piped = child.wait_with_output().unwrap();
    let arg = command()
        .args(["--json", "--text", &format!("--------\n{REAL}")])
        .output()
        .unwrap();
    assert!(piped.status.success() && arg.status.success());
    let mut piped_items: Vec<serde_json::Value> = serde_json::from_slice(&piped.stdout).unwrap();
    let mut items: Vec<serde_json::Value> = serde_json::from_slice(&arg.stdout).unwrap();
    for (a, b) in piped_items.iter_mut().zip(&mut items) {
        assert!(a["id"].is_string() && b["id"].is_string());
        assert_ne!(a["id"].take(), b["id"].take());
    }
    assert_eq!(piped_items, items);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["stats"]["dps"], 92.95);
    assert_eq!(items[1]["action"], "REVIEW");
}

#[test]
fn no_items_is_an_empty_batch() {
    let output = command()
        .args(["--json", "--text", "ignore me"])
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"[]\n");
    assert!(output.stderr.is_empty());
}

#[test]
fn incomplete_items_report_the_first_problem_in_the_original_batch() {
    let bow = REAL.split("\n\n").next().unwrap();
    let invalid = bow
        .replace("Item Level: 65", "Sockets: X\nItem Level: oops")
        .replace("Tier: 7", "Tier: ?");
    let batch = format!("{bow}\n\n{invalid}").replace('\n', "\r\n");
    let expected = r#"Invalid or unsupported item property on line 34: "Sockets: X""#;
    for json in [true, false] {
        let mut cmd = command();
        if json {
            cmd.arg("--json");
        }
        let output = cmd
            .args(["--no-history", "--text", &batch])
            .output()
            .unwrap();
        assert!(output.status.success() && output.stderr.is_empty());
        if json {
            let rows: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(rows[1]["action"], "INVALID");
            assert_eq!(rows[1]["rule"], "protected.incomplete");
            assert_eq!(rows[1]["reasons"][0], expected);
            assert_eq!(rows[1]["stats"]["suffixes"], 1);
        } else {
            assert!(String::from_utf8_lossy(&output.stdout).contains(expected));
        }
    }
}

#[test]
fn offline_data_version_and_invalid_cache() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("poe2-classifier");
    let output = command()
        .env("XDG_DATA_HOME", tmp.path())
        .arg("--data-version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("embedded"));
    assert!(!dir.exists());
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("catalogue.json");
    std::fs::write(&path, "broken").unwrap();
    let output = command()
        .env("XDG_DATA_HOME", tmp.path())
        .args(["--json", "--text", REAL])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "broken");
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid local catalogue"));
    assert!(serde_json::from_slice::<Vec<serde_json::Value>>(&output.stdout).is_ok());
}

#[test]
fn update_is_exclusive() {
    let output = command().args(["--update", "--json"]).output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}

#[test]
fn profile_is_opt_in_and_bad_configuration_stops_classification() {
    let ring = include_str!("fixtures/weak-ring.txt");
    let plain = command().args(["--text", ring]).output().unwrap();
    assert!(String::from_utf8_lossy(&plain.stdout).starts_with("DISENCHANT · Ash Spiral"));
    let custom = command()
        .args([
            "--text",
            ring,
            "--json",
            "--profile",
            "examples/profile.toml",
            "--rules",
            "config/rules.toml",
        ])
        .output()
        .unwrap();
    let items: Vec<serde_json::Value> = serde_json::from_slice(&custom.stdout).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["action"], "REVIEW");
    assert_eq!(items[0]["rule"], "profile.match");
    for (flag, path) in [
        ("--profile", "config/rules.toml"),
        ("--rules", "examples/profile.toml"),
    ] {
        let output = command()
            .args(["--text", ring, "--json", flag, path])
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}
