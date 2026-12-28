use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

const HISTORY: &str = "poe2-classifier/history.jsonl";
const FEEDBACK: &str = "poe2-classifier/feedback.jsonl";
const TABLET: &str =
    "Item Class: Tablet\nRarity: Normal\nTemple Tablet\n--------\nItem Level: 65\n";

fn command(tmp: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_poe2-classifier"));
    cmd.env_remove("XDG_DATA_HOME")
        .env("HOME", tmp.path())
        .env("XDG_STATE_HOME", tmp.path());
    cmd
}

fn success(output: Output) -> String {
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    String::from_utf8(output.stdout).unwrap()
}

fn run(tmp: &TempDir, args: &[&str]) -> String {
    success(command(tmp).args(args).output().unwrap())
}

fn classify(tmp: &TempDir, text: &str) -> Vec<String> {
    ids(&run(tmp, &["--json", "--text", text]))
}

fn legacy_reviews(tmp: &TempDir, text: &str) -> Vec<String> {
    let path = tmp.path().join("old.toml");
    fs::write(
        &path,
        include_str!("../config/rules.toml").replace("review_by_value = true", ""),
    )
    .unwrap();
    ids(&run(
        tmp,
        &["--json", "--text", text, "--rules", path.to_str().unwrap()],
    ))
}

fn ids(result: &str) -> Vec<String> {
    let items: Vec<Value> = serde_json::from_str(result).unwrap();
    items
        .iter()
        .map(|r| r["id"].as_str().unwrap().into())
        .collect()
}

