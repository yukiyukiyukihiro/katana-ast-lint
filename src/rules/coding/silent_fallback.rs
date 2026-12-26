use crate::Violation;
use crate::config::RuleConfig;
use crate::utils::LinterParserOps;
use std::collections::HashSet;
use std::path::Path;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, Pat};

mod bindings;
mod patterns;
mod propagation;
use patterns::{default_value, fallible_call, result_pattern};

pub struct SilentFallbackOps;

impl SilentFallbackOps {
    pub fn lint(path: &Path, syntax: &syn::File) -> Vec<Violation> {
        Self::lint_with_config(path, syntax, &RuleConfig::default())
    }

    pub fn lint_with_config(path: &Path, syntax: &syn::File, _: &RuleConfig) -> Vec<Violation> {
        let mut visitor = FailureVisitor {
            path,
            violations: Vec::new(),
            bindings: HashSet::new(),
            propagated: HashSet::new(),
        };
        visitor.visit_file(syntax);
        visitor.violations
    }
}

struct FailureVisitor<'a> {
    path: &'a Path,
    violations: Vec<Violation>,
    bindings: HashSet<syn::Ident>,
    propagated: HashSet<syn::Ident>,
}

impl FailureVisitor<'_> {
    fn report(&mut self, span: proc_macro2::Span) {
        let (line, column) = LinterParserOps::span_location(span);
        self.violations.push(Violation::err(
            self.path.to_owned(), line, column,
            "A failed operation loses its error. Propagate it or handle a specific failure explicitly.",
        ));
    }

    fn discards_result(call: &syn::ExprMethodCall) -> bool {
        match call.method.to_string().as_str() {
            "unwrap_or_default" | "ok" => true,
            "unwrap_or" => call.args.first().is_some_and(default_value),
            "unwrap_or_else" | "or_else" => matches!(call.args.first(),
                Some(Expr::Closure(c)) if default_value(&c.body)),
            _ => false,
        }
    }
}

impl<'ast> Visit<'ast> for FailureVisitor<'_> {
    fn visit_item(&mut self, item: &'ast syn::Item) {
        self.scoped(|v| {
            v.bindings.clear();
            v.propagated.clear();
            visit::visit_item(v, item);
        });
    }

    fn visit_block(&mut self, block: &'ast syn::Block) {
        self.scoped(|v| {
            let inherited = std::mem::take(&mut v.propagated);
            let states = propagation::initializer_guarantees(block, inherited);
            for (stmt, names) in block.stmts.iter().zip(states) {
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

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        if patterns::drops_errors(node)
            || Self::discards_result(node) && fallible_call(&node.receiver, &self.bindings)
        {
            self.report(node.method.span());
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_local(&mut self, node: &'ast syn::Local) {
        visit::visit_local(self, node);
        let fallible = node
            .init
            .as_ref()
            .is_some_and(|init| fallible_call(&init.expr, &self.bindings));
        self.bind(&node.pat, fallible);
        if let Some(init) = &node.init {
            let discarded = matches!(node.pat, Pat::Wild(_)) && fallible;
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
        visit::visit_expr_match(self, node);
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
            visitor.visit_expr(&node.cond);
            visitor.visit_block(&node.then_branch);
        });
        if let Some((_, other)) = &node.else_branch {
            self.visit_expr(other);
        }
    }
}
