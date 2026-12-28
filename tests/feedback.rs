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
    let result = run(tmp, &["--json", "--text", text]);
    let items: Vec<Value> = serde_json::from_str(&result).unwrap();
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
