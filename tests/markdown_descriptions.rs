#[path = "support/definitions.rs"]
mod definitions_fixture;

use {
    anyhow::Result,
    grapharch::{
        app::ontology_family,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
    oxrdf::Literal,
    std::path::Path,
};

const DEFINITIONS: &str = r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix gov:<https://ekgf.org/ontology/artifact-governance#> .
@prefix pub:<https://ekgf.org/ontology/artifact-publication#> .
@prefix dct:<http://purl.org/dc/terms/> . @prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
@prefix sh:<http://www.w3.org/ns/shacl#> .
<urn:test:project> a ga:Project ; ga:target <urn:test:target> .
<urn:test:scope> a ga:Scope . <urn:test:profile> a ga:Profile ; pub:publishesFamily <urn:test:family> .
<urn:test:family> a gov:Family ; rdfs:label "Example family"@en .
<urn:test:reference> a gov:Reference ; gov:inFamily <urn:test:family> ; gov:refersTo <https://example.org/vocab/> .
<https://example.org/vocab/> sh:declare [sh:prefix "ex" ; sh:namespace "https://example.org/vocab/"] .
<urn:test:authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <https://ekgf.org/ontology/grapharch#slug> "ex" ; rdfs:label "Example Standards Council" ; ga:shortName "EX" .
<urn:test:target> a ga:Target ; dct:title "Rich ontology reference" ; dct:description "A Markdown annotation test." ; rdfs:comment "Test preview." ;
 ga:scope <urn:test:scope> ; ga:profile <urn:test:profile> ; ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "target" ; ga:destination "specification" ;
 ga:publisher <urn:test:authority> ; ga:publicationStatus "Draft" ; ga:publicationDate "2026-10-25"^^<http://www.w3.org/2001/XMLSchema#date> ; ga:thisVersion <https://example.org/spec/> ; ga:latestVersion <https://example.org/spec/> ."#;

fn sources(root: &Path, rich: &str, extra: &str) -> Result<()> {
    std::fs::create_dir(root.join("sources"))?;
    let value = Literal::new_language_tagged_literal(rich, "en")?;
    let identical = Literal::new_simple_literal(rich);
    std::fs::write(root.join("project.ttl"), DEFINITIONS)?;
    std::fs::write(
        root.join("sources/vocab.ttl"),
        format!(
            r#"
@prefix owl:<http://www.w3.org/2002/07/owl#> . @prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
@prefix ann:<https://ekgf.org/ontology/annotation#> . @prefix ex:<https://example.org/vocab/> .
ex: a owl:Ontology ; rdfs:label "Example ontology"@en ; rdfs:comment "Short ontology summary."@en ; ann:markdownDescription {value} .
ex:Class a owl:Class ; rdfs:label "A rich class"@en ; rdfs:comment "Short class definition."@en ; ann:markdownDescription {value}, {identical} ; ann:markdownDescription "Texte français non retenu."@fr .
ex:property a owl:ObjectProperty ; rdfs:label "A rich property"@en ; ann:markdownDescription {value} .
ex:individual a owl:NamedIndividual ; rdfs:label "A rich individual"@en ; ann:markdownDescription {value} .
ex:annotation a owl:AnnotationProperty ; rdfs:label "A rich annotation"@en ; ann:markdownDescription {value} .
ex:untagged a owl:DatatypeProperty ; rdfs:label "An untagged description"@en ; ann:markdownDescription "An untagged **rich** description." .
ex:foreign a owl:Class ; rdfs:label "Foreign-only rich text"@en ; ann:markdownDescription "Ne pas publier ce texte."@fr ; rdfs:comment "English plain description remains available."@en .
ex:plain a owl:DatatypeProperty ; rdfs:label "A plain property"@en ; rdfs:comment "Plain source description."@en .
{extra}
"#
        ),
    )?;
    Ok(())
}

async fn collect(root: &Path) -> Result<ontology_family::CollectedFamily> {
    ontology_family::collect(
        &root.join("sources"),
        &root.join("project.ttl"),
        "urn:test:project",
        "urn:test:target",
        2,
    )
    .await
}

#[tokio::test]
async fn markdown_annotations_render_from_restored_kg_without_duplicate_definitions()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let rich = "## Rich explanation\n\nA **source-authored** explanation with [reference](https://example.org/reference).\n\n- First item\n- Second item\n\n- [x] Reviewed\n\n| Name | Value |\n| --- | --- |\n| Example | 42 |\n\n```turtle\n# Not a heading\n<urn:example> <urn:predicate> \\\"literal\\\" .\n```\n\n### Details\n\nAn explanation remains text; it does not implement an axiom.\n";
    sources(source.path(), rich, "")?;
    let built = collect(source.path()).await?;
    let mut missing = built
        .dataset
        .select(
            "PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT ?d WHERE \
             { GRAPH ?g { ?d <http://www.w3.org/ns/shacl#sourceConstraintComponent> \
             ga:MissingSourceDefinition } }"
                .into(),
        )
        .await?;
    assert!(
        missing.next().await?.is_none(),
        "Markdown-only resources have supplied definitions"
    );
    let mut fragments = built.dataset.select("PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT ?body ?format ?source WHERE { GRAPH ?g { ?f ga:subject <https://example.org/vocab/Class> ; ga:body ?body ; ga:format ?format ; ga:contribution ?c . ?c ga:source ?source } }".into()).await?;
    let row = fragments
        .next()
        .await?
        .expect("source-linked term fragment");
    let body = row["body"].to_string();
    assert!(body.contains("source-authored"));
    assert!(!body.contains("Short class definition."));
    assert!(!body.contains("Texte français"));
    assert!(
        body.contains("**Rich explanation**") &&
            !body.contains("# Rich explanation"),
        "description headings are run-in headings of the term, not sections"
    );
    assert!(
        body.contains("# Not a heading"),
        "fenced code must remain intact"
    );
    assert_eq!(
        row["format"],
        Literal::new_simple_literal("text/markdown").into()
    );
    assert_eq!(
        row["source"],
        Literal::new_simple_literal("https://example.org/vocab/Class").into()
    );
    let mut originals = built.dataset.select("SELECT ?value WHERE { GRAPH ?g { <https://example.org/vocab/Class> <https://ekgf.org/ontology/annotation#markdownDescription> ?value } FILTER(LANG(?value) = 'en') }".into()).await?;
    let original = originals.next().await?.expect("retained source annotation");
    assert_eq!(
        original["value"],
        Literal::new_language_tagged_literal(rich, "en")?.into()
    );
    let out = tempfile::tempdir()?;
    let archive = out.path().join("documentation.nq");
    built.dataset.export(archive.clone()).await?;
    std::fs::remove_dir_all(source.path())?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, out.path())
        .await?
    else {
        panic!("publication required")
    };
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    assert!(html.contains("<strong>source-authored</strong>"));
    assert!(html.contains("href=\"https://example.org/reference\""));
    assert!(html.contains("type=\"checkbox\""));
    assert!(html.contains("Plain source description."));
    assert!(html.contains("English plain description remains available."));
    assert!(html.contains("An untagged <strong>rich</strong> description."));
    assert!(!html.contains("Ne pas publier ce texte."));
    let doc = scraper::Html::parse_document(&html);
    let headings = scraper::Selector::parse("h1,h2,h3,h4,h5,h6").unwrap();
    for text in ["Rich explanation", "Details"] {
        // The ontology's own introduction nests its headings under the
        // chapter; the term descriptions sharing this text must not.
        assert_eq!(
            doc.select(&headings)
                .filter(|h| h.text().collect::<String>().contains(text))
                .count(),
            1,
            "term description heading {text} must not become a section"
        );
        assert!(html.contains(&format!("<strong>{text}</strong>")));
    }
    let typst = std::fs::read_to_string(publication.typst_source())?;
    assert!(typst.contains("#heading(level: 3)"));
    assert!(typst.contains("#strong["));
    assert!(typst.contains("#list("));
    assert!(typst.contains("#ga-code(("));
    assert!(
        std::fs::read(publication.pdf().expect("published PDF edition"))?
            .starts_with(b"%PDF-")
    );
    Ok(())
}

