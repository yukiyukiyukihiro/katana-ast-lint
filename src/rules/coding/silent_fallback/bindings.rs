use super::FailureVisitor;
use std::collections::HashSet;
use syn::visit::{self, Visit};
use syn::{Ident, Pat};

pub(super) struct Shadowed<'a>(pub(super) &'a mut HashSet<Ident>);

impl<'ast> Visit<'ast> for Shadowed<'_> {
    fn visit_pat_ident(&mut self, pat: &'ast syn::PatIdent) {
        self.0.remove(&pat.ident);
        visit::visit_pat_ident(self, pat);
    }

    /* WHY: ガード内の式が導入する変数は、パターン本体の束縛に含めない。 */
    fn visit_expr(&mut self, _: &'ast syn::Expr) {}
}

impl FailureVisitor<'_> {
    pub(super) fn scoped(&mut self, visit: impl FnOnce(&mut Self)) {
        let outer = self.bindings.clone();
        let propagated = self.propagated.clone();
        let forward = self.forward;
        visit(self);
        self.bindings = outer;
        self.propagated = propagated;
        self.forward = forward;
    }

    pub(super) fn shadow(&mut self, pat: &Pat) {
        Shadowed(&mut self.bindings).visit_pat(pat);
        Shadowed(&mut self.propagated).visit_pat(pat);
    }

    pub(super) fn bind(&mut self, pat: &Pat, fallible: bool) {
        self.shadow(pat);
        let binding = match pat {
            Pat::Type(typed) => typed.pat.as_ref(),
            pat => pat,
        };
        if let Pat::Ident(name) = binding
            && fallible
            && name.mutability.is_none()
        {
            self.bindings.insert(name.ident.clone());
        }
    }
}
