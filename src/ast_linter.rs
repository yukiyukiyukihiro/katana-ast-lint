use crate::{KalRunError, Violation, config, rust_sources::RustSources, utils};
use std::path::{Path, PathBuf};

pub struct AstLinterOps;

impl AstLinterOps {
    fn find_config_file(target_dirs: &[PathBuf]) -> Result<Option<PathBuf>, KalRunError> {
        if let Some(path) = std::env::var_os("KAL_CONFIG_PATH") {
            return Ok(Some(PathBuf::from(path)));
        }
        for target_dir in target_dirs {
            if let Some(path) = Self::find_config_from(target_dir)? {
                return Ok(Some(path));
            }
        }
        let cwd = std::env::current_dir().map_err(|e| KalRunError::System(e.to_string()))?;
        Self::find_config_from(&cwd)
    }

    fn find_config_from(start: &Path) -> Result<Option<PathBuf>, KalRunError> {
        for dir in start.ancestors().skip(usize::from(start.is_file())) {
            let config = dir.join("kal.json");
            if config.try_exists().map_err(|e| {
                KalRunError::System(format!("Cannot inspect {}: {e}", config.display()))
            })? {
                return Ok(Some(config));
            }
        }
        Ok(None)
    }

    pub(crate) fn load_config(target_dirs: &[PathBuf]) -> config::KalConfig {
        Self::try_load_config(target_dirs).unwrap_or_else(|e| panic!("{}", e))
    }

    pub(crate) fn try_load_config(
        target_dirs: &[PathBuf],
    ) -> Result<config::KalConfig, KalRunError> {
        match Self::find_config_file(target_dirs)? {
            Some(config_path) => config::KalConfig::load_from_path(&config_path).map_err(|e| {
                KalRunError::Configuration(format!(
                    "Invalid KAL configuration at {}: {}",
                    config_path.display(),
                    e
                ))
            }),
            None => Ok(config::KalConfig::load_default()),
        }
    }

    pub fn run(
        rule_name: &str,
        hint: &str,
        target_dirs: &[PathBuf],
        lint_fn: fn(&Path, &syn::File) -> Vec<Violation>,
    ) {
        let config = Self::load_config(target_dirs);
        Self::run_inner(rule_name, hint, target_dirs, &config, |path, syntax, _| {
            lint_fn(path, syntax)
        });
    }

    pub fn run_with_configured_rule(
        rule_name: &str,
        hint: &str,
        target_dirs: &[PathBuf],
        lint_fn: fn(&Path, &syn::File, &config::RuleConfig) -> Vec<Violation>,
    ) {
        let config = Self::load_config(target_dirs);
        Self::run_inner(rule_name, hint, target_dirs, &config, lint_fn);
    }

    pub fn run_with_config(
        rule_name: &str,
        hint: &str,
        target_dirs: &[PathBuf],
        config: &config::KalConfig,
        lint_fn: fn(&Path, &syn::File, &config::RuleConfig) -> Vec<Violation>,
    ) {
        Self::run_inner(rule_name, hint, target_dirs, config, lint_fn);
    }

    fn run_inner(
        rule_name: &str,
        hint: &str,
        target_dirs: &[PathBuf],
        config: &config::KalConfig,
        lint_fn: impl Fn(&Path, &syn::File, &config::RuleConfig) -> Vec<Violation> + Copy,
    ) {
        let rule_config = config.rule_config(rule_name);
        if !rule_config.enabled.unwrap_or(true) {
            return;
        }

        let mut sources = RustSources::default();
        let mut all_violations = Vec::new();
        for root in config.rule_roots(&rule_config, target_dirs) {
            sources.lint_directory(
                root,
                rule_name,
                &rule_config,
                |path, _, input, config| lint_fn(path, &input.syntax, config),
                &mut all_violations,
            );
        }

        utils::ViolationReporterOps::report(rule_name, hint, &all_violations, &config.reporter);
    }
}
