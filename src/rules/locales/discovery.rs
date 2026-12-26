use std::path::{Path, PathBuf};

pub struct LocaleDiscoveryOps;

impl LocaleDiscoveryOps {
    pub fn collect_locale_json_files(locale_dir: &Path) -> Vec<PathBuf> {
        Self::try_collect(locale_dir).unwrap_or_else(|e| panic!("{}: {e}", locale_dir.display()))
    }

    pub(crate) fn try_collect(locale_dir: &Path) -> std::io::Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(locale_dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "json")
                && path
                    .file_name()
                    .is_some_and(|name| name != "languages.json")
            {
                files.push(path);
            }
        }
        files.sort();
        Ok(files)
    }

    pub fn locale_code_from_path(path: &Path) -> Option<String> {
        path.file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
    }
}
