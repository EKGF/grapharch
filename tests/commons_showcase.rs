#[path = "support/http.rs"]
mod http;
#[path = "support/showcase_rdf.rs"]
mod showcase_rdf;

use {
    anyhow::Result,
    grapharch::publication::{
        app::showcases,
        core::dataset::Dataset,
        renderers::registry::Publisher,
    },
    tokio::{io::AsyncWriteExt, net::TcpListener},
};

/// The ontology document of the HTTP family fixture.
const FAMILY_ONTOLOGY: &str = r##"@prefix owl:<http://www.w3.org/2002/07/owl#> .
@prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
@prefix dct:<http://purl.org/dc/terms/> .
<https://www.omg.org/spec/Commons/Classifiers/> a owl:Ontology; rdfs:label "Example ontology"@en; dct:description "Remote source example."@en .
<https://www.omg.org/spec/Commons/Classifiers/Thing> a owl:Class; rdfs:label "Example thing"@en; dct:description "A documented thing."@en; rdfs:isDefinedBy <https://www.omg.org/spec/Commons/Classifiers/> ."##;

#[tokio::test]
async fn http_family_showcase_renders_after_sources_disappear() -> Result<()> {
    let (html, _) = family_publication("").await?;
    assert!(
        html.contains("Example thing") && html.contains("A documented thing.")
    );
    Ok(())
}

#[tokio::test]
async fn formal_family_profile_nests_chapters_and_omits_review_material()
-> Result<()> {
    let (_, typst) = family_publication(r#"
<urn:http:profile> ga:w3cFrontMatter false ; ga:familyOverview false ;
    ga:coverageAppendix false ; ga:familyPlacement <urn:http:clause> ; ga:familyBaseOrder 11 ;
    ga:placement <urn:http:clause> .
<urn:http:clause> a ga:Placement ; ga:component <urn:http:clause-component> ; ga:order 10 .
<urn:http:clause-component> a ga:Component ; dct:title "Ontologies" ; ga:fragment <urn:http:clause-body> .
<urn:http:clause-body> a ga:Fragment ; ga:subject <urn:http:edition> ; ga:contribution <urn:http:authored> ;
    ga:format "text/markdown" ; ga:body "The library comprises these ontologies." .
<urn:http:scope> ga:include <urn:http:edition> .
<urn:http:definitions> a ga:Processor .
<urn:http:authored> a ga:Contribution ; ga:processor <urn:http:definitions> ; ga:project <urn:http:project> ;
    ga:source "project.ttl" ; ga:revision "1" .
"#).await?;
    assert!(!typst.contains("[#text(\"Abstract\")]"));
    assert!(!typst.contains("Status of This Document"));
    assert!(!typst.contains("Documentation coverage"));
    assert!(!typst.contains("Explore the"));
    let clause = typst
        .find("#heading(level: 1)[#text(\"Ontologies\")]")
        .expect("authored clause");
    let chapter = typst
        .find("#heading(level: 2)[#text(\"Example ontology\")]")
        .expect("nested chapter");
    assert!(clause < chapter);
    Ok(())
}

#[tokio::test]
async fn authored_figures_are_numbered_and_captioned_in_their_chapter()
-> Result<()> {
    let (html, typst) = family_publication(r#"
<urn:http:project> ga:collector <urn:http:overview-image> .
<urn:http:overview-image> a ga:CollectorUse ; ga:collectorType ga:ImageCollector ;
    ga:source "figures/overview.png" ; ga:sourcePath "figures/overview.png" ; ga:asset <urn:http:overview-asset> .
<https://www.omg.org/spec/Commons/Classifiers/> ga:figure <urn:http:second>, <urn:http:first> .
<urn:http:first> a ga:Figure ; ga:asset <urn:http:overview-asset> ; ga:order 1 ;
    dct:title "Overview of the [Example] Ontology" .
<urn:http:second> a ga:Figure ; ga:asset <urn:http:overview-asset> ; ga:order 2 ;
    dct:title "Detail of the Example Ontology" .
<urn:http:profile> ga:classDiagrams false .
"#).await?;
    let first = typst
        .find("#figure(image(\"assets/")
        .expect("numbered PDF figure");
    assert!(typst[first..].starts_with("#figure(image(\"assets/"));
    let caption = typst
        .find("caption: [#text(\"Overview of the [Example] Ontology\")]")
        .expect("first caption");
    let second = typst
        .find("caption: [#text(\"Detail of the Example Ontology\")]")
        .expect("second caption");
    let chapter = typst
        .find("#text(\"Example ontology\")]")
        .expect("chapter heading");
    let term = typst.find("Example thing").expect("term entry");
    assert!(chapter < caption && caption < second && second < term);
    assert!(!typst.contains("ga-theme.diagram_focus_fill"));
    assert!(html.contains(
        "<figcaption>Overview of the [Example] Ontology</figcaption></figure>"
    ));
    assert!(html.contains("<figure class=\"ga-figure\"><img src=\"assets/"));
    Ok(())
}

#[tokio::test]
async fn pdf_class_diagrams_take_the_theme_palette_and_font() -> Result<()> {
    let (_, typst) = family_publication("").await?;
    assert!(typst.contains("ga-theme.diagram_focus_fill.to-hex()"));
    assert!(typst.contains("ga-theme.diagram_font"));
    assert!(!typst.contains("font-family=\\\"Arial\\\""));
    Ok(())
}

async fn family_publication(extra: &str) -> Result<(String, String)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/ontology.ttl", listener.local_addr()?);
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await?;
        http::read_request_headers(&mut stream).await?;
        let body = FAMILY_ONTOLOGY;
        stream
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: \
                     text/turtle\r\nContent-Length: {}\r\nConnection: \
                     close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await?;
        anyhow::Ok(())
    });
    let source = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        source.path().join("project.ttl"),
        family_definitions(extra).as_bytes(),
    )
    .await?;
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(8, 4, image::Rgb([200, 220, 240]))
        .write_to(&mut png, image::ImageFormat::Png)?;
    async_fs_io::ensure_dir(source.path().join("figures")).await?;
    async_fs_io::write_bytes(
        source.path().join("figures/overview.png"),
        (png.into_inner()).as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("showcase.ttl"),
        (format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
             .\n<urn:test:showcase> a ga:Showcase ; ga:definitionsPath \
             \"project.ttl\" ; ga:showcaseProject <urn:http:project> ; \
             ga:showcaseTargets ( <urn:http:target> <urn:http:review> ) ; \
             ga:rdfDocument <{url}> .\n<{url}> ga:format \"text/turtle\" .\n"
        ))
        .as_ref(),
    )
    .await?;
    let cache = tempfile::tempdir()?;
    let (dataset, plans) =
        showcases::family(&source.path().join("showcase.ttl"), cache.path())
            .await?;
    assert_eq!(plans.len(), 2);
    server.await??;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    dataset.export(archive.clone()).await?;
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let publications = showcases::publish(
        &Publisher::new(restored).with_edition(
            grapharch::publication::core::pdf_name::Edition::Default,
        ),
        &plans,
        output.path(),
    )
    .await?;
    assert_eq!(publications.len(), 2);
    let publication = &publications[0];
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    let typst =
        tokio::fs::read_to_string(publications[1].directory.join("main.typ"))
            .await?;
    assert!(
        tokio::fs::read(publication.pdf().expect("published PDF edition"))
            .await?
            .starts_with(b"%PDF-")
    );
    Ok((html, typst))
}

