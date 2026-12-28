//! The readable anchors of the terms that one document describes, such as
//! `ekg-artgov-Authority`.
use {
    super::model::Plan,
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::Dataset,
        namespace::term,
        stable_route::NamedTermAnchor,
    },
    oxrdf::{NamedNode, Term},
    std::collections::{HashMap, HashSet},
};

/// A term where a document describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TermPlace {
    /// The anchor of its fragment at its placement.
    pub(super) fragment: String,
    pub(super) subject:  NamedNode,
    /// The `ga:termAnchor` of the fragment.
    pub(super) name:     String,
}

/// The readable anchor of each term, by the anchor of its fragment.
#[derive(Debug, Default)]
pub(super) struct TermAnchors(
    // bounded: `LINK_INDEX_ENTRIES`.
    HashMap<String, String>,
);

impl TermAnchors {
    /// What the numbered anchors of a specification start with.
    const NUMBERED: [&'static str; 2] = ["ga-table-", "ontology-card-title-"];
    /// The anchors with a hyphen that a specification gives its own parts.
    const OF_THE_PAGE: [&'static str; 12] = [
        "document-provenance",
        "grapharch-diagram-note",
        "publication-diagnostics",
        "quality-issues",
        "spec-search",
        "spec-search-kind",
        "spec-search-query",
        "spec-search-results",
        "spec-search-status",
        "spec-search-title",
        "toc-resizer",
        "toc-title",
    ];

    /// Name the `places`, given in document order. A term that is described
    /// more than once has its anchor at the first place. When two terms have
    /// one name, or something else in the document is `taken` it, each of
    /// them gets its name with a part of the hash of its IRI, so that no
    /// anchor leads to another term than it did before.
    pub(super) fn of(places: Vec<TermPlace>, taken: &HashSet<String>) -> Self {
        let mut first: HashSet<NamedNode> = HashSet::new(); // bounded: `places`.
        let places: Vec<TermPlace> = places
            .into_iter()
            .filter(|place| first.insert(place.subject.clone()))
            .collect(); // bounded: `places`.
        let mut uses: HashMap<String, usize> = HashMap::new(); // bounded: `places`.
        for place in &places {
            *uses.entry(place.name.clone()).or_default() += 1;
        }
        let mut anchors = HashMap::new(); // bounded: `places`.
        for place in places {
            let name = if uses[&place.name] == 1 && !taken.contains(&place.name)
            {
                place.name
            } else {
                let name = NamedTermAnchor::qualified(
                    &place.name,
                    place.subject.as_str(),
                );
                // The anchor of its fragment then remains the only one.
                if uses.contains_key(&name) || taken.contains(&name) {
                    continue;
                }
                name
            };
            anchors.insert(place.fragment, name);
        }
        Self(anchors)
    }

    /// The readable anchor of the term whose fragment is at `fragment`.
    pub(super) fn get(&self, fragment: &str) -> Option<&str> {
        self.0.get(fragment).map(String::as_str)
    }

    /// The anchors in the source content of `plan` that are one of `names`.
    // bounded: `names`.
    pub(super) async fn taken(
        plan: &Plan,
        names: &HashSet<&str>,
    ) -> Result<HashSet<String>> {
        let mut taken: HashSet<String> = Self::OF_THE_PAGE
            .iter()
            .filter(|id| names.contains(*id))
            .copied()
            .chain(names.iter().copied().filter(|name| {
                Self::NUMBERED.iter().any(|start| name.starts_with(start))
            }))
            .map(str::to_owned)
            .collect();
        if names.is_empty() {
            return Ok(taken);
        }
        let entries = Dataset::logical_pattern(
            &plan.handle.snapshot,
            &format!(
                "{} {} ?entry . ?entry {} ?fragment",
                plan.handle.id,
                term("entry"),
                term("fragment")
            ),
            0,
        );
        let anchors = plan.source.pattern(
            &format!(
                "?fragment {}|{} ?value",
                term("nativeAnchor"),
                term("headingAnchor")
            ),
            1,
        );
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?value WHERE {{ {entries} {anchors} }}"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let Term::Literal(value) = &row["value"] else {
                bail!("an original anchor must be a literal")
            };
            if names.contains(value.value()) {
                taken.insert(value.value().to_owned());
            }
        }
        // An HTML fragment keeps the anchors that its author gave it.
        let bodies = plan.source.pattern(
            &format!(
                "?fragment {} \"text/html\" ; {} ?value",
                term("format"),
                term("body")
            ),
            1,
        );
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?value WHERE {{ {entries} {bodies} }}"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let Term::Literal(value) = &row["value"] else {
                bail!("a fragment body must be a literal")
            };
            for (_, rest) in value
                .value()
                .match_indices(" id=\"")
                .map(|(at, found)| value.value().split_at(at + found.len()))
            {
                if let Some((id, _)) = rest.split_once('"') &&
                    names.contains(id)
                {
                    taken.insert(id.to_owned());
                }
            }
        }
        Ok(taken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(fragment: &str, subject: &str, name: &str) -> TermPlace {
        TermPlace {
            fragment: fragment.to_owned(),
            subject:  NamedNode::new_unchecked(format!(
                "https://example.org/{subject}"
            )),
            name:     name.to_owned(),
        }
    }

    #[test]
    fn a_term_has_its_anchor_where_it_is_first_described() {
        let anchors = TermAnchors::of(
            vec![
                place("one", "Pier", "hb-Pier"),
                place("two", "Pier", "hb-Pier"),
                place("three", "Quay", "hb-Quay"),
            ],
            &HashSet::new(),
        );
        assert_eq!(anchors.get("one"), Some("hb-Pier"));
        assert_eq!(anchors.get("two"), None);
        assert_eq!(anchors.get("three"), Some("hb-Quay"));
    }

    #[test]
    fn terms_with_one_name_are_told_apart_in_any_order() {
        let a = place("one", "a", "hb-old-Pier");
        let b = place("two", "b", "hb-old-Pier");
        let forward =
            TermAnchors::of(vec![a.clone(), b.clone()], &HashSet::new());
        let backward = TermAnchors::of(vec![b, a], &HashSet::new());
        for fragment in ["one", "two"] {
            let name = forward.get(fragment).unwrap();
            assert!(name.starts_with("hb-old-Pier-"), "{name}");
            assert_eq!(Some(name), backward.get(fragment));
        }
        assert_ne!(forward.get("one"), forward.get("two"));
    }

    #[test]
    fn an_anchor_of_the_author_is_not_taken_over() {
        let taken = HashSet::from(["hb-Pier".to_owned()]);
        let anchors =
            TermAnchors::of(vec![place("one", "Pier", "hb-Pier")], &taken);
        assert!(anchors.get("one").unwrap().starts_with("hb-Pier-"));
    }
}
