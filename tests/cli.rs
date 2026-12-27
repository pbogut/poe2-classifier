use std::io::Write;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_poe2-classifier");
const REAL: &str = include_str!("fixtures/real.txt");

#[test]
fn text_and_stdin_produce_the_same_array() {
    let mut child = Command::new(BIN)
        .arg("--json")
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
    let arg = Command::new(BIN)
        .args(["--json", "--text", &format!("--------\n{REAL}")])
        .output()
        .unwrap();
    assert!(piped.status.success() && arg.status.success());
    assert_eq!(piped.stdout, arg.stdout);
    let items: Vec<serde_json::Value> = serde_json::from_slice(&arg.stdout).unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["stats"]["dps"], 92.95);
    assert_eq!(items[1]["action"], "REVIEW");
}

#[test]
fn no_items_is_an_empty_batch() {
    let output = Command::new(BIN)
        .args(["--json", "--text", "ignore me"])
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"[]\n");
    assert!(output.stderr.is_empty());
}
