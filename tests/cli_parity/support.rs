use std::fs;
use std::process::Command;
use std::sync::Mutex;

// プロセス全体の作業ディレクトリを変更する間は、他のテストとの競合を防ぐ。
static CWD_MUTEX: Mutex<()> = Mutex::new(());

fn get_kal_path() -> String {
    env!("CARGO_BIN_EXE_kal").to_string()
}

pub(super) fn write_minimal_workspace(dir: &std::path::Path, name: &str, lib_rs: &str) {
    let src = dir.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("lib.rs"), lib_rs).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        format!(
            r#"
[package]
name = "{name}"
version = "0.1.0"
edition = "2024"

[workspace]
"#
        ),
    )
    .unwrap();
}

pub(super) fn run_cli(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(get_kal_path())
        .args(args)
        .current_dir(dir)
        .output()
        .expect("failed to execute process")
}

pub(super) fn with_cwd_locked<T>(dir: &std::path::Path, f: impl FnOnce() -> T) -> T {
    let _guard = CWD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());

    let original_dir = std::env::current_dir().unwrap();
    std::env::set_current_dir(dir).unwrap();

    let value = f();

    std::env::set_current_dir(original_dir).unwrap();
    value
}

pub(super) fn api_violations(dir: &std::path::Path) -> Vec<katana_ast_lint::Violation> {
    with_cwd_locked(dir, || {
        katana_ast_lint::KatanaAstLint::try_from_workspace()
            .expect("API runner should resolve workspace")
            .violations()
    })
}

fn hint_for_rule(rule_id: &str) -> &'static str {
    katana_ast_lint::rules::RULE_CATALOG
        .iter()
        .find(|r| r.id == rule_id)
        .map(|r| r.hint)
        .unwrap_or("Check the documentation for remediation guidance.")
}

pub(super) fn expected_text_output(
    rule_id: &str,
    violations: &[katana_ast_lint::Violation],
) -> String {
    let hint = hint_for_rule(rule_id);

    let mut msg =
        katana_ast_lint::utils::ViolationReporterOps::format_violations(rule_id, violations);
    msg.push('\n');
    msg.push_str(&format!("Fix: {hint}\n"));
    msg.push_str("Details: See docs/quality-gates.md\n");

    format!("{msg}\n")
}
