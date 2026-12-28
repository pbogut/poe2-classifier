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

fn run(tmp: &TempDir, args: &[&str]) -> String {
    let output = command(tmp).args(args).output().unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn replay_compares_against_explicit_settings_without_rewriting_history() {
    let tmp = tempfile::tempdir().unwrap();
    let log = tmp.path().join(LOG);
    assert!(run(&tmp, &["replay"]).contains("Replayed: 0"));
    assert!(!log.exists());
    let strict = tmp.path().join("strict.toml");
    fs::write(
        &strict,
        include_str!("../config/rules.toml")
            .replace("review_by_value = true", "")
            .replace("max_attack_dps = 100", "max_attack_dps = 90"),
    )
    .unwrap();
    let settings = [
        "--rules",
        strict.to_str().unwrap(),
        "--profile",
        "examples/profile.toml",
    ];
    let batch = format!("{REAL}\n{RING}");
    run(&tmp, &[&["--text", &batch][..], &settings].concat());
    let original = fs::read(&log).unwrap();
    let same = run(&tmp, &[&["replay"][..], &settings].concat());
    assert!(same.contains("Replayed: 3\nChanged actions: 0\nREVIEW: 3 -> 3"));
    assert!(!same.contains("Item Class:"));
    fs::remove_file(strict).unwrap();
    let replay = run(&tmp, &["replay", "--since", "2w"]);
    assert!(replay.contains("#1 · REVIEW -> VENDOR · Crackling Greatbow"));
    assert!(
        replay.contains("Was: 92.95 raw DPS exceeds the disposal limit of 90 [review.unmatched]")
    );
    assert!(replay.contains("[value.low]"));
    assert!(replay.contains("#3 · REVIEW -> DISENCHANT · Ash Spiral"));
    assert!(replay.contains("Original profile: examples/profile.toml"));
    assert!(replay.contains("Replayed: 3\nChanged actions: 2\nREVIEW: 3 -> 1\nLeft REVIEW: 2"));
    assert_eq!(replay.matches("Item Class:").count(), 2);
    assert!(!replay.contains("Temple Tablet"));
    let filtered = run(&tmp, &["replay", "--rule", "profile.match"]);
    assert!(filtered.contains("Replayed: 1\nChanged actions: 1"));
    assert!(!filtered.contains("Greatbow"));
    assert_eq!(original, fs::read(log).unwrap());
}

#[test]
fn replay_counts_new_reviews_and_skips_records_without_a_single_item() {
    let tmp = tempfile::tempdir().unwrap();
    run(&tmp, &["--text", RING]);
    let log = tmp.path().join(LOG);
    let original = fs::read_to_string(&log).unwrap();
    let mut row: Value = serde_json::from_str(&original).unwrap();
    row["text"] = REAL.into();
    fs::write(&log, format!("{row}\n{original}")).unwrap();
    let output = command(&tmp)
        .args(["replay", "--profile", "examples/profile.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Skipping history line 1"));
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("DISENCHANT -> REVIEW · Ash Spiral"));
    assert!(report.contains("Replayed: 1\nChanged actions: 1\nREVIEW: 0 -> 1\nLeft REVIEW: 0"));
}

#[test]
fn history_counts_occurrences_and_inspects_one_rule_without_writing() {
    let tmp = tempfile::tempdir().unwrap();
    let log = tmp.path().join(LOG);
    assert!(run(&tmp, &["history"]).contains("Total items: 0"));
    assert!(!log.exists());
    let input = format!("{REAL}\n{REAL}\nItem Class: Boots\nRarity:");
    run(&tmp, &["--text", &input]);
    let before = fs::read(&log).unwrap();
    let summary = run(&tmp, &["history", "--since", "7d"]);
    assert!(summary.contains("Total items: 5"));
    assert!(summary.contains("REVIEW: 2 (40.0%)"));
    assert!(summary.contains("INVALID: 1 (20.0%)"));
    assert!(summary.contains("VENDOR: 2 (40.0%)"));
    assert!(summary.contains("2  protected.tablet"));
    assert!(!summary.contains("Item Class:"));
    let details = run(&tmp, &["history", "--rule", "protected.tablet"]);
    let row: Value = serde_json::from_slice(before.split(|&b| b == b'\n').nth(1).unwrap()).unwrap();
    assert!(details.contains(row["id"].as_str().unwrap()));
    assert!(details.contains("Total items: 2"));
    assert!(details.contains("#2 · REVIEW · Temple Tablet · Protected tablet"));
    assert_eq!(details.matches("Item Class: Tablet").count(), 2);
    assert!(!details.contains("Greatbow"));
    assert_eq!(before, fs::read(&log).unwrap());
}

#[test]
fn history_and_replay_still_read_decisions_without_ids() {
    let tmp = tempfile::tempdir().unwrap();
    run(&tmp, &["--text", RING]);
    let log = tmp.path().join(LOG);
    let mut row: Value = serde_json::from_slice(&fs::read(&log).unwrap()).unwrap();
    row.as_object_mut().unwrap().remove("id").unwrap();
    fs::write(&log, format!("{row}\n")).unwrap();
    assert!(
        run(&tmp, &["history", "--rule", row["rule"].as_str().unwrap()]).contains("Ash Spiral")
    );
    assert!(run(&tmp, &["replay"]).contains("Replayed: 1"));
    assert_eq!(fs::read_to_string(log).unwrap(), format!("{row}\n"));
}

#[test]
fn since_excludes_old_items_and_damaged_lines_do_not_hide_later_records() {
    let tmp = tempfile::tempdir().unwrap();
    run(&tmp, &["--text", RING]);
    let log = tmp.path().join(LOG);
    let mut row: Value = serde_json::from_slice(&fs::read(&log).unwrap()).unwrap();
    row["timestamp"] = 1.into();
    row["version"] = "broken".into();
    let mut damaged = row.to_string().into_bytes();
    let offset = row.to_string().find("broken").unwrap();
    damaged[offset] = 0xff;
    fs::write(
        &log,
        [
            format!("{row}\n").as_bytes(),
            &damaged,
            b"\n{\"timestamp\":",
        ]
        .concat(),
    )
    .unwrap();
    run(&tmp, &["--text", REAL]);
    let output = command(&tmp)
        .args(["history", "--since", "12h"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Total items: 2"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Skipping invalid history line 2"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Skipping invalid history line 3"));
    let all = command(&tmp).arg("history").output().unwrap();
    assert!(String::from_utf8_lossy(&all.stdout).contains("Total items: 3"));
}

#[test]
fn history_rejects_bad_durations_and_conflicting_classification_options() {
    let tmp = tempfile::tempdir().unwrap();
    for since in ["0d", "7", "-1d", "18446744073709551615w", "bad"] {
        assert!(
            !command(&tmp)
                .args(["history", "--since", since])
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    for option in ["--update", "--data-version", "--json"] {
        assert!(
            !command(&tmp)
                .args([option, "history"])
                .output()
                .unwrap()
                .status
                .success()
        );
    }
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
    let ids: std::collections::HashSet<_> = rows
        .iter()
        .map(|r| r["id"].as_str().unwrap().parse::<ulid::Ulid>().unwrap())
        .collect();
    assert_eq!(ids.len(), rows.len());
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
    let decisions = |bytes: &[u8]| {
        let mut rows: Vec<Value> = serde_json::from_slice(bytes).unwrap();
        for row in &mut rows {
            assert!(row["id"].take().is_string());
        }
        rows
    };
    assert_eq!(decisions(&first.stdout), decisions(&second.stdout));
    assert!(String::from_utf8_lossy(&second.stderr).contains("Could not save classifier history"));
}