#[tokio::test]
async fn distinct_selected_markdown_annotations_are_preserved_for_review()
-> Result<()> {
    let source = tempfile::tempdir()?;
    sources(
        source.path(),
        "Rich description.",
        "ex:Class ann:markdownDescription \"Conflicting English \
         description.\"@en . ex:Class <http://www.w3.org/2004/02/skos/core#prefLabel> \"Preferred one\"@en, \"Preferred two\"@en .",
    )?;
    let built = collect(source.path()).await?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(built.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("publication required")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(html.contains("Rich description."));
    assert!(html.contains("Conflicting English description."));
    assert!(
        publication
            .manifest
            .diagnostics
            .iter()
            .any(|d| d.code == "competing-source-annotations")
    );
    Ok(())
}

#[tokio::test]
async fn malicious_rich_html_is_retained_as_source_and_rejected_at_rendering()
-> Result<()> {
    let source = tempfile::tempdir()?;
    sources(
        source.path(),
        "## Rich explanation\n\n<script>alert('unsafe')</script>\n",
        "",
    )?;
    let built = collect(source.path()).await?;
    let out = tempfile::tempdir()?;
    let error = Publisher::new(built.dataset.clone())
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .with_policy(grapharch_core::build_policy::BuildPolicy::FailFast)
        .render(&built.plan, out.path())
        .await
        .err()
        .expect("a fail-fast build stops at raw HTML");
    assert!(format!("{error:#}").contains("raw-html-dropped"));
    assert!(!out.path().join("specification/index.html").exists());
    let mut diagnostics = built
        .dataset
        .select(
            "PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT \
             ?revision ?message WHERE { GRAPH ?g { ?d <http://www.w3.org/ns/shacl#sourceConstraintComponent> \
             ga:PublicationFailed ; ga:inputRevision ?revision ; \
             <http://www.w3.org/ns/shacl#resultMessage> ?message } }"
                .into(),
        )
        .await?;
    let diagnostic = diagnostics
        .next()
        .await?
        .expect("failed rendering must leave a pinned KG diagnostic");
    assert!(
        diagnostic["message"]
            .to_string()
            .contains("raw-html-dropped")
    );
    assert!(matches!(
        diagnostic["revision"],
        oxrdf::Term::NamedNode(_)
    ));
    Ok(())
}

#[tokio::test]
async fn malicious_rich_html_is_dropped_with_an_issue_in_a_lenient_build()
-> Result<()> {
    use grapharch::registry::renderers::PublishOutcome;
    let source = tempfile::tempdir()?;
    sources(
        source.path(),
        "## Rich explanation\n\n<script>alert('unsafe')</script>\n\nKept \
         prose.\n",
        "",
    )?;
    let built = collect(source.path()).await?;
    let out = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) =
        Publisher::new(built.dataset.clone())
            .with_edition(grapharch_core::pdf_name::Edition::Default)
            .render(&built.plan, out.path())
            .await?
    else {
        panic!("published")
    };
    assert!(
        publication
            .manifest
            .diagnostics
            .iter()
            .any(|issue| issue.code == "raw-html-dropped")
    );
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    assert!(
        !html.contains("<script>alert"),
        "source HTML never executes"
    );
    assert!(html.contains("Kept prose."));
    Ok(())
}

