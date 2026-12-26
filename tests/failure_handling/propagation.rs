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
