use crate::Violation;
use crate::utils::LinterParserOps;
use std::path::{Path, PathBuf};
use syn::spanned::Spanned;
use syn::visit::Visit;

pub struct ProhibitedAttributesOps;

impl ProhibitedAttributesOps {
    pub fn lint(path: &Path, syntax: &syn::File) -> Vec<Violation> {
        Self::lint_with_config(path, syntax, &crate::config::RuleConfig::default())
    }

    pub fn lint_with_config(
        path: &Path,
        syntax: &syn::File,
        _config: &crate::config::RuleConfig,
    ) -> Vec<Violation> {
        let mut visitor = ProhibitedAttributesVisitor::new(path.to_path_buf());
        visitor.visit_file(syntax);
        visitor.violations
    }
}

struct ProhibitedAttributesVisitor {
    file: PathBuf,
    violations: Vec<Violation>,
}

impl ProhibitedAttributesVisitor {
    fn new(file: PathBuf) -> Self {
        Self {
            file,
            violations: Vec::new(),
        }
    }

    fn report(&mut self, attr: &syn::Attribute, message: String) {
        let (line, column) = LinterParserOps::span_location(attr.span());
        self.violations
            .push(Violation::err(self.file.clone(), line, column, message));
    }
}

impl<'ast> Visit<'ast> for ProhibitedAttributesVisitor {
    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        if !attr.path().is_ident("allow") {
            return;
        }
        let parsed = attr.parse_args_with(
            syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
        );
        match parsed {
            Err(err) => self.report(attr, format!("Invalid allow attribute: {err}")),
            Ok(items) => {
                for item in items {
                    if item.path().is_ident("dead_code") {
                        self.report(attr, "Prohibited attribute: #[allow(dead_code)] is NOT allowed by system policy.".to_string());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn detects_allow_dead_code() {
        let code = r#"#[allow(dead_code)] fn foo() {}"#;
        let syntax = syn::parse_file(code).unwrap();
        let violations = ProhibitedAttributesOps::lint_with_config(
            &PathBuf::from("fake.rs"),
            &syntax,
            &crate::config::RuleConfig::default(),
        );
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("dead_code"));
    }
}
