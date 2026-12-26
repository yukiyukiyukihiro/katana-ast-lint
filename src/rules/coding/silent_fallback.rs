use crate::Violation;
use crate::config::RuleConfig;
use crate::utils::LinterParserOps;
use std::collections::HashSet;
use std::path::Path;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, Pat};

mod patterns;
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
        };
        visitor.visit_file(syntax);
        visitor.violations
    }
}

struct FailureVisitor<'a> {
    path: &'a Path,
    violations: Vec<Violation>,
    bindings: HashSet<syn::Ident>,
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
    fn visit_block(&mut self, block: &'ast syn::Block) {
        let outer = std::mem::take(&mut self.bindings);
        visit::visit_block(self, block);
        self.bindings = outer;
    }

    fn visit_expr_closure(&mut self, closure: &'ast syn::ExprClosure) {
        let outer = std::mem::take(&mut self.bindings);
        visit::visit_expr_closure(self, closure);
        self.bindings = outer;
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
        if let Pat::Ident(binding) = &node.pat {
            self.bindings.remove(&binding.ident);
            if fallible && binding.mutability.is_none() {
                self.bindings.insert(binding.ident.clone());
            }
        }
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

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        if result_pattern(&arm.pat, "Err") && default_value(&arm.body) {
            self.report(arm.pat.span());
        }
        visit::visit_arm(self, arm);
    }

    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        if patterns::silent_branch(node) {
            self.report(node.span());
        }
        visit::visit_expr_if(self, node);
    }
}