#[tokio::test]
async fn published_commons_inventory_is_a_verified_pinned_copy_of_the_omg_urls()
-> Result<()> {
    // www.omg.org refuses non-browser clients, so the showcase reads pinned
    // copies; each keeps its authoritative URL and a SHA-256 digest.
    let documents =
        showcase_rdf::documents("examples/omg-commons/showcase.ttl")?;
    assert_eq!(documents.len(), 24);
    for (url, format) in &documents {
        assert!(
            url.starts_with("https://www.omg.org/spec/Commons/") &&
                url.ends_with(".rdf")
        );
        assert_eq!(format, "application/rdf+xml");
    }
    let copies = showcases::verify_copied_sources(std::path::Path::new(
        "examples/omg-commons/showcase.ttl",
    ))
    .await?;
    assert_eq!(copies.len(), 24);
    Ok(())
}

#[tokio::test]
async fn a_recorded_copy_replaces_the_network_for_its_rdf_document()
-> Result<()> {
    // The URL is unroutable: the family must read the verified copy.
    let url = "https://omg.invalid/spec/Commons/20250801/Example.ttl";
    let body = FAMILY_ONTOLOGY;
    let digest = {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(body.as_bytes()))
    };
    let source = tempfile::tempdir()?;
    async_fs_io::ensure_dir(source.path().join("sources")).await?;
    async_fs_io::write_bytes(
        source.path().join("sources/Example.ttl"),
        body.as_bytes(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("project.ttl"),
        family_definitions("").as_bytes(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("showcase.ttl"),
        (format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
             .\n<urn:test:showcase> a ga:Showcase ; ga:definitionsPath \
             \"project.ttl\" ; ga:showcaseProject <urn:http:project> ; \
             ga:showcaseTargets ( <urn:http:target> <urn:http:review> ) ; \
             ga:rdfDocument <{url}> ; ga:copiedSource [ ga:localPath \
             \"sources/Example.ttl\" ; ga:copiedFrom <{url}> ; \
             ga:contentDigest \"{digest}\" ] .\n<{url}> ga:format \
             \"text/turtle\" .\n"
        ))
        .as_bytes(),
    )
    .await?;
    let cache = tempfile::tempdir()?;
    let (dataset, plans) =
        showcases::family(&source.path().join("showcase.ttl"), cache.path())
            .await?;
    assert_eq!(plans.len(), 2);
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    dataset.export(archive.clone()).await?;
    let graph = tokio::fs::read_to_string(&archive).await?;
    assert!(
        graph.contains(url),
        "the copy keeps its document URL"
    );
    // A copy whose bytes no longer match its digest is refused.
    async_fs_io::write_bytes(
        source.path().join("sources/Example.ttl"),
        format!("{body}# edited\n").as_bytes(),
    )
    .await?;
    let refused =
        showcases::family(&source.path().join("showcase.ttl"), cache.path())
            .await;
    assert!(
        refused.is_err(),
        "an edited copy must not be collected"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "live OMG source acceptance; requires network"]
async fn live_commons_showcase_from_restored_kg() -> Result<()> {
    let started = std::time::Instant::now();
    let root = std::path::Path::new("output/commons-review");
    async_fs_io::ensure_dir(root).await?;
    let (dataset, plans) = showcases::family(
        std::path::Path::new("examples/omg-commons/showcase.ttl"),
        std::path::Path::new("output/cache/git"),
    )
    .await?;
    let archive = root.join("documentation.nq");
    dataset.export(archive.clone()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    assert_eq!(plans.len(), 2);
    let publications = showcases::publish(
        &Publisher::new(restored).with_edition(
            grapharch::publication::core::pdf_name::Edition::Default,
        ),
        &plans,
        root,
    )
    .await?;
    let publication = &publications[0];
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    let typst = tokio::fs::read_to_string(root.join("pdf/main.typ")).await?;
    assert!(typst.contains("// Theme: urn:omg-commons:theme:theme"));
    assert!(typst.contains("#image(\"cover-logo.svg\""));
    assert!(
        typst.contains("Copyright © 2022-2026, Object Management Group, Inc.")
    );
    assert!(typst.contains("[#text(\"Annex A: Deliverables\")]"));
    // OMG clauses 1 to 7 precede the ontologies, which form clause 8.
    let clauses = [
        "Scope",
        "Conformance",
        "References",
        "Terms and Definitions",
        "Symbols",
        "Additional Information",
        "Architecture",
        "Commons Ontologies",
    ]
    .map(|title| {
        typst
            .find(&format!("#heading(level: 1)[#text(\"{title}\")]"))
            .unwrap_or_else(|| panic!("clause {title}"))
    });
    assert!(clauses.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(typst.contains("[#text(\"Annex B: Examples\")]"));
    assert!(typst.contains("#text(\"(informative)\")"));
    // Tables 6-1, 7-1 and 7-2 plus each ontology's metadata and details
    // tables (one metadata-only About table) are captioned, numbered
    // tables, numbered within their chapter.
    assert_eq!(
        typst
            .matches("#figure(kind: table, supplement: [Table]")
            .count(),
        50
    );
    assert!(typst.contains(
        "caption: [#text(\"Description Logic Expressions Notation\")]"
    ));
    // Authored tables share the chapter-relative numbering (Table 6.1).
    assert!(typst.contains(
        "numbering: ga-table-numbering, caption: [#text(\"Description Logic \
         Expressions Notation\")]"
    ));
    // Annex B's authored figure follows the 24 overview figures.
    assert!(
        typst.contains("caption: [#text(\"Example product composition\")]")
    );
    // OMG's 24 overview figures replace the per-term class diagrams; Annex B
    // adds the 25th.
    assert_eq!(
        typst.matches("#figure(image(\"assets/").count(),
        25
    );
    assert!(typst.contains(
        "caption: [#text(\"Business Authorizations Ontology Overview\")]"
    ));
    assert!(!typst.contains("ga-theme.diagram_focus_fill"));
    assert!(
        tokio::fs::read_to_string(
            publication.directory.join("cmns-txt/index.html")
        )
        .await?
        .contains(
            "<figcaption>Overview of the Text Datatype Ontology</figcaption>"
        )
    );
    assert!(!typst.contains("Status of This Document"));
    assert!(typst.contains("#set page(numbering: \"i\")"));
    assert!(typst.contains("#set page(numbering: \"1\")"));
    assert!(html.contains("Roles and Compositions"));
    // Clause 8 tables: numbered metadata and details tables per ontology,
    // numbered within the chapter, with regional English labels and DL axioms.
    assert!(
        typst.contains("[#text(\"Commons Authorizations Ontology Details\")]")
    );
    assert!(
        typst
            .contains("#text(\" (authorisation@en-GB, authorization@en-US)\")")
    );
    assert!(typst.contains("numbering: ga-table-numbering"));
    assert!(typst.contains("table_number_by_chapter: true"));
    assert!(typst.contains("#text(\" ∃ \")"));
    assert!(typst.contains("[#strong[#text(\"rdf:langString\")]"));
    assert!(!typst.contains("Not declared in collected sources"));
    assert!(
        tokio::fs::read(only_pdf(&root.join("pdf")))
            .await?
            .starts_with(b"%PDF-")
    );
    eprintln!(
        "Commons collection+restore+HTML/PDF: {:.2}s",
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// The one PDF edition published in `directory`.
#[allow(dead_code)]
fn only_pdf(directory: &std::path::Path) -> std::path::PathBuf {
    let mut pdfs = std::fs::read_dir(directory)
        .expect("PDF directory")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "pdf"))
        .collect::<Vec<_>>();
    assert_eq!(
        pdfs.len(),
        1,
        "one PDF edition in {}",
        directory.display()
    );
    pdfs.remove(0)
}

/// The publication definitions of the HTTP family fixture, with `extra`
/// statements appended.
fn family_definitions(extra: &str) -> String {
    format!(
        r##"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix gov:<https://ekgf.org/ontology/artifact-governance#> .
@prefix pub:<https://ekgf.org/ontology/artifact-publication#> .
@prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
@prefix dct:<http://purl.org/dc/terms/> .
@prefix sh:<http://www.w3.org/ns/shacl#> .
<urn:http:project> a ga:Project; dct:title "HTTP family"; ga:target <urn:http:target>, <urn:http:review> .
<urn:http:scope> a ga:Scope .
<urn:http:profile> a ga:Profile; pub:publishesFamily <urn:http:family> .
<urn:http:family> a gov:Family; rdfs:label "HTTP family" .
<urn:http:target> a ga:Target; dct:title "HTTP family"; dct:description "A remotely collected ontology reference."; rdfs:comment "Unofficial test preview."; ga:scope <urn:http:scope>; ga:profile <urn:http:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "target"; ga:destination "specification"; ga:publisher <urn:http:publisher>; ga:publicationStatus "Documentation Preview"; ga:publicationDate "2026-10-31"^^<http://www.w3.org/2001/XMLSchema#date>; ga:thisVersion <https://example.org/reference/>; ga:latestVersion <https://example.org/reference/>; ga:license <https://opensource.org/licenses/MIT> .
<urn:http:review> a ga:Target; dct:title "HTTP family"; dct:description "A remotely collected ontology reference."; rdfs:comment "Unofficial test preview."; ga:scope <urn:http:scope>; ga:profile <urn:http:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#SpecificationRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "review"; ga:destination "review"; ga:publisher <urn:http:publisher>; ga:publicationStatus "Documentation Preview"; ga:publicationDate "2026-10-31"^^<http://www.w3.org/2001/XMLSchema#date>; ga:thisVersion <https://example.org/reference/>; ga:latestVersion <https://example.org/reference/>; ga:license <https://opensource.org/licenses/MIT> .
<urn:http:publisher> a gov:Authority ; <https://ekgf.org/ontology/grapharch#slug> "example"; rdfs:label "Example publisher"; ga:shortName "Example"; ga:url "https://example.org/"; ga:accentColor "#2b5f9f" .
<https://www.omg.org/spec/Commons/Classifiers/> gov:inFamily <urn:http:family>; sh:declare [sh:prefix "cmns-cls"; sh:namespace "https://www.omg.org/spec/Commons/Classifiers/"] .
{extra}
"##
    )
}
