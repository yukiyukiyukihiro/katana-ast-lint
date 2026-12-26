use super::lint;

#[test]
fn diagnostics_do_not_consume_a_result_that_is_propagated() {
    for body in [
        "let status = match &result { Ok(_) => \"ok\", Err(_) => \"failed\" }; log(status); let data = result?;",
        "let ok = match result.as_ref() { Ok(_) => true, Err(_) => false }; log(ok); result.map_err(convert)?;",
        "let ok = if result.is_err() { false } else { true }; log(ok); return result;",
        "let msg = if let Err(_) = &result { \"bad\" } else { \"ok\" }; log(msg); result",
    ] {
        assert!(lint(body).is_empty(), "{body}");
    }
}

#[test]
fn borrowing_cannot_hide_an_early_return_or_a_lost_error() {
    for body in [
        "match &result { Err(_) => return Ok(()), Ok(_) => () }; result?;",
        "if result.is_err() { return Ok(()); } result?;",
        "match &result { Ok(v) => v.clone(), Err(_) => Vec::new() }",
        "let a = match &result { Ok(v) => v.clone(), Err(_) => Vec::new() }; let result = other(); result?;",
        "match &fs::read(path) { Ok(v) => v.clone(), Err(_) => Vec::new() }",
    ] {
        assert_eq!(lint(body).len(), 1, "{body}");
    }
}

fn inspect(intervening: &str) -> usize {
    lint(&format!(
        "let result = fs::read(path);
         let value = match &result {{ Ok(v) => v.clone(), Err(_) => Vec::new() }};
         {intervening}
         result"
    ))
    .len()
}

#[test]
fn a_later_return_cannot_justify_a_successful_exit_on_another_path() {
    for branch in [
        "if skip { return Ok(value); }",
        "if skip { let result = Ok(value); return result; }",
        "if let Some(result) = cached { return result; }",
        "match cached { Some(result) => return result, _ => log() };",
        "match mode { Fast => return Ok(value), _ => log() };",
        "let Some(key) = key else { return Ok(value) };",
        "let note = if skip { return Ok(value) } else { 1 };",
        "while enabled { if skip { return Ok(value); } }",
        "if skip { break; }",
        "if skip { continue; }",
    ] {
        assert_eq!(inspect(branch), 1, "{branch}");
    }
}

#[test]
fn non_exiting_branches_and_returns_in_separate_bodies_preserve_propagation() {
    for branch in [
        "if enabled { log(&value); }",
        "if enabled { let result = value; log(result); }",
        "if let Some(result) = cached { log(result); } else { return result; }",
        "for item in items { if item { break; } }",
        "if skip { return result; }",
        "let f = || { return Ok(value); };",
        "let future = async { return Ok(value); };",
        "fn other() { return Ok(()); }",
    ] {
        assert_eq!(inspect(branch), 0, "{branch}");
    }
}

#[test]
fn replacement_does_not_propagate_the_preceding_result() {
    for statement in [
        "let result = FALLBACK;",
        "let result: Result<_, _> = FALLBACK;",
        "let (result, n) = (FALLBACK, 2);",
        "result = FALLBACK;",
        "(result, n) = (FALLBACK, 2);",
    ] {
        let replacement = statement.replace(
            "FALLBACK",
            "match &result { Ok(v) => Ok(v.clone()), Err(_) => Ok(Vec::new()) }",
        );
        let body = format!("let mut result = fs::read(path); {replacement} result");
        assert_eq!(lint(&body).len(), 1, "{body}");
    }
}

#[test]
fn initializer_can_propagate_the_previous_binding_before_replacement() {
    let body = "let result = fs::read(path);
        let status = match &result { Ok(_) => true, Err(_) => false };
        let result = result?; log(status); Ok(result)";
    assert!(lint(body).is_empty());
}

#[test]
fn nested_observations_inherit_only_guarantees_for_visible_bindings() {
    let diagnostic = "match &result { Ok(_) => \"ok\", Err(_) => \"failed\" }";
    for (scope, count) in [
        ("{ INSPECT }", 0),
        ("{ { INSPECT } }", 0),
        ("{ let result = other(); INSPECT }", 1),
        ("{ log(INSPECT); let result = other(); inspect(result) }", 0),
        ("{ let s = INSPECT; if skip { return Ok(s); } s }", 1),
        (
            "if let Some(result) = cached { INSPECT } else { INSPECT }",
            1,
        ),
        (
            "match cached { Some(result) => INSPECT, None => INSPECT }",
            1,
        ),
        ("async { INSPECT }", 1),
        ("|| { INSPECT }", 1),
    ] {
        let expr = scope.replace("INSPECT", diagnostic);
        let source =
            format!("let result = fs::read(path); let status = {expr}; log(status); result?;");
        assert_eq!(lint(&source).len(), count, "{scope}");
    }
}

#[test]
fn a_block_tail_is_only_forwarded_when_its_value_is_propagated() {
    let block = "{ match &result { Ok(_) => (), Err(_) => () }; result }";
    for (context, expected) in [
        ("let _ = BLOCK;", 1),
        ("let _ = { BLOCK };", 1),
        ("drop(BLOCK);", 1),
        ("BLOCK;", 1),
        ("let ignored = BLOCK; Ok(())", 1),
        ("let _ = if enabled { BLOCK } else { other() };", 1),
        ("BLOCK", 0),
        ("return BLOCK;", 0),
        ("BLOCK?;", 0),
        ("let out = BLOCK; out?", 0),
        ("let out = BLOCK; out", 0),
        ("if enabled { BLOCK } else { other() }", 0),
        ("match kind { A => BLOCK, B => other() }", 0),
    ] {
        let value = context.replace("BLOCK", block);
        let source = format!("let result = fs::read(path); {value}");
        assert_eq!(lint(&source).len(), expected, "{context}");
    }
}

#[test]
fn error_preserving_methods_keep_the_source_result() {
    let read = "let result = fs::read(path);";
    let observe =
        r#"let status = match &result { Ok(_) => "ok", Err(_) => "failed" }; log(status);"#;
    for method in [
        "map(|bytes| bytes.len())",
        "map_err(convert)",
        "inspect(log)",
        "inspect_err(report).map(convert)",
        "and_then(parse)",
        "as_ref().map(Vec::len)",
        "as_deref().map_err(convert)",
    ] {
        for expr in [
            format!("{observe} result.{method}"),
            format!("{observe} return result.{method};"),
            format!("{observe} result.{method}?;"),
            format!("{{ {observe} result }}.{method}"),
        ] {
            assert!(lint(&format!("{read} {expr}")).is_empty(), "{expr}");
        }
        let discarded = format!("{read} result.{method}.unwrap_or_default();");
        assert_eq!(lint(&discarded).len(), 1, "{discarded}");
    }
    for recovery in ["or_else(recover)", "or(Ok(vec![]))", "map_or(0, size)"] {
        let body = format!("{read} {observe} result.{recovery}");
        assert_eq!(lint(&body).len(), 1, "{body}");
    }
}
