use katana_ast_lint::config::KalConfig;
use katana_ast_lint::rules::locales::LocaleAudit;
use katana_ast_lint::{KatanaAstLint, Violation};
use std::fs;

fn lint(body: &str) -> Vec<Violation> {
    let temp = tempfile::tempdir().unwrap();
    let tests = temp.path().join("tests");
    fs::create_dir(&tests).unwrap();
    fs::write(tests.join("helper.rs"), format!("fn read() {{\n{body}\n}}")).unwrap();
    KatanaAstLint::with_config(KalConfig {
        source_roots: vec![temp.path().to_owned()],
        ..Default::default()
    })
    .violations()
}

#[test]
fn detects_lost_io_parse_and_panic_errors_in_test_helpers() {
    for body in [
        "std::fs::read_to_string(path).unwrap_or_default();",
        "fs::read(path).ok();",
        "read_to_string(path).unwrap_or_default();",
        "let input = fs::read(path); input.unwrap_or_default();",
        "if let Ok(data) = load() { data } else { Vec::new() };",
        "if read().is_err() { return Ok(()); }",
        "entries.filter_map(Result::ok).collect::<Vec<_>>();",
        "reader.read_to_end(&mut buf).unwrap_or(0);",
        "serde_json::from_slice::<Model>(bytes).unwrap_or_else(|_| Model::default());",
        "text.parse::<u32>().unwrap_or(0);",
        "std::panic::catch_unwind(job).ok();",
        "match load() { Ok(x) => x, Err(_) => Vec::new() };",
        "let Ok(value) = load() else { return Ok(()); };",
        "if let Err(_) = save() {}",
        "let _ = std::fs::write(path, value);",
    ] {
        let found = lint(body);
        assert_eq!(found.len(), 1, "{body}: {found:?}");
        assert_eq!(found[0].line, 2);
        assert!(found[0].message.contains("error"), "{body}: {found:?}");
    }
}

#[test]
fn preserves_optional_defaults_and_error_propagation() {
    for body in [
        "let a = opts.name.unwrap_or_default();",
        "let input = fs::read(path); let input = opts.name; input.unwrap_or_default();",
        "if read().is_err() { return Err(Broken); }",
        "if let Ok(data) = load() { data } else { return Err(Missing); };",
        "if let Err(e) = save() { cleanup(); return Err(e); }",
        "let a = std::fs::read(path).map_err(LoadError::Io)?;",
        "if let Err(error) = save() { return Err(error); }",
        "let Ok(value) = load() else { return Err(Missing); };",
        "match load() { Ok(x) => x, Err(e) => return Err(e.into()) };",
        "match read() { Err(Error::NotFound) => Vec::new(), other => other? };",
        "match read() { Err(e) if e.kind() == NotFound => Vec::new(), other => other? };",
        "let s = \"std::fs::read(path).ok()\";",
        "std::panic::catch_unwind(job).unwrap_or_else(|e| std::panic::resume_unwind(e));",
    ] {
        assert!(lint(body).is_empty(), "{body}");
    }
}

#[test]
fn broken_locales_produce_errors_instead_of_empty_audits() {
    let dir = tempfile::tempdir().unwrap();
    let en = dir.path().join("en.json");
    fs::write(&en, "{").unwrap();
    assert!(!LocaleAudit::lint_duplicate_values_within_file(&en).is_empty());
    assert!(!LocaleAudit::lint_unused_keys(dir.path(), dir.path()).is_empty());
}

#[test]
fn attributes_are_validated_at_their_own_location() {
    use katana_ast_lint::rules::ProhibitedAttributesOps;
    for (code, message) in [
        ("#[allow(dead_code, =)] fn f() {}", "Invalid allow"),
        ("impl T { #[allow(dead_code)] fn f() {} }", "dead_code"),
        ("#![allow(dead_code)]", "dead_code"),
    ] {
        let ast = syn::parse_file(code).unwrap();
        let result = ProhibitedAttributesOps::lint(std::path::Path::new("test.rs"), &ast);
        assert_eq!(result.len(), 1, "{code}");
        assert!(result[0].message.contains(message));
        assert_eq!(result[0].line, 1);
        assert!(result[0].column > 0);
    }
}

#[test]
fn tracks_results_across_scopes_without_leaking_shadowed_names() {
    for body in [
        "if enabled { input.unwrap_or_default(); }",
        "let f = move || input.ok();",
        "let f = || { input.unwrap_or_default() };",
        "{ let input = opts.data; input.unwrap_or_default(); } input.ok();",
        "let f = |input| input.unwrap_or_default(); input.ok();",
        "if let Some(input) = opts.data { input.unwrap_or_default(); } else { input.ok(); }",
        "let input = input.map_err(convert); input.ok();",
        "match read() { Err(e) if e.kind() == NotFound => Vec::new(), Err(_) => Vec::new(), Ok(v) => v };",
    ] {
        let violations = lint(&format!("let input = fs::read(path); {body}"));
        assert_eq!(violations.len(), 1, "{body} {violations:?}");
    }
}

#[test]
fn distinguishes_pattern_bindings_from_captured_results() {
    for body in [
        "let f = |input: Option<_>| input.unwrap_or_default();",
        "let f = |(input, _)| { input.unwrap_or_default() };",
        "if let Some(input) = opts.data { input.unwrap_or_default(); }",
        "for input in options { input.unwrap_or_default(); }",
        "while let Some(input) = options.next() { input.unwrap_or_default(); }",
        "match opts { Some(input) => input.unwrap_or_default(), _ => Vec::new() };",
        "fn other(input: Option<_>) { input.unwrap_or_default(); }",
        "let (input, _) = opts; input.unwrap_or_default();",
        "let _: () = { let value = fs::read(path); }; let value = opts.data; value.unwrap_or_default();",
    ] {
        let violations = lint(&format!("let input = fs::read(path); {body}"));
        assert!(violations.is_empty(), "{body} {violations:?}");
    }
}

#[path = "failure_handling/propagation.rs"]
mod propagation;

#[test]
fn distinguishes_refutable_bindings_from_catch_all_patterns() {
    for (pat, count) in [
        ("e @ Error::NotFound", 0),
        ("e @ Error::Io(_)", 0),
        ("e @ (Error::Gone | Error::NotFound)", 0),
        ("e @ _", 1),
        ("(e)", 1),
        ("ref e", 1),
    ] {
        let body = format!("match load() {{ Err({pat}) => Vec::new(), other => other? }};");
        assert_eq!(lint(&body).len(), count, "{pat}");
    }
}

#[path = "failure_handling/evaluation.rs"]
mod evaluation;

#[test]
fn type_annotations_and_parentheses_preserve_the_binding_semantics() {
    for body in [
        "let _: std::io::Result<()> = std::fs::write(path, bytes);",
        "let ((_)): std::io::Result<_> = std::fs::read(path);",
        "let (input): std::io::Result<_> = fs::read(path); input.ok();",
        "let (Ok(value)): Result<_, _> = load() else { return Ok(()); };",
        "match load() { (Err(_)) => Vec::new(), Ok(x) => x };",
    ] {
        assert_eq!(lint(body).len(), 1, "{body}");
    }
    for body in [
        "let _: () = std::fs::write(path, bytes)?;",
        "let (input): std::io::Result<_> = fs::read(path); input?;",
        "let (Ok(value)): Result<_, _> = load() else { return Err(Missing); };",
        "match load() { (Err(Specific(_))) => Vec::new(), other => other? };",
    ] {
        assert!(lint(body).is_empty(), "{body}");
    }
}
