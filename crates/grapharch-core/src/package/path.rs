//! Where a file is in a package: below `files/`, at the path it has in its
//! repository.
use std::fmt;

/// The path of a file in its repository, which is also its path below
/// `files/` in every package that has it. Its segments are separated by `/`,
/// and none is empty, `.` or `..`, so it never leaves the package.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackagePath(String);

/// A path that could leave the directory of a package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsafePackagePath(pub String);

impl fmt::Display for UnsafePackagePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is no path of a file in a package: it is empty, absolute, \
             or has a segment that is empty, \".\" or \"..\"",
            self.0
        )
    }
}

impl std::error::Error for UnsafePackagePath {}

impl PackagePath {
    /// The directory of a package that holds the original files.
    pub const FILES: &'static str = "files";

    /// The path in a package of the file at `path` in its repository.
    pub fn try_new(path: &str) -> Result<Self, UnsafePackagePath> {
        let safe = path
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."));
        if safe {
            Ok(Self(path.to_owned()))
        } else {
            Err(UnsafePackagePath(path.to_owned()))
        }
    }

    /// The path of the file in its repository, and below `files/`.
    pub fn as_str(&self) -> &str { &self.0 }

    /// The path of the file from the top of the package.
    pub fn in_package(&self) -> String { format!("{}/{}", Self::FILES, self.0) }

    /// The directory of the file, which is empty at the top of the
    /// repository.
    pub fn directory(&self) -> &str {
        self.0
            .rsplit_once('/')
            .map_or("", |(directory, _)| directory)
    }

    /// The directories from that of the file up to the top of the
    /// repository, which is the empty one.
    pub fn directories(&self) -> impl Iterator<Item = &str> {
        let mut next = Some(self.directory());
        std::iter::from_fn(move || {
            let directory = next?;
            next = (!directory.is_empty()).then(|| {
                directory.rsplit_once('/').map_or("", |(parent, _)| parent)
            });
            Some(directory)
        })
    }
}

impl fmt::Display for PackagePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
