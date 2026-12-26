use std::{fs, process::Command};
use tempfile::TempDir;

fn check(source: &str, config: &str) -> std::process::Output {
    let root = TempDir::new().unwrap();
    fs::create_dir(root.path().join("src")).unwrap();
    fs::create_dir(root.path().join("tests")).unwrap();
    fs::write(root.path().join("src/lib.rs"), source).unwrap();
    fs::write(root.path().join("kal.json"), config).unwrap();
    fs::write(root.path().join("Cargo.toml"), "[workspace]\n").unwrap();
    Command::new(env!("CARGO_BIN_EXE_kal"))
        .current_dir(root.path())
        .env_remove("KAL_CONFIG_PATH")
        .arg("check")
        .output()
        .unwrap()
}

#[test]
fn repository_rejects_four_levels_and_accepts_three() {
    let config = include_str!("../kal.json");
    let shallow = "fn f() { if a { if b { if c { run(); } } } }";
    let deep = "fn f() { if a { if b { if c { if d { run(); } } } } }";
    assert_eq!(check(shallow, config).status.code(), Some(0));
    let result = check(deep, config);
    assert_eq!(result.status.code(), Some(1));
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains("[Error]"));
    assert!(stdout.contains("Nesting depth 4 exceeds 3 levels"));
}

#[test]
fn rejected_legacy_fields_cannot_change_the_check_result() {
    for rule in [
        serde_json::json!({"severity":"warning", "expires_at":"2099-01-01"}),
        serde_json::json!({"allow":[{"path":"lib.rs","reason":"test","expires_at":"2099-01-01"}]}),
    ] {
        let config = serde_json::json!({"rules":{"file-length":rule}});
        let result = check(&"\n".repeat(201), &config.to_string());
        assert_eq!(result.status.code(), Some(2));
        assert!(
            String::from_utf8(result.stderr)
                .unwrap()
                .contains("expires_at")
        );
    }
}

#[test]
fn strict_rules_cannot_be_downgraded_to_warnings() {
    let config = serde_json::json!({"rules":{
        "nesting-depth":{"severity":"warning","threshold":10},
        "file-length":{"severity":"info","threshold":300},
        "silent-fallback":{"severity":"warning"}
    }});
    let source = format!(
        "{}fn f() {{if a {{if b {{if c {{if d {{fs::read(path).ok();}}}}}}}}}}",
        "\n".repeat(200)
    );
    let result = check(&source, &config.to_string());
    assert_eq!(result.status.code(), Some(1));
    let stdout = String::from_utf8(result.stdout).unwrap();
    for id in ["file-length", "nesting-depth", "silent-fallback"] {
        assert!(
            stdout.contains(&format!("Rule: {id}\n  [Error]")),
            "{stdout}"
        );
    }
}

#[test]
fn swallowed_errors_are_fatal_in_the_repository() {
    let result = check(
        "fn read() { std::fs::read(path).unwrap_or_default(); }",
        include_str!("../kal.json"),
    );
    assert_eq!(result.status.code(), Some(1));
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains("Rule: silent-fallback"));
    assert!(stdout.contains("[Error]"));
}
