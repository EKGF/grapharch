use {
    super::{
        discover::Inventory,
        quads::{quad, title_quad},
    },
    crate::app::website::PageAddresses,
    anyhow::Result,
    grapharch_core::{
        Collector,
        dataset::{Dataset, Stage, identity},
        namespace::term,
        view::RevisionView,
        website_address::WebsiteAddress,
        writer::GraphWriter,
    },
    oxrdf::{Literal, NamedNode, Term},
};

pub(super) async fn title(
    dataset: &Dataset,
    view: &RevisionView,
    inventory: &Inventory,
    repository: Option<&str>,
    package: bool,
) -> Result<String> {
    // A manifest's package name is the project's own name for itself.
    if package && let Some(name) = repository {
        return Ok(name.to_owned());
    }
    let mut roots = dataset
        .select(format!(
            "SELECT DISTINCT ?s WHERE {{ {} }} ORDER BY ?s LIMIT 2",
            view.pattern("?s a <http://www.w3.org/2002/07/owl#Ontology>", 0)
        ))
        .await?;
    if let Some(row) = roots.next().await? &&
        roots.next().await?.is_none() &&
        let Term::NamedNode(subject) = &row["s"] &&
        let Some(label) = label(view, subject).await?
    {
        return Ok(label);
    }
    if let Some(name) = repository {
        return Ok(name.to_owned());
    }
    if let Some(home) = PageAddresses::home(view).await? {
        return grapharch_render_engine::page_title(view, &home).await;
    }
    Ok(inventory
        .root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Documentation")
        .replace(['-', '_'], " "))
}

/// The name of `subject` itself. That of a page about it counts only when no
/// other file names it.
pub(super) async fn label(
    view: &RevisionView,
    subject: &NamedNode,
) -> Result<Option<String>> {
    const TITLE: &str = "http://purl.org/dc/terms/title";
    for predicate in [
        TITLE,
        "http://www.w3.org/2004/02/skos/core#prefLabel",
        "http://www.w3.org/2000/01/rdf-schema#label",
        "http://www.w3.org/ns/shacl#name",
    ] {
        let values = view
            .values_beside_page(subject, &NamedNode::new_unchecked(predicate))
            .await?;
        if let Some(label) = english(&values) {
            return Ok(Some(label));
        }
    }
    let values = view
        .page_values(subject, &NamedNode::new_unchecked(TITLE))
        .await?;
    Ok(english(&values))
}

/// The first text among `values` in English or without a language.
fn english(values: &[Term]) -> Option<String> {
    values.iter().find_map(|value| {
        match value {
            Term::Literal(text)
                if grapharch_core::language_range::LanguageRange::english()
                    .selects(text) =>
            {
                Some(text.value().to_owned())
            },
            _ => None,
        }
    })
}

pub(super) async fn defaults(
    view: &RevisionView,
    writer: &GraphWriter,
    project: &NamedNode,
    target: &NamedNode,
    title: &str,
    repository: &super::plain::Repository<'_>,
    brand: &super::brand_assets::BrandAssets,
) -> Result<()> {
    let scope = identity("quick-scope", &[project.as_str()]);
    let profile = identity("quick-profile", &[project.as_str()]);
    // A hint about the repository counts instead of the one that was found.
    let found = match view.optional(project, "repository").await? {
        Some(_) => None,
        None => repository.web.as_ref(),
    };
    let mut stream = writer
        .begin_stage(
            project.as_str(),
            "urn:grapharch:quick-defaults",
            project.as_str(),
            "quick-defaults-v1",
            Stage::Document,
        )
        .await?;
    for q in [
        quad(project, "type", term("Project")),
        title_quad(project, title),
        quad(project, "target", target.clone()),
        quad(target, "type", term("Target")),
        title_quad(target, title),
        quad(target, "scope", scope.clone()),
        quad(target, "profile", profile.clone()),
        quad(
            target,
            "renderer",
            grapharch_core::definitions::Renderer::Website.iri(),
        ),
        quad(
            target,
            "destination",
            Literal::new_simple_literal("site"),
        ),
        quad(&scope, "type", term("Scope")),
        quad(&profile, "type", term("Profile")),
    ]
    .into_iter()
    .chain(brand.quads(project, &profile, title))
    .chain(repository.address.quads(target))
    .chain(
        repository
            .stated
            .map(|url| WebsiteAddress::statement(target, url)),
    )
    .chain(found.map(|url| {
        quad(
            project,
            "repository",
            NamedNode::new_unchecked(url.as_str()),
        )
    })) {
        stream.write(q).await?;
    }
    stream.complete().await
}

pub(super) async fn has_home(
    dataset: &Dataset,
    view: &RevisionView,
) -> Result<bool> {
    let mut rows = dataset
        .select(format!(
            "SELECT ?page WHERE {{ {} }} LIMIT 1",
            view.pattern(
                &format!(
                    "?page a {} ; {} \"\"",
                    term("Page"),
                    term("route")
                ),
                0
            )
        ))
        .await?;
    Ok(rows.next().await?.is_some())
}

pub(super) async fn home(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &NamedNode,
    title: &str,
) -> Result<()> {
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project.as_str()).await?,
    );
    if has_home(dataset, &view).await? {
        return Ok(());
    }
    let mut rows = dataset
        .select(format!(
            "SELECT ?path ?title WHERE {{ {} }} ORDER BY ?path",
            view.pattern(
                &format!(
                    "?page a {} ; {} ?path ; <http://purl.org/dc/terms/title> \
                     ?title",
                    term("Page"),
                    term("sourcePath")
                ),
                0
            )
        ))
        .await?;
    let left_out = PageAddresses::left_out(&view).await?;
    let mut body = format!("# {title}\n\n"); // bounded: AUTHORED_MAX_PAGES pages.
    while let Some(row) = rows.next().await? {
        if let (Term::Literal(path), Term::Literal(title)) =
            (&row["path"], &row["title"]) &&
            !left_out.contains(path.value())
        {
            body.push_str(&format!(
                "- [{}]({})\n",
                title.value().replace(['[', ']'], ""),
                path.value()
            ));
        }
    }
    let id = identity("quick-home", &[project.as_str()]);
    grapharch_collectors_markdown::MarkdownFile::generated(
        project.as_str(),
        "urn:grapharch:quick-home",
        grapharch_core::GeneratedPage {
            source: project.as_str(),
            id: &id,
            path: "index.md",
            title,
            route: "",
            body,
            revision: "quick-home-v1".into(),
        },
    )?
    .collect(writer)
    .await
}
