//! How Git spells the paths in one repository. A file system may find a file
//! by another case, or by another Unicode form of its name, but Git records
//! one spelling, which is the same in every checkout.
use {
    anyhow::Result,
    std::{borrow::Cow, collections::HashMap, sync::OnceLock},
};

/// The spelling of the paths of one repository. The default keeps a path as
/// the file system spells it.
#[derive(Default)]
pub(super) struct Spelling {
    index:        Option<gix::worktree::Index>,
    /// Whether the file system finds a file by another case.
    ignores_case: bool,
    /// Whether the file system takes the parts of a letter apart.
    decomposes:   bool,
    /// Every recorded file and directory, by what its spellings share.
    // bounded: the index, which is in memory already.
    recorded: OnceLock<HashMap<String, String>>,
}

impl Spelling {
    pub(super) fn of(repository: &gix::Repository) -> Result<Self> {
        let configuration = repository.config_snapshot();
        let states = |key: &str| -> Result<bool> {
            Ok(configuration.try_boolean(key)?.unwrap_or(false))
        };
        Ok(Self {
            ignores_case: states("core.ignoreCase")?,
            decomposes:   states("core.precomposeUnicode")?,
            index:        Some(repository.index_or_empty()?),
            recorded:     OnceLock::new(),
        })
    }

    /// `path` as Git spells it, or would when the file is added.
    pub(super) fn of_path(&self, path: &str) -> String {
        let is_recorded = self
            .index
            .as_ref()
            .is_some_and(|index| index.entry_by_path(path.into()).is_some());
        if is_recorded || !(self.ignores_case || self.decomposes) {
            return path.to_owned();
        }
        let recorded = self.recorded.get_or_init(|| self.read_recorded());
        // A new file takes the spelling of the directory it is added to.
        let mut known = path;
        loop {
            if let Some(spelled) = recorded.get(&self.shared(known)) {
                let added = &path[known.len()..];
                return format!("{spelled}{}", self.composed(added));
            }
            match known.rsplit_once('/') {
                Some((directory, _)) => known = directory,
                None => return self.composed(path).into_owned(),
            }
        }
    }

    fn read_recorded(&self) -> HashMap<String, String> {
        let mut recorded = HashMap::new(); // bounded: see `Self::recorded`.
        let entries = self.index.iter().flat_map(|index| {
            index
                .entries()
                .iter()
                .filter_map(|entry| std::str::from_utf8(entry.path(index)).ok())
        });
        for mut path in entries {
            loop {
                let known = recorded
                    .insert(self.shared(path), path.to_owned())
                    .is_some();
                match path.rsplit_once('/') {
                    Some((directory, _)) if !known => path = directory,
                    _ => break,
                }
            }
        }
        recorded
    }

    /// What every spelling of `path` that finds the same file has in common.
    fn shared(&self, path: &str) -> String {
        let composed = self.composed(path);
        if self.ignores_case {
            composed.to_lowercase()
        } else {
            composed.into_owned()
        }
    }

    fn composed<'a>(&self, path: &'a str) -> Cow<'a, str> {
        if self.decomposes {
            gix::utils::str::precompose(Cow::Borrowed(path))
        } else {
            Cow::Borrowed(path)
        }
    }
}