fn batch(tmp: &TempDir, args: &[&str], input: Value) -> Output {
    let mut child = command(tmp)
        .args(["feedback", "--stdin"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn records_private_feedback_and_corrections_without_changing_history() {
    let tmp = tempfile::tempdir().unwrap();
    let id = &classify(&tmp, TABLET)[0];
    let before = fs::read(tmp.path().join(HISTORY)).unwrap();
    run(
        &tmp,
        &[
            "feedback",
            id,
            "SELL",
            "--source",
            "ai",
            "--price",
            "10.5",
            "--review",
            "justified",
            "--reason",
            "two\nlines",
        ],
    );
    run(&tmp, &["feedback", id, "KEEP"]);
    let path = tmp.path().join(FEEDBACK);
    let log = fs::read_to_string(&path).unwrap();
    let rows: Vec<Value> = log
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0]["timestamp"].as_u64().unwrap() > 0);
    assert_eq!(rows[0]["id"], *id);
    assert_eq!(rows[0]["source"], "ai");
    assert_eq!(rows[0]["verdict"], "SELL");
    assert_eq!(rows[0]["price"], 10.5);
    assert_eq!(rows[0]["reason"], "two\nlines");
    assert_eq!(rows[0]["review"], "justified");
    assert_eq!(rows[1]["source"], "user");
    assert_eq!(rows[1]["verdict"], "KEEP");
    assert_eq!(before, fs::read(tmp.path().join(HISTORY)).unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(
            !command(&tmp)
                .args(["feedback", id, "EQUIP"])
                .output()
                .unwrap()
                .status
                .success()
        );
        assert_eq!(fs::read_to_string(path).unwrap(), log);
    }
}

#[test]
fn records_eight_verdicts_in_input_order_with_one_source() {
    let tmp = tempfile::tempdir().unwrap();
    let ids = classify(&tmp, &TABLET.repeat(8));
    let verdicts = [
        "EQUIP",
        "KEEP",
        "CRAFT",
        "SELL",
        "SALVAGE",
        "DISENCHANT",
        "VENDOR",
        "KEEP",
    ];
    let rows: Vec<_> = ids
        .iter()
        .zip(verdicts)
        .map(|(id, verdict)| json!({"id":id, "verdict":verdict, "review":"uncertain"}))
        .collect();
    assert_eq!(
        success(batch(&tmp, &["--source", "ai"], rows.into())),
        "Recorded feedback: 8\n"
    );
    let log = fs::read_to_string(tmp.path().join(FEEDBACK)).unwrap();
    assert_eq!(log.lines().count(), 8);
    for (i, line) in log.lines().enumerate() {
        let row: Value = serde_json::from_str(line).unwrap();
        assert_eq!(row["id"], ids[i]);
        assert_eq!(row["verdict"], verdicts[i]);
        assert_eq!(row["source"], "ai");
        assert_eq!(row["review"], "uncertain");
    }
}

#[test]
fn rejects_unknown_ids_and_invalid_input_before_any_append() {
    let tmp = tempfile::tempdir().unwrap();
    let id = &classify(&tmp, TABLET)[0];
    let valid = json!({"id":id,"verdict":"SALVAGE"});
    for bad in [
        json!({"id":"missing","verdict":"SELL"}),
        json!({"id":id,"verdict":"REVIEW"}),
        json!({"id":id,"verdict":"SELL","price":-1}),
        json!({"id":id,"verdict":"SELL","review":"bad"}),
        json!({"id":id,"verdict":"SELL","source":"user"}),
        json!({"id":id,"verdict":"SELL","sorce":"ai"}),
    ] {
        let output = batch(&tmp, &["--source", "ai"], json!([valid, bad]));
        assert!(
            !output.status.success() && !output.stderr.is_empty(),
            "{output:?}"
        );
    }
    for args in [
        vec!["feedback", "unknown", "KEEP"],
        vec!["feedback", id, "KEEP", "--stdin"],
        vec!["feedback", id, "EQUIP", "--source", "maybe"],
        vec!["feedback", id, "SELL", "--price", "NaN"],
        vec!["feedback", id, "SELL", "--price", "inf"],
    ] {
        assert!(!command(&tmp).args(args).output().unwrap().status.success());
    }
    assert!(!tmp.path().join(FEEDBACK).exists());
}

#[test]
fn stats_resolve_one_complete_verdict_per_review_with_user_priority() {
    let tmp = tempfile::tempdir().unwrap();
    let input = format!(
        "{}{}",
        TABLET.repeat(5),
        include_str!("fixtures/weak-ring.txt")
    );
    let ids = classify(&tmp, &input);
    let rows = json!([
        {"id":ids[0],"verdict":"SELL","source":"ai","review":"justified"},
        {"id":ids[0],"verdict":"VENDOR","source":"ai","review":"unnecessary"},
        {"id":ids[0],"verdict":"VENDOR","source":"ai","review":"unnecessary"},
        {"id":ids[1],"verdict":"VENDOR","source":"ai","review":"unnecessary"},
        {"id":ids[1],"verdict":"CRAFT","source":"user","review":"justified"},
        {"id":ids[1],"verdict":"SALVAGE","source":"ai","review":"unnecessary"},
        {"id":ids[2],"verdict":"VENDOR","review":"unnecessary"},
        {"id":ids[2],"verdict":"EQUIP"},
        {"id":ids[3],"verdict":"SALVAGE","review":"uncertain"},
        {"id":ids[5],"verdict":"SELL","review":"justified"}
    ]);
    success(batch(&tmp, &[], rows));
    let path = tmp.path().join(FEEDBACK);
    let before = fs::read(&path).unwrap();
    let report = run(&tmp, &["feedback-stats", "--since", "7d"]);
    assert_eq!(
        report,
        "\
Reviewed items: 4
Unnecessary reviews: 1 (25.0%)
Justified reviews: 1 (25.0%)
Uncertain reviews: 1 (25.0%)
Unlabelled reviews: 1 (25.0%)
Valuable items: 2 (50.0%)

Most unnecessary reviews:
     1  Tablet: protected.tablet
"
    );
    assert_eq!(before, fs::read(path).unwrap());
}

#[test]
fn replay_checks_corrected_labels_including_unchanged_disposals() {
    let tmp = tempfile::tempdir().unwrap();
    let ring = include_str!("fixtures/weak-ring.txt");
    let ids = classify(&tmp, &format!("{ring}\n").repeat(6));
    let path = tmp.path().join(HISTORY);
    let mut log = String::new();
    for (i, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
        let mut row: Value = serde_json::from_str(line).unwrap();
        if i < 5 {
            row["action"] = "REVIEW".into();
            row["rule"] = "profile.match".into();
        }
        log.push_str(&format!("{row}\n"));
    }
    let duplicate = log.lines().next().unwrap().to_owned();
    log.push_str(&format!("{duplicate}\n"));
    fs::write(&path, &log).unwrap();
    success(batch(
        &tmp,
        &[],
        json!([
            {"id":ids[0],"verdict":"DISENCHANT","review":"unnecessary"},
            {"id":ids[1],"verdict":"KEEP","review":"justified"},
            {"id":ids[1],"verdict":"DISENCHANT","review":"unnecessary","source":"ai"},
            {"id":ids[2],"verdict":"VENDOR","review":"uncertain"},
            {"id":ids[3],"verdict":"VENDOR"},
            {"id":ids[5],"verdict":"SELL"}
        ]),
    ));
    let report = run(&tmp, &["replay"]);
    assert!(report.contains("Left REVIEW: 6"));
    assert!(report.contains("WARNING: #2"));
    assert!(report.contains("WARNING: #6"));
    assert!(report.contains("Unnecessary reviews avoided: 1/1"));
    assert!(report.contains("Justified reviews removed: 1"));
    assert!(report.contains("Uncertain reviews removed: 1"));
    assert!(report.contains("Reviews removed without assessment: 2"));
    assert!(report.contains("Valuable items marked for disposal: 2/2"));
    let filtered = run(
        &tmp,
        &[
            "replay",
            "--rule",
            "profile.match",
            "--profile",
            "examples/profile.toml",
        ],
    );
    assert!(filtered.contains("Unnecessary reviews avoided: 0/1"));
    assert!(filtered.contains("Valuable items marked for disposal: 0/1"));
    assert_eq!(fs::read_to_string(path).unwrap(), log);
}

#[test]
fn invalid_replays_do_not_count_as_disposals() {
    let tmp = tempfile::tempdir().unwrap();
    let bad = "Item Class: Boots\nRarity: Rare\nNo Base\n--------\n";
    let ids = legacy_reviews(&tmp, &bad.repeat(2));
    success(batch(
        &tmp,
        &[],
        json!([
            {"id":ids[0],"verdict":"SELL","review":"justified"},
            {"id":ids[1],"verdict":"VENDOR","review":"unnecessary"}
        ]),
    ));
    let report = run(&tmp, &["replay"]);
    for line in [
        "WARNING: #1",
        "Left REVIEW: 0",
        "INVALID: 2 (1 valuable)",
        "Unnecessary reviews avoided: 0/1",
        "Justified reviews removed: 0",
        "Valuable items marked for disposal: 0/1",
    ] {
        assert!(report.contains(line), "{report}");
    }
}

#[test]
fn stats_use_classification_time_and_skip_damaged_or_missing_records() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(run(&tmp, &["feedback-stats"]).contains("Reviewed items: 0"));
    assert!(!tmp.path().join("poe2-classifier").exists());
    assert!(
        !command(&tmp)
            .args(["feedback-stats", "--since", "0d"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let ids = classify(&tmp, &TABLET.repeat(2));
    let history = tmp.path().join(HISTORY);
    let log = fs::read_to_string(&history).unwrap();
    let (old, rest) = log.split_once('\n').unwrap();
    let mut old: Value = serde_json::from_str(old).unwrap();
    old["timestamp"] = 1.into();
    let mut legacy = old.clone();
    legacy.as_object_mut().unwrap().remove("id");
    fs::write(&history, format!("{legacy}\n{old}\n{rest}{rest}")).unwrap();
    run(&tmp, &["feedback", &ids[0], "KEEP"]);
    let path = tmp.path().join(FEEDBACK);
    let first = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("{first}{{\"timestamp\":")).unwrap();
    run(&tmp, &["feedback", &ids[1], "SELL"]);
    for (args, count) in [
        (vec!["feedback-stats"], 2),
        (vec!["feedback-stats", "--since", "12h"], 1),
    ] {
        let output = command(&tmp).args(args).output().unwrap();
        assert!(output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("Skipping invalid feedback line 2")
        );
        let report = String::from_utf8(output.stdout).unwrap();
        assert!(report.contains(&format!("Reviewed items: {count}")));
        assert!(report.contains(&format!("Valuable items: {count} (100.0%)")));
    }
}

#[test]
fn unnecessary_reviews_rank_original_patterns_without_matching_reason_text() {
    let tmp = tempfile::tempdir().unwrap();
    let combined = include_str!("fixtures/armour.txt")
        .split("\n\n")
        .next()
        .unwrap();
    let helmet = combined
        .replace("of the Maelstrom\" (Tier: 3)", "of the Storm\" (Tier: 6)")
        .replace("+32(31-35)", "+17(16-20)");
    let ring = include_str!("fixtures/weak-ring.txt")
        .replace("Beryl\" (Tier: 12)", "Teal\" (Tier: 9)")
        .replace("+12(10-14)", "+50(35-54)");
    let bow = include_str!("fixtures/real.txt")
        .split("\n\n")
        .next()
        .unwrap()
        .lines()
        .filter(|s| {
            !s.starts_with("Lightning Damage:")
                && !s.starts_with("{ Prefix")
                && !s.starts_with("Adds ")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .replace("Crackling Greatbow", "Greatbow");
    let short = ring.rsplit_once("{ Suffix").unwrap().0;
    let text = [combined, &helmet, &ring, &bow, &bow, short].join("\n\n");
    let ids = legacy_reviews(&tmp, &text);
    let rows: Vec<_> = ids
        .iter()
        .map(|id| {
            json!({
                "id":id, "verdict":"DISENCHANT", "review":"unnecessary", "reason":"same text"
            })
        })
        .collect();
    success(batch(&tmp, &["--source", "ai"], rows.into()));
    assert!(run(&tmp, &["feedback-stats"]).ends_with(
        "\
Most unnecessary reviews:
     2  Weapons: low DPS with one strong modifier
     1  Helmets: isolated defence rolls
     1  Helmets: review.unmatched
     1  Jewellery: isolated mana rolls
     1  Rings: fewer than four affixes
"
    ));
}

#[test]
fn hybrid_defence_category_is_independent_of_stat_order() {
    let tmp = tempfile::tempdir().unwrap();
    let helmet = "Item Class: Helmets
Rarity: Magic
Chieftain's Warmonger Greathelm
--------
Armour: 439 (augmented)
--------
Item Level: 65
--------
{ Prefix Modifier \"Chieftain's\" (Tier: 2) }";
    let armour = "35(33-38)% increased Armour";
    let mana = "+31(27-32) to maximum Mana";
    let text = format!("{helmet}\n{armour}\n{mana}\n\n{helmet}\n{mana}\n{armour}");
    let ids = legacy_reviews(&tmp, &text);
    for id in ids {
        run(
            &tmp,
            &["feedback", &id, "VENDOR", "--review", "unnecessary"],
        );
    }
    assert!(run(&tmp, &["feedback-stats"]).contains("2  Helmets: isolated defence rolls"));
}
