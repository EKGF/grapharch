//! Files that hold the settings and logins of a build.
use {
    anyhow::{Result, ensure},
    std::path::Path,
};

/// `.env` and `.env.<anything>`: read for the logins of configured sources,
/// and never documentation. Discovery passes over every hidden file, so only
/// an author who names one could publish it.
pub struct EnvironmentFile;

impl EnvironmentFile {
    /// Whether `path` names such a file, in any case, as dotenvage reads it.
    pub fn is(path: &Path) -> bool {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                let name = name.to_ascii_lowercase();
                name == ".env" || name.starts_with(".env.")
            })
    }

    /// Refuse to read `path` as a source when it is such a file.
    pub fn refuse(path: &Path) -> Result<()> {
        ensure!(
            !Self::is(path),
            "{} is an environment file, which may hold secrets and is never \
             published",
            path.file_name().unwrap_or_default().display()
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_environment_files_are_refused() {
        for name in [".env", "docs/.env.local", ".ENV", ".Env.Production"] {
            assert!(EnvironmentFile::is(Path::new(name)), "{name}");
        }
        for name in ["env", ".envrc", "a.env", ".env/README.md", ".environment"]
        {
            assert!(
                EnvironmentFile::refuse(Path::new(name)).is_ok(),
                "{name}"
            );
        }
    }
}
