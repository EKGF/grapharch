//! Decide the one home of every data, schema and RDF file of a
//! zero-configuration build, before any of their pages is written.
use {
    anyhow::{Result, bail},
    grapharch_core::{dataset::identity, namespace::term, view::RevisionView},
    grapharch_documentors_pages::file_homes::{FileHomes, Placement},
    grapharch_documentors_rdf::RdfSource,
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// The repository files a property names on the resources that match
/// `selection`, with the resource, by path.
async fn resources(
    view: &RevisionView,
    path_property: &str,
    selection: &str,
) -> Result<BTreeMap<String, NamedNode>> {
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT ?resource ?path WHERE {{ {} }} ORDER BY ?path",
            view.pattern(
                &format!(
                    "{selection} ?resource {} ?path",
                    term(path_property)
                ),
                0
            )
        ))
        .await?;
    let mut found = BTreeMap::new(); // bounded: the discovery source budget.
    while let Some(row) = rows.next().await? {
        let (Term::NamedNode(resource), Term::Literal(path)) =
            (&row["resource"], &row["path"])
        else {
            bail!("{path_property} must link a resource to a path")
        };
        found.insert(path.value().to_owned(), resource.clone());
    }
    Ok(found)
}

/// Every file's home: an RDF file's own page holds it, whichever section
/// that is; another schema file is homed in Schemas and any other data
/// file in Datasets.
pub(super) async fn decide(
    view: &RevisionView,
    project: &NamedNode,
    sources: &[RdfSource],
) -> Result<FileHomes> {
    let mut homes = FileHomes::default();
    for source in sources.iter().filter(|source| source.has_page()) {
        homes.place(
            &source.relative,
            Placement::decide(
                source.home_page,
                source.model.as_ref().map(|(kind, _)| kind.section()),
                false,
            ),
            source.page(project),
        )?;
    }
    let schemas = resources(view, "schemaPath", "").await?;
    // The use case dataset's files have their home on its own page.
    let catalogued = format!(
        "{} <http://www.w3.org/ns/dcat#distribution> ?resource .",
        identity("data-catalog", &[project.as_str()])
    );
    for (path, distribution) in
        resources(view, "distributionPath", &catalogued).await?
    {
        if homes.get(&path).is_some() || schemas.contains_key(&path) {
            continue;
        }
        homes.place(
            &path,
            Placement::Dataset,
            identity("dataset-page", &[
                project.as_str(),
                distribution.as_str(),
            ]),
        )?;
    }
    for (path, schema) in schemas {
        homes.place(
            &path,
            Placement::Schema,
            identity("schema-page", &[
                project.as_str(),
                schema.as_str(),
            ]),
        )?;
    }
    Ok(homes)
}
