//! The files that Git tracks, by name: where a file is that a reference does
//! not reach, because it was moved or the reference was written elsewhere.
use std::{collections::HashMap, path::Path};

/// Every tracked path, by the name of its file.
#[derive(Default)]
pub(crate) struct TrackedFiles {
    by_name: HashMap<String, Vec<String>>, // bounded: the Git index.
}

impl TrackedFiles {
    pub(crate) fn new(index: &gix::index::File) -> Self {
        let mut by_name = HashMap::<_, Vec<_>>::new(); // bounded: the Git index.
        for entry in index.entries() {
            let path = entry.path(index).to_string();
            by_name
                .entry(Self::name(&path).to_owned())
                .or_default()
                .push(path);
        }
        Self { by_name }
    }

    fn name(path: &str) -> &str { path.rsplit('/').next().unwrap_or(path) }

    /// The only file that the reference `written` can mean: the one whose
    /// path ends with it, or else the one of its name.
    pub(crate) fn elsewhere(&self, written: &Path) -> Option<&str> {
        let written = written.to_string_lossy().replace('\\', "/");
        let written = written.trim_matches('/');
        let named = self.by_name.get(Self::name(written))?;
        let end = format!("/{written}");
        let mut ending = named
            .iter()
            .filter(|path| *path == written || path.ends_with(&end));
        match (ending.next(), ending.next(), named.as_slice()) {
            (Some(path), None, _) | (None, None, [path]) => Some(path),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_found_only_when_no_other_can_be_meant() {
        let mut files = TrackedFiles::default();
        for path in [
            "docs/quay/depths.md",
            "docs/pier/depths.md",
            "docs/pier/chart.svg",
        ] {
            files
                .by_name
                .entry(TrackedFiles::name(path).to_owned())
                .or_default()
                .push(path.to_owned());
        }
        for (written, found) in [
            ("quay/depths.md", Some("docs/quay/depths.md")),
            ("depths.md", None),
            ("old/depths.md", None),
            ("old/chart.svg", Some("docs/pier/chart.svg")),
            ("anchor.md", None),
            ("", None),
        ] {
            assert_eq!(
                files.elsewhere(Path::new(written)),
                found,
                "{written}"
            );
        }
    }
}
