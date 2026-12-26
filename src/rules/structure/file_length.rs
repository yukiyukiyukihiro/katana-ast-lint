use crate::Violation;
use crate::config::RuleConfig;
use crate::utils::LinterParserOps;
use std::path::Path;

pub struct FileLengthOps;

impl FileLengthOps {
    pub(crate) const LIMIT: usize = 200;

    pub fn lint(path: &Path, syntax: &syn::File) -> Vec<Violation> {
        Self::lint_with_config(path, syntax, &RuleConfig::default())
    }

    pub fn lint_with_config(
        path: &Path,
        _syntax: &syn::File,
        config: &RuleConfig,
    ) -> Vec<Violation> {
        LinterParserOps::with_source(path, |source| Self::check(path, source, config))
    }

    pub(crate) fn check(path: &Path, source: &str, config: &RuleConfig) -> Vec<Violation> {
        let lines = source.lines().count();
        let limit = config.threshold.unwrap_or(Self::LIMIT).min(Self::LIMIT);
        if lines <= limit {
            return Vec::new();
        }
        vec![Violation::err(
            path.to_path_buf(),
            1,
            1,
            format!(
                "File exceeds {limit}-line limit (current: {lines}). Review the design and split by responsibility."
            ),
        )]
    }
}
