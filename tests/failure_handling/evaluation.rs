use super::lint;

fn diagnostics(body: &str) -> usize {
    let read = "let result = fs::read(path);";
    let observe =
        r#"let status = match &result { Ok(_) => "ok", Err(_) => "failed" }; log(status);"#;
    lint(&format!("{read} {observe} {body}")).len()
}

#[test]
fn propagation_in_eager_operands_reaches_the_caller() {
    for body in [
        "let count = result?.len();",
        "return Ok(result?.len());",
        "Ok(use_data(&result?))",
        "let _ = (other(), result.map_err(convert)?);",
        "let _ = [result?];",
        "let _ = Record { bytes: result? };",
        "let _ = result?[0] as usize + 1;",
        "let _ = other()[result?.len()];",
        "if result?.is_empty() { log(status); }",
        "if result?.is_empty() || empty() { log(status); }",
        "match result? { data => log(data) }",
        "while !result.as_ref()?.is_empty() { break; }",
        "for item in result? { log(item); }",
        "let n = { let bytes = result?; bytes.len() };",
        "let output = { result }; output.map(convert)",
        "if skip { return result; } Ok(result?.len())",
    ] {
        assert_eq!(diagnostics(body), 0, "{body}");
    }
}

#[test]
fn optional_or_deferred_propagation_is_not_guaranteed() {
    for body in [
        "let _ = enabled && result?.is_empty();",
        "let _ = enabled || result?.is_empty();",
        "let _ = if enabled { result? } else { vec![] };",
        "match flag { true => log(result?), _ => () };",
        "let _ = || Ok(result?.len());",
        "let _ = async { Ok(result?.len()) };",
        "let _ = try { result? };",
        "while enabled { log(result?); }",
        "for _ in items { log(result?); }",
        "consume({ let result = other(); result? });",
        "consume(if skip { return Ok(()) } else { 0 }, result?);",
        "let _ = { if stop { return Ok(()); } result? };",
        "consume({ result = other(); }, result?);",
    ] {
        assert_eq!(diagnostics(body), 1, "{body}");
    }
}

#[test]
fn a_borrowed_preview_is_only_safe_if_the_original_error_is_returned() {
    for preview in [
        "result.as_ref().ok()",
        "result.as_deref().ok()",
        "result.as_ref().map(Vec::len).unwrap_or(0)",
        "result.as_ref().map_err(convert).ok()",
    ] {
        let body = format!("let result = fs::read(path); let preview = {preview}; log(preview);");
        assert!(lint(&format!("{body} result?;")).is_empty(), "{preview}");
        for suffix in [
            "Ok(())",
            "if enabled { result?; }",
            "let result = other(); result",
        ] {
            assert_eq!(lint(&format!("{body} {suffix}")).len(), 1, "{preview}");
        }
    }
}

#[test]
fn later_operands_only_protect_observations_that_reach_them() {
    let inspect = "match &result { Ok(_) => true, Err(_) => false }";
    for (expression, expected) in [
        ("consume(INSPECT, result?)", 0),
        ("consume(INSPECT, other(result?.len()))", 0),
        ("consume(INSPECT, result.as_ref().ok(), result?)", 0),
        ("log(INSPECT).consume(result?)", 0),
        ("(INSPECT, result?)", 0),
        ("[INSPECT, result?.is_empty()]", 0),
        ("Record { ok: INSPECT, bytes: result? }", 0),
        ("(INSPECT) & result?.is_empty()", 0),
        ("(INSPECT) && result?.is_empty()", 1),
        ("(INSPECT) || result?.is_empty()", 1),
        ("INSPECT; let _ = &&result?.is_empty()", 0),
        ("consume(INSPECT, other?)", 1),
        ("consume(INSPECT, || result?)", 1),
        (
            "consume(INSPECT, { if skip { return Ok(()); } result? })",
            1,
        ),
        ("consume(INSPECT, { result = other(); }, result?)", 1),
        ("consume(INSPECT, { let result = other(); result? })", 1),
    ] {
        let body = expression.replace("INSPECT", inspect);
        if expression.starts_with("(INSPECT)") {
            let block: syn::Block = syn::parse_str(&format!("{{ {body}; }}")).unwrap();
            assert!(matches!(
                &block.stmts[..],
                [syn::Stmt::Expr(syn::Expr::Binary(_), _)]
            ));
        }
        let source = format!("let result = fs::read(path); {body};");
        assert_eq!(lint(&source).len(), expected, "{body}");
    }
}

#[test]
fn exhaustive_paths_preserve_the_same_input_error() {
    for branch in [
        "if flag { result.map(a) } else { result.map(b) }",
        "if flag { result? } else { result.map(b)? };",
        "if flag { return result; } else { return result.map(b); }",
        "if a { result } else if b { result.map(b) } else { result }",
        "let out = if flag { result } else { result.map(a) }; out?",
        "match flag { true => result.map(a), false => result.map(b) }",
        "match mode { A => result, B => result, C => result }",
        "match mode { A if ready => result, _ => result.map(convert) }",
        "match flag { true => { let x = result; x }, _ => result }",
    ] {
        assert_eq!(diagnostics(branch), 0, "{branch}");
    }
}

#[test]
fn a_missing_path_or_different_binding_cannot_prove_propagation() {
    for branch in [
        "if flag { result?; }",
        "if flag { Ok(()) } else { result.map(b) }",
        "if let Some(result) = cached { result } else { result }",
        "if flag { let result = other(); result } else { result }",
        "if flag { if skip { return Ok(()); } result } else { result }",
        "if { result = other(); flag } { result } else { result }",
        "if flag { result } else { result }; Ok(())",
        "match flag { true => result, _ => other() }",
        "match cached { Some(result) => result, None => result }",
        "match flag { true => result, _ => result }; Ok(())",
        "match flag { true if skip => Ok(()), _ => result }",
    ] {
        assert_eq!(diagnostics(branch), 1, "{branch}");
    }
}
