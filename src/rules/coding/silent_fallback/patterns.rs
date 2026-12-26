use std::collections::HashSet;
use syn::{Expr, Pat, Stmt};

pub(super) fn binding(pat: &Pat) -> &Pat {
    match pat {
        Pat::Type(typed) => binding(&typed.pat),
        Pat::Paren(group) => binding(&group.pat),
        _ => pat,
    }
}

pub(super) fn result_pattern(pat: &Pat, variant: &str) -> bool {
    /* WHY: syn 3 は条件付きの分岐を Pat::Guard で包むため、直接のタプルパターンだけを扱う。 */
    matches!(binding(pat), Pat::TupleStruct(tuple)
        if tuple.path.segments.last().is_some_and(|seg| seg.ident == variant)
            && (variant == "Ok" || tuple.elems.first().is_some_and(catches_all)))
}

fn catches_all(pat: &Pat) -> bool {
    match binding(pat) {
        Pat::Wild(_) | Pat::Rest(_) => true,
        Pat::Ident(id) => id.subpat.as_ref().is_none_or(|(_, pat)| catches_all(pat)),
        Pat::Or(choice) => choice.cases.iter().any(catches_all),
        _ => false,
    }
}

fn named_call(call: &syn::ExprCall, names: &[&str]) -> bool {
    let Expr::Path(path) = call.func.as_ref() else {
        return false;
    };
    let name = path
        .path
        .segments
        .iter()
        .map(|s| s.ident.to_string())
        .collect::<Vec<_>>()
        .join("::");
    names
        .iter()
        .any(|target| name == *target || name.ends_with(&format!("::{target}")))
}

const FALLIBLE_CALLS: &[&str] = &[
    "fs::read",
    "read_to_string",
    "fs::read_dir",
    "fs::write",
    "File::open",
    "File::create",
    "serde_json::from_str",
    "serde_json::from_reader",
    "serde_json::from_slice",
    "toml::from_str",
    "syn::parse_file",
    "catch_unwind",
];

/* WHY: 入力の Err を成功に変えない変換は、失敗の由来と返却先を同じ規則で追跡する。 */
pub(super) fn preserves_error(call: &syn::ExprMethodCall) -> bool {
    matches!(
        call.method.to_string().as_str(),
        "map"
            | "map_err"
            | "inspect"
            | "inspect_err"
            | "and_then"
            | "and"
            | "as_ref"
            | "as_mut"
            | "as_deref"
            | "as_deref_mut"
            | "copied"
            | "cloned"
            | "flatten"
    )
}

pub(super) fn fallible_call(expr: &Expr, bindings: &HashSet<syn::Ident>) -> bool {
    match expr {
        Expr::Call(call) => named_call(call, FALLIBLE_CALLS),
        Expr::Path(path) => path
            .path
            .get_ident()
            .is_some_and(|id| bindings.contains(id)),
        Expr::MethodCall(call)
            if matches!(
                call.method.to_string().as_str(),
                "parse" | "read_to_end" | "read_to_string" | "read_exact" | "write_all"
            ) =>
        {
            true
        }
        Expr::MethodCall(call) if preserves_error(call) => fallible_call(&call.receiver, bindings),
        Expr::Paren(inner) => fallible_call(&inner.expr, bindings),
        Expr::Await(inner) => fallible_call(&inner.base, bindings),
        _ => false,
    }
}

pub(super) fn drops_errors(call: &syn::ExprMethodCall) -> bool {
    if call.method != "filter_map" && call.method != "flat_map" {
        return false;
    }
    let Some(Expr::Path(path)) = call.args.first() else {
        return false;
    };
    let mut parts = path.path.segments.iter().rev();
    parts.next().is_some_and(|p| p.ident == "ok")
        && parts.next().is_some_and(|p| p.ident == "Result")
}

pub(super) fn silent_branch(node: &syn::ExprIf, observed: bool) -> bool {
    let discards_then = match node.cond.as_ref() {
        Expr::Let(cond) if result_pattern(&cond.pat, "Err") => true,
        Expr::Let(cond) if result_pattern(&cond.pat, "Ok") => false,
        Expr::MethodCall(call) if call.method == "is_err" => true,
        Expr::MethodCall(call) if call.method == "is_ok" => false,
        _ => return false,
    };
    if discards_then {
        silent_block(&node.then_branch)
            && (!observed || super::propagation::block_exits(&node.then_branch))
    } else {
        node.else_branch.as_ref().is_some_and(|(_, branch)| {
            default_value(branch) && (!observed || super::propagation::exits(branch))
        })
    }
}

fn silent_block(block: &syn::Block) -> bool {
    match block.stmts.as_slice() {
        [] => true,
        [Stmt::Expr(expr, _)] => default_value(expr),
        _ => false,
    }
}

pub(super) fn default_value(expr: &Expr) -> bool {
    match expr {
        Expr::Block(block) => silent_block(&block.block),
        Expr::Return(ret) => ret.expr.as_deref().is_none_or(default_value),
        Expr::Paren(inner) => default_value(&inner.expr),
        Expr::Tuple(tuple) => tuple.elems.is_empty(),
        Expr::Array(array) => array.elems.is_empty(),
        Expr::Path(path) => path.path.is_ident("None"),
        Expr::Lit(_) => true,
        Expr::Macro(mac) => mac.mac.path.is_ident("vec") && mac.mac.tokens.is_empty(),
        Expr::Call(call) if named_call(call, &["Ok", "Some"]) => {
            call.args.first().is_some_and(default_value)
        }
        Expr::Call(call) => {
            call.args.is_empty()
                && named_call(
                    call,
                    &[
                        "default",
                        "Vec::new",
                        "String::new",
                        "HashMap::new",
                        "HashSet::new",
                    ],
                )
        }
        _ => false,
    }
}
