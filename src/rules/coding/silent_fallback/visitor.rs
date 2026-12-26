use super::patterns::{self, default_value, fallible_call, result_pattern};
use super::{FailureVisitor, propagation};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, Pat};

impl FailureVisitor<'_> {
    fn inspect_method(&mut self, node: &syn::ExprMethodCall) {
        let lost = Self::discards_result(node)
            && fallible_call(&node.receiver, &self.bindings)
            && !propagation::observes(&node.receiver, &self.propagated);
        if patterns::drops_errors(node) || lost {
            self.report(node.method.span());
        }
    }
}

impl<'ast> Visit<'ast> for FailureVisitor<'_> {
    fn visit_expr(&mut self, node: &'ast Expr) {
        if let Expr::MethodCall(call) = node {
            self.inspect_method(call);
        }
        if let Some(states) = propagation::operand_states(node, self.forward, &self.propagated) {
            for (input, forward, names) in states {
                self.scoped(|v| {
                    v.forward = forward;
                    v.propagated = names;
                    v.visit_expr(input);
                });
            }
            return;
        }
        let outer = self.forward;
        self.forward = match node {
            Expr::Return(_) | Expr::Try(_) | Expr::Closure(_) | Expr::Async(_) => true,
            Expr::Block(_) | Expr::If(_) | Expr::Match(_) | Expr::Paren(_) | Expr::Group(_) => {
                outer
            }
            _ => false,
        };
        visit::visit_expr(self, node);
        self.forward = outer;
    }

    fn visit_item(&mut self, item: &'ast syn::Item) {
        self.scoped(|v| {
            v.forward = true;
            v.bindings.clear();
            v.propagated.clear();
            visit::visit_item(v, item);
        });
    }

    fn visit_block(&mut self, block: &'ast syn::Block) {
        self.scoped(|v| {
            let inherited = std::mem::take(&mut v.propagated);
            let states = propagation::initializer_guarantees(block, inherited, v.forward);
            for (stmt, (names, forward)) in block.stmts.iter().zip(states) {
                v.forward = forward;
                v.propagated = names;
                v.visit_stmt(stmt);
            }
        });
    }

    fn visit_expr_async(&mut self, future: &'ast syn::ExprAsync) {
        self.scoped(|v| {
            v.propagated.clear();
            visit::visit_expr_async(v, future);
        });
    }

    fn visit_expr_closure(&mut self, closure: &'ast syn::ExprClosure) {
        self.scoped(|v| {
            v.propagated.clear();
            for input in &closure.inputs {
                v.shadow(input);
            }
            visit::visit_expr_closure(v, closure);
        });
    }

    fn visit_expr_let(&mut self, node: &'ast syn::ExprLet) {
        visit::visit_expr_let(self, node);
        self.shadow(&node.pat);
    }

    fn visit_expr_while(&mut self, node: &'ast syn::ExprWhile) {
        self.scoped(|visitor| visit::visit_expr_while(visitor, node));
    }

    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        self.visit_expr(&node.expr);
        self.scoped(|visitor| {
            visitor.shadow(&node.pat);
            visitor.visit_block(&node.body);
        });
    }

    fn visit_local(&mut self, node: &'ast syn::Local) {
        visit::visit_local(self, node);
        let fallible = node
            .init
            .as_ref()
            .is_some_and(|init| fallible_call(&init.expr, &self.bindings));
        self.bind(&node.pat, fallible);
        if let Some(init) = &node.init {
            let discarded = matches!(patterns::binding(&node.pat), Pat::Wild(_))
                && fallible
                && !propagation::observes(&init.expr, &self.propagated);
            let swallowed = result_pattern(&node.pat, "Ok")
                && init
                    .diverge
                    .as_ref()
                    .is_some_and(|(_, expr)| default_value(expr));
            if discarded || swallowed {
                self.report(node.span());
            }
        }
    }

    fn visit_expr_match(&mut self, node: &'ast syn::ExprMatch) {
        let observed = propagation::observes(&node.expr, &self.propagated);
        for arm in &node.arms {
            if result_pattern(&arm.pat, "Err")
                && default_value(&arm.body)
                && (!observed || propagation::exits(&arm.body))
            {
                self.report(arm.pat.span());
            }
        }
        let outer = std::mem::take(&mut self.forward);
        self.visit_expr(&node.expr);
        self.forward = outer;
        for arm in &node.arms {
            self.visit_arm(arm);
        }
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        self.scoped(|visitor| {
            visitor.shadow(&arm.pat);
            visit::visit_arm(visitor, arm);
        });
    }

    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        if patterns::silent_branch(node, propagation::observes(&node.cond, &self.propagated)) {
            self.report(node.span());
        }
        self.scoped(|visitor| {
            let outer = std::mem::take(&mut visitor.forward);
            visitor.visit_expr(&node.cond);
            visitor.forward = outer;
            visitor.visit_block(&node.then_branch);
        });
        if let Some((_, other)) = &node.else_branch {
            self.visit_expr(other);
        }
    }
}
