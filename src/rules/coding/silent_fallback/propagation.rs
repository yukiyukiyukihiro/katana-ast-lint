use super::bindings::Shadowed;
use super::patterns::preserves_error;
use std::collections::HashSet;
use syn::visit::Visit;
use syn::{Expr, Ident, Pat, Stmt};

mod branches;
mod control_flow;
mod evaluation;
pub(super) use evaluation::operand_states;

type Names = HashSet<Ident>;

/* WHY: 後続の文で同じ結果を返すことが確認できる場合に限り、参照による観測と判断する。 */
pub(super) fn initializer_guarantees(
    block: &syn::Block,
    inherited: Names,
    forward: bool,
) -> Vec<(Names, bool)> {
    analyze_block(block, inherited, forward).0
}

fn analyze_block(
    block: &syn::Block,
    inherited: Names,
    forward: bool,
) -> (Vec<(Names, bool)>, Names) {
    let mut later = Names::new();
    let mut states = visible_bindings(block, inherited);
    for (i, (stmt, (names, consumed))) in block.stmts.iter().zip(&mut states).enumerate().rev() {
        *consumed = match stmt {
            Stmt::Local(local) => is_forwarded(&local.pat, &later),
            Stmt::Expr(_, None) => forward && i + 1 == block.stmts.len(),
            _ => false,
        };
        /* WHY: この文で新しく作る値の伝播を、初期化前の同名変数の伝播と混同しない。 */
        control_flow::retain_guaranteed(stmt, &mut later);
        if let Stmt::Local(local) = stmt {
            Shadowed(&mut later).visit_pat(&local.pat);
        }
        names.extend(later.iter().cloned());
        match stmt {
            Stmt::Local(local) => {
                if let Some(init) = &local.init {
                    evaluation::record(&mut later, &init.expr, *consumed);
                }
            }
            Stmt::Expr(expr, _) => evaluation::record(&mut later, expr, *consumed),
            _ => {}
        }
    }
    (states, later)
}

fn visible_bindings(block: &syn::Block, mut inherited: Names) -> Vec<(Names, bool)> {
    let mut states = Vec::with_capacity(block.stmts.len());
    /* WHY: 外側の変数を参照できるのは、そのブロックで別の値を束縛する直前まで。 */
    for stmt in &block.stmts {
        states.push((inherited.clone(), false));
        if let Stmt::Local(local) = stmt {
            Shadowed(&mut inherited).visit_pat(&local.pat);
        }
    }
    states
}

fn is_forwarded(pat: &Pat, later: &Names) -> bool {
    match pat {
        Pat::Ident(binding) => later.contains(&binding.ident),
        Pat::Type(typed) => is_forwarded(&typed.pat, later),
        Pat::Paren(group) => is_forwarded(&group.pat, later),
        _ => false,
    }
}

fn variable(expr: &Expr) -> Option<&Ident> {
    match expr {
        Expr::Path(path) => path.path.get_ident(),
        Expr::Paren(inner) => variable(&inner.expr),
        Expr::Group(inner) => variable(&inner.expr),
        Expr::Try(inner) => variable(&inner.expr),
        Expr::MethodCall(call) if preserves_error(call) => variable(&call.receiver),
        _ => None,
    }
}

pub(super) fn observes(expr: &Expr, later: &Names) -> bool {
    let source = match expr {
        Expr::Let(cond) => return observes(&cond.expr, later),
        Expr::Paren(inner) => return observes(&inner.expr, later),
        Expr::Group(inner) => return observes(&inner.expr, later),
        Expr::Reference(reference) => &reference.expr,
        Expr::MethodCall(call)
            if matches!(
                call.method.to_string().as_str(),
                "as_ref" | "as_mut" | "as_deref" | "as_deref_mut" | "is_err" | "is_ok"
            ) =>
        {
            &call.receiver
        }
        Expr::MethodCall(call) if preserves_error(call) => {
            return observes(&call.receiver, later);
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
