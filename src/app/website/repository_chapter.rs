//! The address of the Repository chapter. All its pages are beneath one
//! address, which is another one when an authored page has that of the chapter
//! or of one of its pages.
use {
    super::page_addresses::TakenAddresses,
    anyhow::{Context, Result},
    grapharch_core::{placed_address::PlacedAddress, repository::topic::Topic},
    oxrdf::{NamedNode, Quad},
};

/// The folder of the chapter: `repository/`, `repository-2/` and so on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RepositoryChapter(usize);

impl RepositoryChapter {
    /// The first folder in which every page of the chapter has an address of
    /// its own.
    pub(super) fn place(taken: &TakenAddresses) -> Result<Self> {
        // Each address that is taken is in one of these folders at most, so
        // at least one of them is free.
        (1..=taken.len() + 1)
            .map(Self)
            .find(|chapter| {
                Topic::EVERY
                    .iter()
                    .all(|topic| !taken.has_page(&chapter.address(*topic)))
            })
            .context("no free address for the Repository chapter")
    }

    fn address(self, topic: Topic) -> String {
        let folder = match self.0 {
            1 => "repository/".to_owned(),
            number => format!("repository-{number}/"),
        };
        match topic {
            Topic::Overview => folder,
            topic => format!("{folder}{}/", topic.slug()),
        }
    }

    /// The facts that record the address of every page of the chapter on the
    /// website `target`.
    pub(super) fn quads(self, target: &NamedNode) -> Vec<Quad> {
        // bounded: two facts for each topic.
        Topic::EVERY
            .into_iter()
            .flat_map(|topic| {
                PlacedAddress::new(Self(1).address(topic), self.address(topic))
                    .quads(&topic.report(target))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{RepositoryChapter, TakenAddresses};

    #[test]
    fn the_whole_chapter_moves_for_one_address() {
        for (pages, files, number) in [
            (&[][..], &[][..], 1),
            (&["repositories/", "repository/notes/"], &[], 1),
            (&["repository/"], &[], 2),
            (&["repository/packages/", "repository-2/"], &[], 3),
            (&[], &["repository"], 2),
            (&[], &["repository/history/index.html"], 2),
            (&[], &["repository/plan.svg"], 1),
        ] {
            let taken = TakenAddresses::new(pages, files);
            assert_eq!(
                RepositoryChapter::place(&taken).unwrap(),
                RepositoryChapter(number),
                "{pages:?} {files:?}"
            );
        }
    }
}
