use super::{Names, Shadowed, variable};
use syn::visit::{self, Visit};
use syn::{Expr, Stmt};

pub(super) fn retain_guaranteed(stmt: &Stmt, later: &mut Names) {
    if !later.is_empty() {
        Exits::new(later).visit_stmt(stmt);
    }
}

pub(super) fn retain_expression(expr: &Expr, later: &mut Names) {
    if !later.is_empty() {
        Exits::new(later).visit_expr(expr);
    }
}

struct Exits<'a> {
    later: &'a mut Names,
    visible: Names,
    loops: usize,
}

impl<'a> Exits<'a> {
    fn new(later: &'a mut Names) -> Self {
        Self {
            visible: later.clone(),
            later,
            loops: 0,
        }
    }

    fn invalidate_assignment(&mut self, target: &Expr) {
        match target {
            Expr::Tuple(tuple) => {
                for target in &tuple.elems {
                    self.invalidate_assignment(target);
                }
            }
            Expr::Array(array) => {
                for target in &array.elems {
                    self.invalidate_assignment(target);
                }
            }
            Expr::Struct(record) => {
                for field in &record.fields {
                    self.invalidate_assignment(&field.expr);
                }
            }
            Expr::Paren(inner) => self.invalidate_assignment(&inner.expr),
            _ => {
                if let Some(name) = variable(target)
                    && self.visible.contains(name)
                {
                    self.later.remove(name);
                }
            }
        }
    }

    fn scoped(&mut self, visit: impl FnOnce(&mut Self)) {
        let outer = self.visible.clone();
        visit(self);
        self.visible = outer;
    }
}

impl<'ast> Visit<'ast> for Exits<'_> {
    fn visit_item(&mut self, _: &'ast syn::Item) {}

    fn visit_block(&mut self, block: &'ast syn::Block) {
        self.scoped(|v| visit::visit_block(v, block));
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        visit::visit_local(self, local);
        Shadowed(&mut self.visible).visit_pat(&local.pat);
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        self.scoped(|v| {
            Shadowed(&mut v.visible).visit_pat(&arm.pat);
            visit::visit_arm(v, arm);
        });
    }

    fn visit_expr_let(&mut self, cond: &'ast syn::ExprLet) {
        visit::visit_expr_let(self, cond);
        Shadowed(&mut self.visible).visit_pat(&cond.pat);
    }

    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        self.scoped(|v| {
            v.visit_expr(&node.cond);
            v.visit_block(&node.then_branch);
        });
        if let Some((_, other)) = &node.else_branch {
            self.visit_expr(other);
        }
    }

    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        self.visit_expr(&node.expr);
        Shadowed(&mut self.visible).visit_pat(&node.pat);
        self.visit_block(&node.body);
    }

    fn visit_expr(&mut self, expr: &'ast Expr) {
        if self.later.is_empty() {
            return;
        }
        match expr {
            /* WHY: 別の本体からの return は現在のブロックを終了しない。 */
            Expr::Closure(_) | Expr::Async(_) | Expr::Const(_) => {}
            Expr::Return(ret) => {
                let returned = ret.expr.as_deref().and_then(variable);
                self.later
                    .retain(|name| self.visible.contains(name) && Some(name) == returned);
            }
            Expr::Break(exit) if exit.label.is_some() || self.loops == 0 => self.later.clear(),
            Expr::Continue(exit) if exit.label.is_some() || self.loops == 0 => self.later.clear(),
            Expr::Loop(_) | Expr::ForLoop(_) | Expr::While(_) => {
                self.loops += 1;
                self.scoped(|v| visit::visit_expr(v, expr));
                self.loops -= 1;
            }
            Expr::Assign(node) => {
                self.invalidate_assignment(&node.left);
                self.visit_expr(&node.right);
            }
            _ => visit::visit_expr(self, expr),
        }
    }
}
