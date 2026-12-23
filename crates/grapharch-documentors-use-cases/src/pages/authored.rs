//! The addresses of the pages that people wrote, which no page of a use case
//! or of what it shares ever takes.
use {
    super::kind::{Kind, Part},
    anyhow::Result,
    grapharch_core::{namespace::term, view::RevisionView},
    oxrdf::Term,
    std::collections::BTreeMap,
};

/// The collected pages, by address.
#[derive(Default)]
pub(super) struct Authored {
    /// The source path of each page. An address is in lower case and has no
    /// final slash: two that differ in nothing else are one file on many
    /// computers.
    // bounded: one per collected page or asset.
    pages: BTreeMap<String, String>,
}

impl Authored {
    /// Read the pages of a revision that holds what was collected only.
    pub(super) async fn read(collected: &RevisionView) -> Result<Self> {
        let mut rows = collected
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?route ?path WHERE {{ {} }} ORDER BY ?path",
                collected.pattern(
                    &format!(
                        "?page {} ?route ; {} ?path",
                        term("route"),
                        term("sourcePath")
                    ),
                    0
                )
            ))
            .await?;
        let mut authored = Self::default();
        while let Some(row) = rows.next().await? {
            if let (Term::Literal(route), Term::Literal(path)) =
                (&row["route"], &row["path"])
            {
                authored.add(route.value(), path.value());
            }
        }
        Ok(authored)
    }

    fn add(&mut self, route: &str, path: &str) {
        self.pages
            .entry(Self::key(route))
            .or_insert_with(|| path.to_owned());
    }

    fn key(route: &str) -> String {
        route
            .trim_end_matches("index.html")
            .trim_end_matches('/')
            .to_lowercase()
    }

    /// The file whose page is at `route`.
    pub(super) fn at(&self, route: &str) -> Option<&str> {
        self.pages.get(&Self::key(route)).map(String::as_str)
    }

    /// The file whose page is where a thing of `kind` at `route`, or one of
    /// its parts, would be.
    pub(super) fn within(&self, kind: Kind, route: &str) -> Option<&str> {
        kind.parts()
            .iter()
            .find_map(|part: &Part| self.at(&part.beneath(route)))
    }
}

#[cfg(test)]
impl Authored {
    pub(super) fn of(pages: &[(&str, &str)]) -> Self {
        let mut authored = Self::default();
        for (route, path) in pages {
            authored.add(route, path);
        }
        authored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_at_a_part_takes_the_address_of_the_whole() {
        let authored = Authored::of(&[
            ("persona/Mate/", "persona/Mate.md"),
            (
                "persona/pilot/-/stories/",
                "persona/pilot/-/stories.md",
            ),
            ("persona/cook/recipes/", "persona/cook/recipes.md"),
        ]);
        let within = |route| authored.within(Kind::Persona, route);
        assert_eq!(within("persona/mate/"), Some("persona/Mate.md"));
        assert_eq!(
            within("persona/pilot/"),
            Some("persona/pilot/-/stories.md")
        );
        assert_eq!(within("persona/cook/"), None);
        assert_eq!(within("persona/mat/"), None);
    }
}
