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
