use {
    super::{
        discover::Inventory,
        quads::{quad, title_quad},
    },
    crate::publication::{
        collect::Collector,
        dataset::{Dataset, Stage, identity},
        term,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::Result,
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
    let mut pages = dataset
        .select(format!(
            "SELECT ?title WHERE {{ {} }} LIMIT 1",
            view.pattern(
                &format!(
                    "?page a {} ; {} \"\" ; <http://purl.org/dc/terms/title> \
                     ?title",
                    term("Page"),
                    term("route")
                ),
                0
            )
        ))
        .await?;
    if let Some(row) = pages.next().await? &&
        let Term::Literal(title) = &row["title"]
    {
        return Ok(title.value().to_owned());
    }
    Ok(inventory
        .root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Documentation")
        .replace(['-', '_'], " "))
}

pub(super) async fn label(
    view: &RevisionView,
    subject: &NamedNode,
) -> Result<Option<String>> {
    for predicate in [
        "http://purl.org/dc/terms/title",
        "http://www.w3.org/2004/02/skos/core#prefLabel",
        "http://www.w3.org/2000/01/rdf-schema#label",
        "http://www.w3.org/ns/shacl#name",
    ] {
        let mut rows = view
            .objects_by(subject, &NamedNode::new_unchecked(predicate))
            .await?;
        while let Some(row) = rows.next().await? {
            if let Term::Literal(value) = &row["value"] &&
                crate::publication::language_range::LanguageRange::english()
                    .selects(value) &&
                !value.value().trim().is_empty()
            {
                return Ok(Some(value.value().to_owned()));
            }
        }
    }
    Ok(None)
}

pub(super) async fn defaults(
    writer: &GraphWriter,
    project: &NamedNode,
    target: &NamedNode,
    title: &str,
    repository: &super::plain::Repository,
    overlay: Option<&NamedNode>,
    brand: &super::brand_assets::BrandAssets,
) -> Result<()> {
    let scope = identity("quick-scope", &[project.as_str()]);
    // An overlay is the generated target's profile, refining its defaults.
    let profile = overlay
        .cloned()
        .unwrap_or_else(|| identity("quick-profile", &[project.as_str()]));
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
            crate::publication::Renderer::Website.iri(),
        ),
        quad(
            target,
            "destination",
            Literal::new_simple_literal("site"),
        ),
        quad(
            project,
            "linkPolicy",
            term(repository.policy.term()),
        ),
        quad(
            project,
            crate::publication::heading_policy::POLICY_SETTING,
            term(repository.headings.term()),
        ),
        quad(&scope, "type", term("Scope")),
        quad(&profile, "type", term("Profile")),
    ]
    .into_iter()
    .chain(brand.quads(project, &profile, title))
    .chain(repository.web.as_ref().map(|url| {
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
    let mut body = format!("# {title}\n\n"); // bounded: discovery limits pages to 256.
    while let Some(row) = rows.next().await? {
        if let (Term::Literal(path), Term::Literal(title)) =
            (&row["path"], &row["title"])
        {
            body.push_str(&format!(
                "- [{}]({})\n",
                title.value().replace(['[', ']'], ""),
                path.value()
            ));
        }
    }
    let id = identity("quick-home", &[project.as_str()]);
    crate::publication::collect::MarkdownFile::generated(
        project.as_str(),
        "urn:grapharch:quick-home",
        crate::publication::collect::GeneratedPage {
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
