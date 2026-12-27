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

#[test]
fn implicit_remote_pairing_needs_a_terminal_and_never_accepts_a_piped_legacy_code() {
    let output = Command::new(env!("CARGO_BIN_EXE_pitgun"))
        .arg("connect")
        .env_remove("PITGUN_MCP_LOCAL_PORT")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        output.stdout.is_empty(),
        "A piped invocation must omit the banner"
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("non-interactive"));
    let output = Command::new(env!("CARGO_BIN_EXE_pitgun"))
        .args(["connect", "--staging"])
        .env("PITGUN_MCP_LOCAL_PORT", "5316")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Unset PITGUN_MCP_LOCAL_PORT"));
}

#[test]
fn profile_commands_are_exclusive_and_diagnostic_alias_is_visible() {
    let run = |flags: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_pitgun"))
            .arg("connect")
            .args(flags)
            .output()
            .unwrap()
    };
    let help = run(&["--help"]);
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout).unwrap();
    for command in [
        "mechanic",
        "doctor",
        "init",
        "models",
        "enable",
        "disable",
        "status",
        "credentials",
        "--verbose",
        "--local",
        "--staging",
        "--production",
    ] {
        assert!(text.contains(command));
    }
    assert_eq!(
        run(&["mechanic", "--help"]).stdout,
        run(&["doctor", "--help"]).stdout
    );
    for flags in [
        &["--pair", "one", "mechanic"][..],
        &["--list-models", "status"],
        &["--verbose", "--check", "--config", "unused"],
        &["--pair-staging", "mistral:7b", "--pair", "one"],
        &["credentials", "status", "unknown"],
        &["enable"],
    ] {
        assert_eq!(run(flags).status.code(), Some(2), "{flags:?}");
    }
}

#[test]
fn local_deny_applies_to_file_preflight_and_execution_before_network() {
    use std::os::unix::fs::DirBuilderExt;
    let home = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let dir = home.join(".pitgun");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .unwrap();
    let private = |name: &str, value: &str| {
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(dir.join(name))
            .unwrap()
            .write_all(value.as_bytes())
            .unwrap();
    };
    let digest = format!("sha256:{}", "a".repeat(64));
    let token = "private-test-value".repeat(3);
    private("runner",&serde_json::json!({
        "schema":"pitgun.local-mcp-runner-connection/v1","url":"http://127.0.0.1:5315/mcp","token":token,
        "identity":{"provider":"ollama-local","label":"one:1","modelDigest":digest}
    }).to_string());
    let profile = format!(
        r#"# Test inventory
version = 1
[providers.ollama]
enabled = true
[execution]
max_concurrent_inferences = 1
[[models]]
provider = "ollama"
model = "one:1"
digest = "{digest}"
enabled = true
"#
    );
    private("connect.toml", &profile);
    let run = |flags: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_pitgun"))
            .env("HOME", &home)
            .current_dir(&dir)
            .arg("connect")
            .args(flags)
            .output()
            .unwrap();
        for data in [&output.stdout, &output.stderr] {
            assert!(!String::from_utf8_lossy(data).contains(&token));
        }
        output
    };
    assert!(!run(&["init"]).status.success());
    assert!(run(&["disable", "one:1"]).status.success());
    assert!(fs::read_to_string(dir.join("connect.toml"))
        .unwrap()
        .contains("# Test inventory"));
    assert!(run(&["--config", "runner", "--check"]).status.success());
    for flags in [
        &["--config", "runner", "--check-model"][..],
        &["--verbose", "--config", "runner", "--ollama", "--once"],
    ] {
        let output = run(flags);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("Model not enabled"));
    }
    fs::remove_dir_all(home).unwrap();
}
