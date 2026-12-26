use ignore::WalkBuilder;
use std::path::{Path, PathBuf};

pub struct LinterFileOps;

impl LinterFileOps {
    pub fn collect_rs_files(root: &Path) -> Vec<PathBuf> {
        Self::collect_files_by_extension(root, "rs")
    }

    pub(crate) fn path_in_scope<'a>(path: &'a Path, scope: Option<&Path>) -> Option<&'a Path> {
        scope.map(|root| path.strip_prefix(root).unwrap_or(path))
    }

    pub fn collect_files_by_extension(root: &Path, extension: &str) -> Vec<PathBuf> {
        Self::try_collect_files(root, extension).unwrap_or_else(|error| panic!("{error}"))
    }

    pub(crate) fn try_collect_files(root: &Path, extension: &str) -> Result<Vec<PathBuf>, String> {
        let walker = WalkBuilder::new(root)
            .standard_filters(true)
            .require_git(false)
            .build();
        let mut files = Vec::new();
        for entry in walker {
            let entry = entry.map_err(|e| format!("Cannot scan {}: {e}", root.display()))?;
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == extension)
                && path
                    .metadata()
                    .map_err(|e| format!("Cannot inspect {}: {e}", path.display()))?
                    .is_file()
            {
                files.push(entry.into_path());
            }
        }
        files.sort();
        Ok(files)
    }

    pub fn workspace_root() -> Result<&'static Path, String> {
        use std::sync::OnceLock;
        static ROOT: OnceLock<Result<PathBuf, String>> = OnceLock::new();
        ROOT.get_or_init(|| match std::env::var_os("KATANA_AST_LINT_TARGET_DIR") {
            Some(path) => Ok(PathBuf::from(path)),
            None => std::env::current_dir().map_err(|err| err.to_string()),
        })
        .as_deref()
        .map_err(Clone::clone)
    }
}
