use super::{Names, analyze_block, branches, control_flow, preserves_error};
use syn::{BinOp, Expr};

use std::iter::once;

type Operand<'a> = (&'a Expr, bool);

fn ordered(expr: &Expr, forward: bool) -> Option<Vec<Operand<'_>>> {
    let inputs = match expr {
        Expr::MethodCall(call) => {
            let receiver = (call.receiver.as_ref(), forward && preserves_error(call));
            once(receiver)
                .chain(call.args.iter().map(|e| (e, false)))
                .collect()
        }
        Expr::Call(call) => once(call.func.as_ref())
            .chain(&call.args)
            .map(|e| (e, false))
            .collect(),
        Expr::Array(array) => array.elems.iter().map(|e| (e, false)).collect(),
        Expr::Tuple(tuple) => tuple.elems.iter().map(|e| (e, false)).collect(),
        Expr::Struct(record) => record
            .fields
            .iter()
            .map(|f| &f.expr)
            .chain(record.rest.as_deref())
            .map(|e| (e, false))
            .collect(),
        Expr::Binary(op) if !matches!(op.op, BinOp::And(_) | BinOp::Or(_)) => {
            vec![(op.left.as_ref(), false), (op.right.as_ref(), false)]
        }
        Expr::Index(index) => vec![(index.expr.as_ref(), false), (index.index.as_ref(), false)],
        _ => return None,
    };
    Some(inputs)
}

/* WHY: 診断位置と先行文で、同じ評価順・早期終了・再代入の判定を使う。 */
fn reverse_scan<'a>(
    later: &mut Names,
    inputs: Vec<Operand<'a>>,
    mut observe: impl FnMut(&'a Expr, bool, &Names),
) {
    for (expr, forward) in inputs.into_iter().rev() {
        control_flow::retain_expression(expr, later);
        observe(expr, forward, later);
        record(later, expr, forward);
    }
}

pub(in super::super) fn operand_states<'a>(
    expr: &'a Expr,
    forward: bool,
    later: &Names,
) -> Option<Vec<(&'a Expr, bool, Names)>> {
    let inputs = ordered(expr, forward)?;
    let mut states = Vec::with_capacity(inputs.len());
    reverse_scan(&mut later.clone(), inputs, |expr, forward, names| {
        states.push((expr, forward, names.clone()));
    });
    states.reverse();
    Some(states)
}

pub(super) fn record(later: &mut Names, expr: &Expr, forward: bool) {
    match expr {
        Expr::Path(path) if forward => {
            if let Some(name) = path.path.get_ident() {
                later.insert(name.clone());
            }
        }
        Expr::Return(ret) => {
            later.clear();
            if let Some(value) = &ret.expr {
                record(later, value, true);
            }
        }
        Expr::Try(inner) => record(later, &inner.expr, true),
        Expr::Paren(inner) => record(later, &inner.expr, forward),
        Expr::Group(inner) => record(later, &inner.expr, forward),
        Expr::If(node) => branches::conditional(later, node, forward),
        Expr::Match(node) => branches::selection(later, node, forward),
        Expr::Block(inner) => {
            let (_, sources) = analyze_block(&inner.block, Names::new(), forward);
            later.extend(sources);
        }
        _ => match ordered(expr, forward) {
            Some(inputs) => reverse_scan(later, inputs, |_, _, _| {}),
            None => record_input(later, expr),
        },
    }
}

/* WHY: ループで必ず評価するのは入力側。クロージャや async、try の本体は別の伝播先を持つ。 */
fn record_input(later: &mut Names, expr: &Expr) {
    let input = match expr {
        Expr::Binary(op) => &op.left,
        Expr::Let(binding) => &binding.expr,
        Expr::While(node) => &node.cond,
        Expr::ForLoop(node) => &node.expr,
        Expr::Assign(node) => &node.right,
        Expr::Reference(node) => &node.expr,
        Expr::Unary(node) => &node.expr,
        Expr::Field(node) => &node.base,
        Expr::Cast(node) => &node.expr,
        Expr::Await(node) => &node.base,
        _ => return,
    };
    record(later, input, false);
}
