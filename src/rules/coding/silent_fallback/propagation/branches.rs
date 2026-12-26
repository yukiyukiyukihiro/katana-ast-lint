use super::{Names, Shadowed, analyze_block, control_flow, evaluation};
use syn::visit::Visit;
use syn::{BinOp, Expr, ExprIf, ExprMatch, Pat};

fn remove_bindings(test: &Expr, names: &mut Names) {
    match test {
        Expr::Let(binding) => Shadowed(names).visit_pat(&binding.pat),
        Expr::Binary(chain) if matches!(chain.op, BinOp::And(_)) => {
            remove_bindings(&chain.left, names);
            remove_bindings(&chain.right, names);
        }
        Expr::Paren(inner) => remove_bindings(&inner.expr, names),
        Expr::Group(inner) => remove_bindings(&inner.expr, names),
        _ => {}
    }
}

/* WHY: 条件の評価で先に終了したり元の変数を上書きしたりする場合は確実な伝播ではない。 */
fn before_test(later: &mut Names, test: &Expr, mut shared: Names) {
    control_flow::retain_expression(test, &mut shared);
    later.extend(shared);
    evaluation::record(later, test, false);
}

pub(super) fn conditional(later: &mut Names, node: &ExprIf, forward: bool) {
    let Some((_, other)) = &node.else_branch else {
        evaluation::record(later, &node.cond, false);
        return;
    };
    let (_, mut shared) = analyze_block(&node.then_branch, Names::new(), forward);
    remove_bindings(&node.cond, &mut shared);
    let mut alternative = Names::new();
    evaluation::record(&mut alternative, other, forward);
    shared.retain(|name| alternative.contains(name));
    before_test(later, &node.cond, shared);
}

pub(super) fn selection(later: &mut Names, node: &ExprMatch, forward: bool) {
    let mut shared = Names::new();
    for (index, arm) in node.arms.iter().enumerate() {
        let mut sources = Names::new();
        evaluation::record(&mut sources, &arm.body, forward);
        Shadowed(&mut sources).visit_pat(&arm.pat);
        if index == 0 {
            shared = sources;
        } else {
            shared.retain(|name| sources.contains(name));
        }
        if let Pat::Guard(guard) = &arm.pat {
            control_flow::retain_expression(&guard.guard, &mut shared);
            remove_bindings(&guard.guard, &mut shared);
        }
        if shared.is_empty() {
            break;
        }
    }
    before_test(later, &node.expr, shared);
}
