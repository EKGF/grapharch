//! Which story implementation a query file belongs to, and which use case
//! or story a Markdown file describes.
use {
    crate::scan::{FileScan, Owner, OwnerKind},
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Component, Path, PathBuf},
    },
};

/// What a companion document was bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Binding {
    /// The implementations, or the one use case or story, it belongs to.
    Bound(Vec<NamedNode>),
    /// Nothing claims it.
    Unbound,
    /// Several use cases or stories of its directory could.
    Ambiguous,
}

/// One tree of files that belong to use cases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tree {
    pub(crate) root:  PathBuf,
    /// Whether every file beneath the root belongs to it. Use cases defined
    /// at the source root claim only their own files.
    pub(crate) whole: bool,
}

impl Tree {
    pub(crate) fn holds(&self, path: &Path) -> bool {
        self.whole && path.starts_with(&self.root)
    }

    /// The directories from the one holding `file` up to the root.
    fn ascend<'a>(&'a self, file: &'a Path) -> impl Iterator<Item = &'a Path> {
        file.ancestors()
            .skip(1)
            .take_while(|directory| directory.starts_with(&self.root))
            .take(if self.whole { usize::MAX } else { 1 })
    }

    /// The query file `name` means in the RDF file `declaring`: the nearest
    /// one of that name in its directory or a directory above it.
    pub(crate) fn query(
        &self,
        declaring: &Path,
        name: &str,
        companions: &BTreeSet<PathBuf>,
    ) -> Option<PathBuf> {
        let relative = Path::new(name);
        if !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return None;
        }
        self.ascend(declaring)
            .map(|directory| directory.join(relative))
            .find(|candidate| companions.contains(candidate))
    }

    /// The use case or story `document` describes: of those defined in the
    /// nearest directory at or above it that defines any, the one whose
    /// slug or file is named like the document, else the only one, else
    /// the only use case.
    pub(crate) fn owner(&self, document: &Path, defined: &Defined) -> Binding {
        let Some(owners) = self
            .ascend(document)
            .find_map(|directory| defined.0.get(directory))
        else {
            return Binding::Unbound;
        };
        let stem = document.file_stem().and_then(|stem| stem.to_str());
        let only = |keep: &dyn Fn(&DefinedOwner) -> bool| {
            let mut found = owners.iter().filter(|owner| keep(owner));
            match (found.next(), found.next()) {
                (Some((owner, _)), None) => Some(owner.iri.clone()),
                _ => None,
            }
        };
        only(&|(owner, file)| {
            stem.is_some() &&
                (owner.slug.as_deref() == stem || file.as_deref() == stem)
        })
        .or_else(|| only(&|_| true))
        .or_else(|| only(&|(owner, _)| owner.kind == OwnerKind::UseCase))
        .map_or(Binding::Ambiguous, |iri| {
            Binding::Bound(vec![iri])
        })
    }
}

/// A use case or story, and the stem of the file that defines it.
type DefinedOwner = (Owner, Option<String>);

/// The use cases and stories each directory defines, with the stem of the
/// file that does.
#[derive(Debug, Default)]
pub(crate) struct Defined(
    // bounded: the owners of the claimed files.
    BTreeMap<PathBuf, Vec<DefinedOwner>>,
);

impl Defined {
    pub(crate) fn of(files: &BTreeMap<PathBuf, FileScan>) -> Self {
        let mut defined = Self::default();
        for (path, scan) in files {
            let Some(directory) = path.parent() else {
                continue
            };
            if scan.owners.is_empty() {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(str::to_owned);
            let owners = defined.0.entry(directory.to_owned()).or_default();
            for owner in &scan.owners {
                if !owners.iter().any(|(known, _)| known.iri == owner.iri) {
                    owners.push((owner.clone(), stem.clone()));
                }
            }
        }
        defined
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(kind: OwnerKind, name: &str) -> (Owner, Option<String>) {
        (
            Owner {
                iri: NamedNode::new_unchecked(format!("urn:{name}")),
                kind,
                slug: Some(name.to_owned()),
            },
            Some("definitions".to_owned()),
        )
    }

    fn tree() -> Tree { Tree { root: PathBuf::from("/r/berths"), whole: true } }

    #[test]
    fn a_document_describes_the_owner_its_directory_defines() {
        use OwnerKind::{Story, UseCase};
        let defined = Defined(BTreeMap::from([
            (PathBuf::from("/r/berths"), vec![owner(
                UseCase, "berths",
            )]),
            (PathBuf::from("/r/berths/mixed"), vec![
                owner(UseCase, "mixed"),
                owner(Story, "list"),
                owner(Story, "move"),
            ]),
            (PathBuf::from("/r/berths/stories"), vec![
                owner(Story, "a"),
                owner(Story, "b"),
            ]),
        ]));
        for (document, expected) in [
            ("README.md", Some("berths")),
            ("notes/deep/x.md", Some("berths")),
            ("mixed/README.md", Some("mixed")),
            ("mixed/move.md", Some("move")),
            ("stories/a.md", Some("a")),
            ("stories/README.md", None),
        ] {
            let path = Path::new("/r/berths").join(document);
            let expected = expected.map_or(Binding::Ambiguous, |name| {
                Binding::Bound(vec![NamedNode::new_unchecked(format!(
                    "urn:{name}"
                ))])
            });
            assert_eq!(
                tree().owner(&path, &defined),
                expected,
                "{document}"
            );
        }
    }

    #[test]
    fn a_query_is_the_nearest_file_of_its_name() {
        let companions = BTreeSet::from([
            PathBuf::from("/r/berths/default.rq"),
            PathBuf::from("/r/berths/list/default.rq"),
            PathBuf::from("/r/outside.rq"),
        ]);
        let find = |name: &str| {
            tree().query(
                Path::new("/r/berths/list/impl/one.ttl"),
                name,
                &companions,
            )
        };
        assert_eq!(
            find("default.rq"),
            Some(PathBuf::from("/r/berths/list/default.rq"))
        );
        assert_eq!(find("missing.rq"), None);
        assert_eq!(find("outside.rq"), None);
        assert_eq!(find("../../../outside.rq"), None);
    }
}