#[tokio::test]
async fn owl_documentors_prefer_markdown_over_plain_comments() -> Result<()> {
    use {
        grapharch_collectors_rdf::RdfFile,
        grapharch_core::{
            Collector,
            documentor::Documentor,
            file_identity::testing::graph_writer,
        },
        grapharch_documentors_vocabulary::OwlClassDocumentor,
    };
    let root = tempfile::tempdir()?;
    let path = root.path().join("ontology.ttl");
    std::fs::write(
        &path,
        r###"<urn:class> a <http://www.w3.org/2002/07/owl#Class> ; <http://www.w3.org/2000/01/rdf-schema#comment> "A short plain definition." ; <https://ekgf.org/ontology/annotation#markdownDescription> "## Rich class explanation\n\nA **source-authored** explanation."@en ."###,
    )?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new("urn:test:project", "urn:test:collector", path)?
        .collect(&writer)
        .await?;
    let input = dataset.snapshot_for("urn:test:project").await?;
    let documentor =
        OwlClassDocumentor::new(dataset.clone(), input, "urn:test:project")?;
    documentor.document(&writer).await?;
    let fragment = documentor.fragment_id(&oxrdf::NamedNode::new("urn:class")?);
    let mut rows = dataset.select(format!("SELECT ?body WHERE {{ GRAPH ?g {{ {fragment} <https://ekgf.org/ontology/grapharch#body> ?body }} }}")).await?;
    let row = rows.next().await?.expect("generated description");
    let oxrdf::Term::Literal(body) = &row["body"] else {
        panic!("description required")
    };
    assert_eq!(
        body.value()
            .split("\n\n```grapharch-class-diagram")
            .next()
            .unwrap(),
        "## Rich class explanation\n\nA **source-authored** explanation."
    );
    assert!(!body.value().contains("A short plain definition."));
    assert!(body.value().contains("```grapharch-class-diagram"));
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn single_ontology_front_matter_prefers_the_rich_annotation() -> Result<()>
{
    use grapharch::app::website;
    let source = tempfile::tempdir()?;
    let definition = definitions_fixture::edit_definitions(
        include_str!("../docs/grapharch.ttl"),
        &[
            "showcasesSource",
            "collector",
            "include",
            "navigation",
            "layout",
        ],
        None,
    )
    .await?;
    // An ontology of the project's own, with every annotation that a
    // specification needs.
    let own = |text: &str| {
        text.replace(
            "https://ekgf.org/ontology/grapharch",
            "https://example.org/harbour",
        )
    };
    let named = "\"https://ekgf.org/ontology/grapharch\"^^<http://www.w3.org/2001/XMLSchema#anyURI>";
    assert!(definition.contains(named), "{definition}");
    std::fs::write(
        source.path().join("grapharch.ttl"),
        definition.replace(named, "\"harbour.ttl\""),
    )?;
    let annotation = Literal::new_language_tagged_literal(
        "## Ontology narrative\n\nA **rich ontology explanation**.",
        "en",
    )?;
    let class = Literal::new_language_tagged_literal(
        "## Project narrative\n\nA **rich class explanation**.",
        "en",
    )?;
    std::fs::write(source.path().join("harbour.ttl"), format!("{}\n<https://example.org/harbour> <https://ekgf.org/ontology/annotation#markdownDescription> {annotation} .\n<https://example.org/harbour#Project> <https://ekgf.org/ontology/annotation#markdownDescription> {class} .\n", own(include_str!("../crates/grapharch-core/ontology/publication.ttl"))))?;
    std::fs::write(
        source.path().join("index.md"),
        "---\ntitle: Home\npermalink: /\ngrapharch:\n  subject: \
         urn:test:home\n---\n# Home\n",
    )?;
    let built = website::collect(
        source.path(),
        &source.path().join("grapharch.ttl"),
        "urn:grapharch:docs",
        "urn:grapharch:docs:website",
        2,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    built.dataset.export(archive.clone()).await?;
    std::fs::remove_dir_all(source.path())?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("publication required")
    };
    let html = std::fs::read_to_string(
        publication.directory.join("spec/develop/index.html"),
    )?;
    assert!(html.contains("<strong>rich ontology explanation</strong>"));
    assert!(html.contains("<strong>rich class explanation</strong>"));
    Ok(())
}

#[tokio::test]
async fn rich_term_revisions_reuse_persisted_contributions_when_unrelated_sources_change()
-> Result<()> {
    use grapharch::app::ontology_family::FamilySource;
    let root = tempfile::tempdir()?;
    sources(
        root.path(),
        "## Scope\n\nA **source-authored** description.",
        "",
    )?;
    let store = tempfile::tempdir()?;
    let dataset = Dataset::open(store.path().join("kg")).await?;
    let first = ontology_family::collect_from(
        dataset.clone(),
        FamilySource::Directory(&root.path().join("sources")),
        &root.path().join("project.ttl"),
        "urn:test:project",
        "urn:test:target",
        2,
    )
    .await?;
    let again = ontology_family::collect_from(
        dataset.clone(),
        FamilySource::Directory(&root.path().join("sources")),
        &root.path().join("project.ttl"),
        "urn:test:project",
        "urn:test:target",
        2,
    )
    .await?;
    assert_eq!(
        first.plan.id, again.plan.id,
        "unchanged source contributions must reuse their publication plan"
    );
    async fn revisions(dataset: &Dataset) -> Result<Vec<String>> {
        let mut rows = dataset.select("PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT DISTINCT ?revision WHERE { GRAPH ?g { ?c ga:source 'https://example.org/vocab/Class' ; ga:revision ?revision ; ga:processor ?p . ?p a ga:DocumentorUse } } ORDER BY ?revision".into()).await?;
        let mut result = Vec::new();
        while let Some(row) = rows.next().await? {
            result.push(row["revision"].to_string());
        }
        Ok(result)
    }
    let before = revisions(&dataset).await?;
    assert_eq!(before.len(), 1);
    std::fs::write(
        root.path().join("sources/unrelated.ttl"),
        "<urn:unrelated> <urn:note> \"An unrelated source observation.\" .",
    )?;
    ontology_family::collect_from(
        dataset.clone(),
        FamilySource::Directory(&root.path().join("sources")),
        &root.path().join("project.ttl"),
        "urn:test:project",
        "urn:test:target",
        2,
    )
    .await?;
    assert_eq!(
        before,
        revisions(&dataset).await?,
        "unrelated source changes must not churn the term's immutable \
         contribution"
    );
    Ok(())
}

#[tokio::test]
async fn unsafe_links_are_rejected_and_empty_rich_annotations_are_absent()
-> Result<()> {
    // An empty rich annotation is no text, like any empty literal: the
    // source's plain description is used instead.
    let empty = tempfile::tempdir()?;
    sources(empty.path(), "", "")?;
    collect(empty.path()).await?;
    let unsafe_link = tempfile::tempdir()?;
    sources(
        unsafe_link.path(),
        "[Unsafe link](javascript:alert(1))",
        "",
    )?;
    let built = collect(unsafe_link.path()).await?;
    let output = tempfile::tempdir()?;
    let error = Publisher::new(built.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await
        .err()
        .expect("unsafe rich links must fail");
    assert!(format!("{error:#}").contains("unresolved or unsupported link"));
    Ok(())
}

#[tokio::test]
async fn family_shape_annotation_counts_match_generated_reference_warnings()
-> Result<()> {
    let source = tempfile::tempdir()?;
    sources(
        source.path(),
        "A supplied description.",
        r#"
@prefix sh:<http://www.w3.org/ns/shacl#> .
ex:Shape a sh:PropertyShape ; sh:name "Required profile"@en ; sh:description "Names the profile expected by this shape."@en ; sh:path ex:property .
"#,
    )?;
    let built = collect(source.path()).await?;
    let mut missing = built
        .dataset
        .select(
            "PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT \
             ?diagnostic WHERE { GRAPH ?graph { ?diagnostic <http://www.w3.org/ns/shacl#sourceConstraintComponent> ?code } \
             FILTER(?code IN (ga:MissingSourceLabel, \
             ga:MissingSourceDefinition)) }"
                .into(),
        )
        .await?;
    assert!(
        missing.next().await?.is_none(),
        "SHACL annotations must satisfy source annotation checks"
    );
    let mut bodies = built
        .dataset
        .select(
            "PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT ?body \
             WHERE { GRAPH ?graph { ?fragment ga:body ?body } \
             FILTER(CONTAINS(?body, 'resources have no English source \
             definition')) }"
                .into(),
        )
        .await?;
    let row = bodies
        .next()
        .await?
        .expect("family source coverage summary");
    assert!(
        row["body"]
            .to_string()
            .contains("0 resources have no English source definition"),
        "coverage count and per-resource warnings must use same supported \
         predicates"
    );
    Ok(())
}

#[tokio::test]
async fn family_ontology_title_can_use_dublin_core_without_rdfs_label()
-> Result<()> {
    let source = tempfile::tempdir()?;
    sources(source.path(), "A supplied description.", "")?;
    let path = source.path().join("sources/vocab.ttl");
    let original = tokio::fs::read_to_string(&path).await?;
    async_fs_io::write_bytes(
        &path,
        (original.replace(
            "rdfs:label \"Example ontology\"@en",
            "<http://purl.org/dc/terms/title> \"Example ontology\"@en",
        ))
        .as_ref(),
    )
    .await?;
    let built = collect(source.path()).await?;
    assert_eq!(built.ontology_count, 1);
    Ok(())
}

#[path = "ontology_family/introduction.rs"]
mod introduction;

#[path = "ontology_family/qualified_counts.rs"]
mod qualified_counts;

#[path = "ontology_family/identity_table.rs"]
mod identity_table;

#[path = "ontology_family/dublin_core_dates.rs"]
mod dublin_core_dates;
