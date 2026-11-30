//! The quick RDF reference: one page per collected RDF file, documenting the
//! named typed subjects it contributes first.
use {
    super::{
        discover::Inventory,
        document::{has_home, label},
        quads::{quad, title_quad},
    },
    crate::publication::{
        dataset::{Dataset, Stage, identity},
        document::{
            AnnotatedTermDocumentor,
            Documentor,
            class_diagram::ClassDiagrams,
            namespace_bindings::NamespaceBindings,
        },
        term,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, ensure},
    oxrdf::{Literal, NamedNode, Term},
    std::{
        collections::{BTreeMap, HashSet},
        sync::Arc,
    },
};

pub(super) async fn rdf_pages(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &NamedNode,
    inventory: &Inventory,
    has_code: bool,
    class_diagrams: ClassDiagrams,
) -> Result<()> {
    let snapshot = dataset
        .snapshot_document_input_for(project.as_str())
        .await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?s WHERE {{ {} FILTER(isIRI(?s) && \
             !STRSTARTS(STR(?s), \"urn:grapharch:\")) }} ORDER BY ?s LIMIT \
             20001",
            view.pattern("?s a ?kind", 0)
        ))
        .await?;
    let mut known = HashSet::new(); // bounded: 20,000 named RDF subjects.
    while let Some(row) = rows.next().await? {
        ensure!(
            known.len() < 20_000,
            "quick reference exceeds 20,000 subjects; configure a scoped \
             publication"
        );
        if let Term::NamedNode(subject) = &row["s"] {
            known.insert(subject.clone());
        }
    }
    let known = Arc::new(known);
    let prefixes = Arc::new(
        NamespaceBindings::well_known()
            .read_declarations(dataset, &view)
            .await?
            .into_map(),
    );
    let mut has_home = has_home(dataset, &view).await?;
    let mut any = false;
    let mut documented: BTreeMap<NamedNode, String> = BTreeMap::new(); // bounded: shared 20,000 subject budget.
    let mut models = super::rdf_models::ModelIndexes::default();
    for path in inventory
        .files
        .iter()
        .filter(|path| super::discover::rdf(path))
    {
        let relative = crate::publication::collect::page::source_path(
            &inventory.root,
            path,
        )?;
        let collector =
            identity("quick-source", &[project.as_str(), &relative]);
        let source_snapshot = dataset
            .snapshot_for_processor(project.as_str(), collector.as_str())
            .await?;
        let source_view =
            RevisionView::new(dataset.clone(), source_snapshot.clone());
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?s WHERE {{ {} FILTER(isIRI(?s) && \
                 !STRSTARTS(STR(?s), \"urn:grapharch:\")) }} ORDER BY ?s",
                source_view.pattern("?s a ?kind", 0)
            ))
            .await?;
        let mut terms = Vec::new(); // bounded: shared 20,000 subject budget.
        let mut aliases = std::collections::BTreeSet::new(); // bounded: 256 source pages.
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(subject) = &row["s"] {
                ensure!(
                    terms.len() < 20_000,
                    "reference exceeds subject budget"
                );
                if let Some(owner) = documented.get(subject) {
                    aliases.insert(owner.clone());
                } else {
                    documented.insert(subject.clone(), relative.clone());
                    terms.push(subject.clone());
                }
            }
        }
        if terms.is_empty() {
            if !aliases.is_empty() {
                super::aliases::collect(writer, project, &relative, aliases)
                    .await?;
            }
            continue;
        }
        any = true;
        let page = identity("quick-rdf-page", &[project.as_str(), &relative]);
        let model = if has_home {
            super::rdf_models::ModelKind::of(&source_view).await?
        } else {
            None
        };
        let kind = model.as_ref().map(|(kind, _)| *kind);
        let title = if let Some(root) =
            model.as_ref().map(|(_, root)| root).or(terms.first())
        {
            label(&source_view, root).await?
        } else {
            None
        }
        .unwrap_or_else(|| {
            path.file_stem()
                .unwrap()
                .to_string_lossy()
                .replace(['-', '_'], " ")
        });
        let slug = crate::publication::collect::page::slug(&relative);
        let route = match kind {
            _ if !has_home => {
                has_home = true;
                String::new()
            },
            Some(kind) => format!("{}{slug}/", kind.route()),
            None => format!("reference/{slug}/"),
        };
        let placement = match kind {
            Some(kind) if !route.is_empty() => {
                models
                    .add(
                        project,
                        kind,
                        &page,
                        (&title, &relative),
                        terms.len(),
                    )?
                    .to_vec()
            },
            _ => Vec::new(),
        };
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                "urn:grapharch:quick-rdf-pages",
                &relative,
                snapshot.as_str(),
                Stage::Document,
            )
            .await?;
        for q in [
            quad(&page, "type", term("Page")),
            title_quad(&page, &title),
            quad(
                &page,
                "sourcePath",
                Literal::new_simple_literal(&relative),
            ),
            quad(&page, "route", Literal::new_simple_literal(route)),
            quad(&page, "navigationHidden", Literal::from(false)),
            quad(&page, "navigationOrder", Literal::from(500)),
        ]
        .into_iter()
        .chain(placement)
        {
            stream.write(q).await?;
        }
        for (order, subject) in terms.into_iter().enumerate() {
            let documentor = AnnotatedTermDocumentor::new(
                dataset.clone(),
                snapshot.clone(),
                project.as_str(),
                subject.clone(),
                "en",
                prefixes.clone(),
                known.clone(),
            )?
            .with_class_diagrams(class_diagrams.clone())
            .with_source_annotations();
            documentor.document(writer).await?;
            let fragment = documentor.fragment_id();
            let topic = identity("quick-rdf-topic", &[
                page.as_str(),
                subject.as_str(),
            ]);
            for q in [
                quad(&page, "topic", topic.clone()),
                quad(&topic, "fragment", fragment.clone()),
                quad(&fragment, "partOf", page.clone()),
                quad(&fragment, "order", Literal::from(order as u32)),
                quad(&topic, "type", term("Topic")),
            ] {
                stream.write(q).await?;
            }
            // Scope follows the real documented subject, not a synthetic class
            // assertion.
            stream
                .write(quad(
                    &identity("quick-scope", &[project.as_str()]),
                    "include",
                    subject,
                ))
                .await?;
        }
        stream.complete().await?;
    }
    models.write(writer, project).await?;
    ensure!(
        any || has_code ||
            inventory
                .files
                .iter()
                .any(|path| path.extension().is_some_and(|ext| ext == "md")),
        "no named typed RDF resources, Markdown pages or Rust source found; \
         select supported documentation sources"
    );
    Ok(())
}
