use super::bindings::Shadowed;
use std::collections::HashSet;
use syn::visit::Visit;
use syn::{Expr, Ident, Stmt};

type Names = HashSet<Ident>;

/* WHY: 後続の文で同じ結果を返すことが確認できる場合に限り、参照による観測と判断する。 */
pub(super) fn after_each_statement(block: &syn::Block) -> Vec<Names> {
    let mut later = Names::new();
    let mut states = Vec::with_capacity(block.stmts.len());
    for stmt in block.stmts.iter().rev() {
        states.push(later.clone());
        match stmt {
            Stmt::Local(local) => {
                Shadowed(&mut later).visit_pat(&local.pat);
                if let Some(init) = &local.init {
                    record(&mut later, &init.expr, false);
                }
            }
            Stmt::Expr(expr, semi) => record(&mut later, expr, semi.is_none()),
            _ => {}
        }
    }
    states
}

fn record(later: &mut Names, expr: &Expr, tail: bool) {
    let source = match expr {
        Expr::Try(node) => &node.expr,
        Expr::Return(ret) => {
            later.clear();
            let Some(value) = &ret.expr else { return };
            value
        }
        Expr::Assign(assign) => {
            if let Some(name) = variable(&assign.left) {
                later.remove(name);
            }
            return;
        }
        _ if tail => expr,
        _ => return,
    };
    if let Some(name) = variable(source) {
        later.insert(name.clone());
    }
}

fn variable(expr: &Expr) -> Option<&Ident> {
    match expr {
        Expr::Path(path) => path.path.get_ident(),
        Expr::Paren(inner) => variable(&inner.expr),
        Expr::Try(inner) => variable(&inner.expr),
        Expr::MethodCall(call) if call.method == "map_err" => variable(&call.receiver),
        _ => None,
    }
}

pub(super) fn observes(expr: &Expr, later: &Names) -> bool {
    let source = match expr {
        Expr::Let(cond) => return observes(&cond.expr, later),
        Expr::Reference(reference) => &reference.expr,
        Expr::MethodCall(call)
            if matches!(
                call.method.to_string().as_str(),
                "as_ref" | "as_mut" | "is_err" | "is_ok"
            ) =>
        {
            &call.receiver
        }
        _ => return false,
    };
    variable(source).is_some_and(|name| later.contains(name))
}

pub(super) fn exits(expr: &Expr) -> bool {
    match expr {
        Expr::Block(block) => block_exits(&block.block),
        Expr::Paren(inner) => exits(&inner.expr),
        Expr::Return(_) => true,
        _ => false,
    }
}

pub(super) fn block_exits(block: &syn::Block) -> bool {
    matches!(block.stmts.last(), Some(Stmt::Expr(expr, _)) if exits(expr))
}
