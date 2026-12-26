use crate::Violation;
use crate::config::{AllowEntry, RuleConfig, Severity};
use crate::utils::{LinterFileOps, RustInput};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/* WHY: 同じ実行内のルールでだけ入力を共有し、次回は編集後のファイルを読み直す。 */
#[derive(Default)]
pub(crate) struct RustSources<'scope> {
    scope: Option<&'scope Path>,
    files_by_root: HashMap<PathBuf, Result<Rc<[PathBuf]>, String>>,
    parsed_files: HashMap<PathBuf, Result<RustInput, Vec<Violation>>>,
}

impl<'scope> RustSources<'scope> {
    pub(crate) fn new(scope: Option<&'scope Path>) -> Self {
        Self {
            scope,
            ..Self::default()
        }
    }

    pub(crate) fn lint_directory(
        &mut self,
        root: &Path,
        rule_id: &str,
        config: &RuleConfig,
        lint: impl Fn(&Path, Option<&Path>, &RustInput, &RuleConfig) -> Vec<Violation>,
        violations: &mut Vec<Violation>,
    ) {
        let files = match self.files(root) {
            Ok(files) => files,
            Err(error) => {
                violations.push(error);
                return;
            }
        };
        let severity = config.severity.unwrap_or(Severity::Error);

        for file in files.iter() {
            let scoped_path = LinterFileOps::path_in_scope(file, self.scope);
            let policy_path = scoped_path.unwrap_or(file);
            if !Self::applies_to(rule_id, policy_path)
                || Self::is_allowed(file, policy_path, &config.allow)
            {
                continue;
            }

            match self.input(file) {
                Ok(input) => {
                    let mut found = lint(file, scoped_path, input, config);
                    found
                        .iter_mut()
                        .for_each(|violation| violation.severity = severity);
                    violations.append(&mut found);
                }
                Err(errors) => violations.extend_from_slice(errors),
            }
        }
    }

    fn input(&mut self, file: &Path) -> Result<&RustInput, &Vec<Violation>> {
        self.parsed_files
            .entry(file.to_owned())
            .or_insert_with(|| RustInput::load(file))
            .as_ref()
    }

    fn files(&mut self, root: &Path) -> Result<Rc<[PathBuf]>, Violation> {
        self.files_by_root
            .entry(root.to_path_buf())
            .or_insert_with(|| LinterFileOps::try_collect_files(root, "rs").map(Rc::from))
            .clone()
            .map_err(|error| Violation::err(root.to_path_buf(), 0, 0, error))
    }

    fn applies_to(rule_id: &str, path: &Path) -> bool {
        RuleConfig::is_strict(rule_id) || !path.components().any(|part| part.as_os_str() == "tests")
    }

    fn is_allowed(file: &Path, policy_path: &Path, entries: &[AllowEntry]) -> bool {
        entries.iter().any(|entry| {
            let path = if entry.path.is_absolute() {
                file
            } else {
                policy_path
            };
            path.ends_with(&entry.path)
        })
    }
}
