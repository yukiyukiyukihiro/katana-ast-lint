use super::{Names, analyze_block, control_flow, preserves_error};
use syn::{BinOp, Expr};

/* WHY: 評価順を逆にたどると、先行する引数の早期終了や再代入で後続の伝播を取り消せる。 */
fn operand(later: &mut Names, expr: &Expr, forward: bool) {
    control_flow::retain_expression(expr, later);
    record(later, expr, forward);
}

fn operands<'a>(later: &mut Names, items: impl DoubleEndedIterator<Item = &'a Expr>) {
    for item in items.rev() {
        operand(later, item, false);
    }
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
        Expr::Block(inner) => {
            let (_, sources) = analyze_block(&inner.block, Names::new(), forward);
            later.extend(sources);
        }
        Expr::MethodCall(call) => {
            operands(later, call.args.iter());
            operand(later, &call.receiver, forward && preserves_error(call));
        }
        _ => record_operands(later, expr),
    }
}

fn record_operands(later: &mut Names, expr: &Expr) {
    match expr {
        Expr::Call(call) => {
            operands(later, call.args.iter());
            operand(later, &call.func, false);
        }
        Expr::Array(array) => operands(later, array.elems.iter()),
        Expr::Tuple(tuple) => operands(later, tuple.elems.iter()),
        Expr::Struct(record) => {
            if let Some(base) = &record.rest {
                operand(later, base, false);
            }
            operands(later, record.fields.iter().map(|f| &f.expr));
        }
        Expr::Binary(op) => {
            if !matches!(op.op, BinOp::And(_) | BinOp::Or(_)) {
                operand(later, &op.right, false);
            }
            operand(later, &op.left, false);
        }
        Expr::Index(index) => {
            operand(later, &index.index, false);
            operand(later, &index.expr, false);
        }
        _ => record_input(later, expr),
    }
}

/* WHY: 分岐・ループで必ず評価するのは入力側。クロージャや async、try の本体は別の伝播先を持つ。 */
fn record_input(later: &mut Names, expr: &Expr) {
    let input = match expr {
        Expr::If(branch) => &branch.cond,
        Expr::Match(branch) => &branch.expr,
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
