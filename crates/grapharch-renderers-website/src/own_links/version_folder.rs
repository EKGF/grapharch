//! Folders that hold another version or a preview of a website.

/// Folders of other versions, by the names that publishing tools give them:
/// a branch, or an alias of a release.
const NAMES: [&str; 14] = [
    "canary", "current", "dev", "develop", "edge", "head", "latest", "main",
    "master", "next", "nightly", "previous", "stable", "trunk",
];
/// Folders that hold versions or previews.
const HOLDERS: [&str; 9] = [
    "branch", "branches", "preview", "previews", "pull", "releases", "tags",
    "version", "versions",
];
/// What comes before the number of a pull request.
const REQUESTS: [&str; 5] = ["pr", "pull", "mr", "preview", "pull-request"];

/// One folder name in an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FolderName<'a>(&'a str);

impl<'a> FolderName<'a> {
    pub(super) fn new(name: &'a str) -> Self { Self(name) }

    /// Whether folders with this name hold another version or a preview.
    pub(super) fn is_version(self) -> bool {
        let name = self.0.to_ascii_lowercase();
        NAMES.contains(&name.as_str()) ||
            HOLDERS.contains(&name.as_str()) ||
            Self::is_number(&name) ||
            Self::is_request(&name)
    }

    /// `v2`, `1.2` or `v1.2.3-rc.1`, but no plain number such as a year.
    fn is_number(name: &str) -> bool {
        let (marked, number) = match name.strip_prefix('v') {
            Some(rest) => (true, rest),
            None => (false, name),
        };
        let release = number.split(['-', '+']).next().unwrap_or_default();
        let mut parts = 0;
        for part in release.split('.') {
            parts += 1;
            let digits = part.bytes().all(|byte| byte.is_ascii_digit());
            // `1.x` is the last release of a series.
            if part.is_empty() || !(digits || (parts > 1 && part == "x")) {
                return false;
            }
        }
        marked || parts > 1
    }

    /// `pr-12` or `pr12`.
    fn is_request(name: &str) -> bool {
        REQUESTS.iter().any(|prefix| {
            name.strip_prefix(prefix).is_some_and(|rest| {
                let number = rest.strip_prefix(['-', '_']).unwrap_or(rest);
                !number.is_empty() &&
                    number.bytes().all(|byte| byte.is_ascii_digit())
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::FolderName;

    #[test]
    fn versions_and_previews_are_known_by_name() {
        for name in [
            "v2",
            "1.2",
            "1.x",
            "v1.2.3",
            "V1.2.3-rc.1",
            "2.0.0+build",
            "latest",
            "Main",
            "pr-12",
            "pr12",
            "mr_3",
            "preview-7",
            "versions",
        ] {
            assert!(FolderName::new(name).is_version(), "{name}");
        }
        for name in [
            "",
            "v",
            "vessels",
            "2026",
            "x",
            "1.",
            "gallery",
            "pr",
            "print",
            "pr-boats",
            "guide",
            "main-quay",
        ] {
            assert!(!FolderName::new(name).is_version(), "{name}");
        }
    }
}
