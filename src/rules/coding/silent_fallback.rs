use crate::Violation;
use crate::config::RuleConfig;
use crate::utils::LinterParserOps;
use std::collections::HashSet;
use std::path::Path;
use syn::Expr;
use syn::visit::Visit;

mod bindings;
mod patterns;
mod propagation;
mod visitor;
use patterns::default_value;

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
            forward: true,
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
    forward: bool,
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
