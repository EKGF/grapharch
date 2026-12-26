//! A path as the terminal shows it.
use std::{
    fmt,
    path::{Component, Path, PathBuf},
};

/// A path, shown relative to the working directory when that is shorter.
pub struct ShownPath(PathBuf);

impl ShownPath {
    /// `path`, which is absolute, as seen from the working directory.
    pub async fn of(path: &Path) -> Self {
        let relative = match std::env::current_dir() {
            Ok(directory) => {
                // The paths of a build are canonical.
                let directory = async_fs_io::canonicalize(&directory)
                    .await
                    .unwrap_or(directory);
                Self::relative(path, &directory)
            },
            // Without a working directory nothing is relative to it.
            Err(_) => None,
        };
        Self(match relative {
            // The working directory itself says more by its name.
            Some(relative)
                if relative != Path::new(".") &&
                    relative.as_os_str().len() < path.as_os_str().len() =>
            {
                relative
            },
            _ => path.to_owned(),
        })
    }

    /// `path` relative to `directory`, if they have more in common than the
    /// root of a file system.
    fn relative(path: &Path, directory: &Path) -> Option<PathBuf> {
        let common = path
            .components()
            .zip(directory.components())
            .take_while(|(path, directory)| path == directory);
        let mut shared = 0;
        let mut named = false;
        for (part, _) in common {
            shared += 1;
            named |= matches!(part, Component::Normal(_));
        }
        if !named {
            return None;
        }
        let up = directory
            .components()
            .skip(shared)
            .map(|_| Component::ParentDir);
        let down = path.components().skip(shared);
        let relative: PathBuf = up.chain(down).collect();
        Some(
            if relative.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                relative
            },
        )
    }
}

impl fmt::Display for ShownPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.display().fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative(path: &str, directory: &str) -> Option<String> {
        ShownPath::relative(Path::new(path), Path::new(directory))
            .map(|path| path.display().to_string().replace('\\', "/"))
    }

    #[test]
    fn a_path_is_relative_to_the_working_directory() {
        for (path, directory, expected) in [
            (
                "/work/harbour/.grapharch",
                "/work/harbour",
                ".grapharch",
            ),
            (
                "/work/harbour/site",
                "/work/quay",
                "../harbour/site",
            ),
            ("/work/harbour", "/work/harbour", "."),
            ("/work", "/work/harbour/docs", "../.."),
        ] {
            assert_eq!(
                relative(path, directory).as_deref(),
                Some(expected)
            );
        }
        assert_eq!(relative("/work/harbour", "/tmp/quay"), None);
    }
}
