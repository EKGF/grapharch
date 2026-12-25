//! Index pinned references without joining independent contribution
//! memberships.
use {
    super::{Catalog, Plan, node},
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::{HashMap, HashSet},
};

#[derive(Default)]
struct Owners {
    // bounded: at most LINK_INDEX_ENTRIES associations and
    // REFERENCE_INDEX_BYTES.
    entries:      HashMap<Term, HashSet<NamedNode>>,
    associations: usize,
    bytes:        usize,
}
impl Owners {
    fn insert(&mut self, source: Term, owner: NamedNode) -> Result<()> {
        if self
            .entries
            .get(&source)
            .is_some_and(|owners| owners.contains(&owner))
        {
            return Ok(());
        }
        self.associations += 1;
        self.bytes += source.to_string().len() + owner.as_str().len();
        ensure!(
            self.associations <=
                grapharch_core::family_limits::LINK_INDEX_ENTRIES &&
                self.bytes <=
                    grapharch_core::family_limits::REFERENCE_INDEX_BYTES,
            "website reference ownership exceeds budget"
        );
        self.entries.entry(source).or_default().insert(owner);
        Ok(())
    }
}

pub(super) async fn read(plan: &Plan, catalog: &mut Catalog) -> Result<()> {
    let owners = owners(plan, catalog).await?;
    let fields = plan.source.pattern(
        &format!(
            "?ref <http://purl.org/dc/terms/identifier> ?original ; {} ?url . \
             OPTIONAL {{ ?ref {} ?path }} OPTIONAL {{ ?ref {} ?asset }} \
             OPTIONAL {{ ?ref {} ?presentation }}",
            grapharch_core::namespace::term("url"),
            grapharch_core::namespace::term("sourcePath"),
            grapharch_core::namespace::term("asset"),
            grapharch_core::namespace::term("imagePresentation")
        ),
        0,
    );
    let mut rows = plan
        .dataset
        .select(format!(
            "SELECT DISTINCT ?ref ?original ?url ?path ?asset ?presentation \
             WHERE {{ {fields} }}"
        ))
        .await?;
    let mut bytes = 0usize;
    while let Some(row) = rows.next().await? {
        let Some(pages) = owners.entries.get(&row["ref"]) else {
            continue
        };
        let Term::Literal(original) = &row["original"] else {
            anyhow::bail!("reference identifier must be literal")
        };
        let Term::Literal(url) = &row["url"] else {
            anyhow::bail!("reference URL must be literal")
        };
        let path = match row.get("path") {
            Some(Term::Literal(v)) => v.value().to_owned(),
            None => String::new(),
            _ => anyhow::bail!("reference path must be literal"),
        };
        let asset = row
            .get("asset")
            .map(node)
            .transpose()?
            .map(|id| id.as_str().to_owned());
        let interactive = if let Some(presentation) = row.get("presentation") {
            ensure!(
                matches!(presentation, Term::Literal(value) if value.value() == "interactive-svg") &&
                    asset.is_some(),
                "invalid SVG image presentation hint"
            );
            true
        } else {
            false
        };
        for owner in pages {
            bytes += original.value().len() + url.value().len() + path.len();
            ensure!(
                bytes <= grapharch_core::family_limits::REFERENCE_INDEX_BYTES &&
                    catalog.references.len() <
                        grapharch_core::family_limits::LINK_INDEX_ENTRIES,
                "website reference index exceeds budget"
            );
            let key = (owner.as_str().into(), original.value().into());
            if interactive {
                catalog.presentations.insert(key.clone());
            }
            let value = (path.clone(), url.value().into(), asset.clone());
            if let Some(previous) =
                catalog.references.insert(key, value.clone())
            {
                ensure!(
                    previous == value,
                    "conflicting website reference metadata"
                );
            }
        }
    }
    Ok(())
}

/// The pages that show each reference: its source, or what that is part of.
async fn owners(plan: &Plan, catalog: &Catalog) -> Result<Owners> {
    let relation = async |name: &str| {
        let pattern = plan.source.pattern(
            &format!(
                "?source {} ?object",
                grapharch_core::namespace::term(name)
            ),
            0,
        );
        plan.dataset
            .select(format!(
                "SELECT DISTINCT ?source ?object WHERE {{ {pattern} }}"
            ))
            .await
    };
    let mut sources = Sources::default();
    let mut rows = relation("reference").await?;
    while let Some(row) = rows.next().await? {
        let page = matches!(
            &row["source"],
            Term::NamedNode(source)
                if catalog.pages.contains_key(source.as_str())
        );
        sources.add(row["source"].clone(), row["object"].clone(), page)?;
    }
    let mut rows = relation("partOf").await?;
    while let Some(row) = rows.next().await? {
        if let Term::NamedNode(page) = &row["object"] &&
            catalog.pages.contains_key(page.as_str())
        {
            sources.part_of(&row["source"], page)?;
        }
    }
    Ok(sources.owners)
}

/// The references by the source that has them. A site has many more parts
/// than parts with references, so only those of the latter are kept.
#[derive(Default)]
struct Sources {
    // bounded: at most LINK_INDEX_ENTRIES references and
    // REFERENCE_INDEX_BYTES.
    references: HashMap<Term, Vec<Term>>,
    count:      usize,
    bytes:      usize,
    owners:     Owners,
}

impl Sources {
    /// Add a reference of `source`, which may be a `page` itself.
    fn add(&mut self, source: Term, reference: Term, page: bool) -> Result<()> {
        if let (true, Term::NamedNode(page)) = (page, &source) {
            self.owners.insert(reference.clone(), page.clone())?;
        }
        self.count += 1;
        self.bytes += source.to_string().len() + reference.to_string().len();
        ensure!(
            self.count <= grapharch_core::family_limits::LINK_INDEX_ENTRIES &&
                self.bytes <=
                    grapharch_core::family_limits::REFERENCE_INDEX_BYTES,
            "website references exceed budget"
        );
        self.references.entry(source).or_default().push(reference);
        Ok(())
    }

    /// Let `page` show the references of `source`, if it has any.
    fn part_of(&mut self, source: &Term, page: &NamedNode) -> Result<()> {
        for reference in self.references.get(source).into_iter().flatten() {
            self.owners.insert(reference.clone(), page.clone())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use {
        super::Sources,
        oxrdf::{NamedNode, Term},
    };

    fn node(name: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("urn:harbour:{name}"))
    }

    #[test]
    fn parts_without_references_take_no_room() {
        let mut sources = Sources::default();
        let reference = Term::from(node("reference"));
        sources
            .add(node("quay").into(), reference.clone(), true)
            .unwrap();
        sources
            .add(node("part").into(), reference.clone(), false)
            .unwrap();
        let page = node("page");
        sources.part_of(&node("part").into(), &page).unwrap();
        for part in 0..=grapharch_core::family_limits::LINK_INDEX_ENTRIES {
            sources
                .part_of(&node(&format!("part-{part}")).into(), &page)
                .unwrap();
        }
        assert_eq!(
            sources.owners.entries[&reference],
            [node("quay"), page].into()
        );
        assert_eq!(sources.owners.entries.len(), 1);
    }
}
