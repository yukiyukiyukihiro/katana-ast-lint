use crate::Violation;
use std::path::Path;

pub struct LinterParserOps;

pub(crate) struct RustInput {
    pub source: String,
    pub syntax: syn::File,
}

impl RustInput {
    pub fn load(path: &Path) -> Result<Self, Vec<Violation>> {
        let source = LinterParserOps::read_source(path)?;
        let syntax = syn::parse_file(&source).map_err(|err| {
            let (line, column) = LinterParserOps::span_location(err.span());
            vec![Violation::err(
                path.to_path_buf(),
                line,
                column,
                format!("Syntax parse error: {err}"),
            )]
        })?;
        Ok(Self { source, syntax })
    }
}

impl LinterParserOps {
    pub fn has_cfg_test_attr(attrs: &[syn::Attribute]) -> bool {
        attrs
            .iter()
            .any(|attr| attr.path().is_ident("test") || Self::is_cfg_test_attr(attr))
    }

    pub(crate) fn is_cfg_test_attr(attr: &syn::Attribute) -> bool {
        attr.path().is_ident("cfg")
            && matches!(attr.parse_args::<syn::Meta>(), Ok(syn::Meta::Path(path)) if path.is_ident("test"))
    }

    pub fn is_allowed_number(value: f64) -> bool {
        (value - 0.0).abs() < f64::EPSILON
            || (value - 1.0).abs() < f64::EPSILON
            || (value - 2.0).abs() < f64::EPSILON
            || (value - 100.0).abs() < f64::EPSILON
            || (value - (-1.0)).abs() < f64::EPSILON
    }

    pub fn span_location(span: proc_macro2::Span) -> (usize, usize) {
        (span.start().line, span.start().column + 1)
    }

    pub(crate) fn read_source(path: &Path) -> Result<String, Vec<Violation>> {
        std::fs::read_to_string(path).map_err(|err| {
            vec![Violation::err(
                path.to_path_buf(),
                0,
                0,
                format!("Rust file read error: {err}"),
            )]
        })
    }

    pub fn parse_file(path: &Path) -> Result<syn::File, Vec<Violation>> {
        RustInput::load(path).map(|input| input.syntax)
    }

    pub(crate) fn with_source(
        path: &Path,
        run: impl FnOnce(&str) -> Vec<Violation>,
    ) -> Vec<Violation> {
        match Self::read_source(path) {
            Ok(text) => run(&text),
            Err(errors) => errors,
        }
    }

    pub fn is_allowed_string(s: &str) -> bool {
        let trimmed = s.trim();

        if trimmed.is_empty() {
            return true;
        }

        let chars: Vec<char> = trimmed.chars().collect();
        if chars.len() == 1 {
            let c = chars[0];
            if !c.is_ascii_alphabetic() {
                return true;
            }
            if c == 'x' || c == 'X' {
                return true;
            }
            return false;
        }

        trimmed
            .chars()
            .all(|c| !c.is_alphabetic() || Self::is_emoji_or_symbol(c))
    }

    pub fn is_emoji_or_symbol(c: char) -> bool {
        matches!(c,
            '\u{2000}'..='\u{2BFF}'
            | '\u{2E00}'..='\u{2E7F}'
            | '\u{3000}'..='\u{303F}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FE30}'..='\u{FE4F}'
            | '\u{1F000}'..='\u{1FAFF}'
            | '\u{E0000}'..='\u{E007F}'
        )
    }
}

#[cfg(test)]
mod tests;
