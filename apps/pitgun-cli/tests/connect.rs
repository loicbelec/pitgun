#![cfg(unix)]

use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, process::Command};

#[test]
fn modes_are_explicit_and_credentials_are_never_printed() {
    let path = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .unwrap();
    let token = "private-test-value".repeat(3);
    let config = serde_json::json!({
        "schema": "pitgun.local-mcp-runner-connection/v1",
        "url": "http://127.0.0.1:5315/mcp", "token": token,
        "identity": {"provider":"mcp-reference", "label":"test-runner"}
    });
    write!(file, "{config}").unwrap();
    let run = |flags: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_pitgun"))
            .arg("connect")
            .args(flags)
            .arg("--config")
            .arg(&path)
            .output()
            .unwrap();
        for data in [&output.stdout, &output.stderr] {
            assert!(!String::from_utf8_lossy(data).contains(&token));
        }
        output
    };
    assert!(!run(&[]).status.success());
    for flags in [
        &["--once"][..],
        &["--check", "--reference"],
        &["--check", "--once"],
        &["--ollama"],
        &["--reference", "--ollama"],
        &["--check", "--ollama"],
        &["--check-model", "--ollama"],
        &["--pair", "test"],
        &["--pair-staging", "mistral:7b"],
        &["--list-models"],
        &["--check-model"],
        &["--reference", "--check-model"],
    ] {
        assert!(!run(flags).status.success());
    }
    let valid = run(&["--check"]);
    assert!(valid.status.success());
    assert!(String::from_utf8(valid.stdout)
        .unwrap()
        .contains("Offline check only"));
    write!(file, "{token}").unwrap();
    assert!(!run(&["--check"]).status.success());
    fs::remove_file(path).unwrap();
}
