//! The decide pass: every reference recorded at collection is classified
//! once, before any page renders; rendering only applies the decisions.
use {
    super::{Catalog, Plan},
    anyhow::Result,
    grapharch_core::{
        namespace::term,
        reference::{Classification, ReferenceClassifier},
        rustdoc::Written,
    },
    oxrdf::Term,
    std::collections::HashMap,
};

/// Decisions keyed by page source and original reference.
pub(crate) type Decisions = HashMap<(String, String), Classification>;

/// Read the recorded references and their repository-file evidence.
pub(super) async fn read(plan: &Plan, catalog: &mut Catalog) -> Result<()> {
    let pattern = plan.source.pattern(
        &format!(
            "?reference a {} ; {} ?source ; {} ?original . OPTIONAL {{ \
             ?reference {} ?exists }} OPTIONAL {{ ?reference {} ?elsewhere }} \
             OPTIONAL {{ ?reference {} ?line }}",
            term("Reference"),
            term("referenceSource"),
            term("originalReference"),
            term("repositoryFileExists"),
            term("repositoryFileElsewhere"),
            term("sourceLine")
        ),
        0,
    );
    let mut rows = plan
        .dataset
        .select(format!(
            "SELECT DISTINCT ?source ?original ?exists ?elsewhere ?line WHERE \
             {{ {pattern} }}"
        ))
        .await?;
    // bounded: the capacity for references. A reference beyond it is decided
    // again when its page renders.
    let mut decisions = Decisions::new();
    while let Some(row) = rows.next().await? {
        let (Term::Literal(source), Term::Literal(original)) =
            (&row["source"], &row["original"])
        else {
            anyhow::bail!("reference source and original must be literals")
        };
        let key = (
            source.value().to_owned(),
            original.value().to_owned(),
        );
        if let Some(Term::Literal(line)) = row.get("line") {
            catalog.reference_lines.keep(
                &key,
                line.value().parse()?,
                plan.capacity.references,
            );
        }
        let missing = matches!(
            row.get("exists"),
            Some(Term::Literal(exists)) if exists.value() != "true"
        );
        // Only a file that is missing changes a decision.
        if missing {
            let elsewhere = match row.get("elsewhere") {
                Some(Term::Literal(path)) => Some(path.value().to_owned()),
                _ => None,
            };
            catalog.missing_files.insert(key.clone(), elsewhere);
        }
        let decided = decide(catalog, &key)?;
        if let Some(classification) = decided &&
            decisions.len() < plan.capacity.references
        {
            decisions.insert(key, classification);
        } else if missing &&
            catalog.missing_files.len() > plan.capacity.references
        {
            catalog.missing_files.remove(&key);
        }
    }
    catalog.decisions = decisions;
    Ok(())
}

/// Classify one reference of a page of this website, and report it when it
/// is broken: the report and its links are complete before any page renders.
fn decide(
    catalog: &Catalog,
    (source, original): &(String, String),
) -> Result<Option<Classification>> {
    let Some(page) = catalog
        .sources
        .get(source.as_str())
        .and_then(|id| catalog.pages.get(id))
        .filter(|page| !page.asset)
    else {
        return Ok(None);
    };
    // Rendering turns these into links to Rust items, and reports them.
    if catalog.rustdoc.enabled(page) {
        let written = Written::Destination(original);
        if written.is_path() && catalog.rustdoc.links(written, page, catalog) {
            return Ok(None);
        }
    }
    let lookup = super::super::reference_lookup::PageLookup { page, catalog };
    // A lookup failure surfaces when the page renders, with the page's own
    // context; record only decisions here.
    let Ok(classification) = ReferenceClassifier::new(&lookup).classify(
        original,
        &page.source,
        &page.route,
        false,
    ) else {
        return Ok(None);
    };
    if let Some(issue) = classification.issue(
        original,
        catalog.reference_lines.place(&page.source, original),
    ) {
        let unbuilt = catalog
            .missing_files
            .contains_key(&(source.clone(), original.clone())) &&
            catalog.unbuilt.reached(source, original).is_some();
        let issue = if unbuilt {
            issue.suggest(
                "Correct the error that stopped the target; the link needs no \
                 change",
            )
        } else {
            issue
        };
        catalog.issues.report_link(issue, original)?;
    }
    Ok(Some(classification))
}
