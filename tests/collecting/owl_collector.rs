//! The OWL Collector Suite maps OWL Functional, Manchester, OWL/XML and
//! OWL/JSON documents to the same statements the RDF serializations of the
//! ontology contribute, and reports what it cannot map.
use {
    grapharch_collectors_owl::OwlFile,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        file_identity::testing::graph_writer,
        issue_kind::IssueKind,
    },
    oxrdf::Term,
    std::{collections::BTreeSet, path::PathBuf, sync::Arc},
};

const FIXTURES: &str = "tests/fixtures/ontology-formats";

fn fixture(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURES)
        .join(file)
}

/// The ontology's own statements and the issue codes one collector leaves.
async fn collect(
    collector: Arc<dyn Collector>,
) -> anyhow::Result<(BTreeSet<String>, BTreeSet<String>)> {
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 2, 1024 * 1024)?;
    collector.collect(&writer).await?;
    drop(writer);
    worker.await??;
    let mut statements = BTreeSet::new();
    let mut rows = dataset
        .select(
            "SELECT ?s ?p ?o WHERE { GRAPH ?g { ?s ?p ?o } \
             FILTER(STRSTARTS(STR(?s), \"https://example.org/pizza\")) }"
                .to_owned(),
        )
        .await?;
    while let Some(row) = rows.next().await? {
        statements.insert(format!("{} {} {}", row["s"], row["p"], row["o"]));
    }
    let mut codes = BTreeSet::new();
    let mut rows = dataset
        .select(
            "SELECT ?kind WHERE { GRAPH ?g { ?d \
             <http://www.w3.org/ns/shacl#sourceConstraintComponent> ?kind } }"
                .to_owned(),
        )
        .await?;
    while let Some(row) = rows.next().await? {
        let Term::NamedNode(kind) = &row["kind"] else {
            panic!("an issue's kind is an IRI")
        };
        codes.insert(IssueKind::from_iri(kind)?.code());
    }
    Ok((statements, codes))
}

fn owl(file: &str) -> anyhow::Result<Arc<dyn Collector>> {
    Ok(Arc::new(
        OwlFile::new(
            "urn:project:test",
            "urn:collector:owl",
            fixture(file),
        )?
        .as_content(),
    ))
}

#[tokio::test]
async fn every_owl_syntax_maps_to_the_turtle_statements() -> anyhow::Result<()>
{
    let (expected, _) = collect(Arc::new(
        RdfFile::new(
            "urn:project:test",
            "urn:collector:rdf",
            fixture("pizza.ttl"),
        )?
        .as_content(),
    ))
    .await?;
    assert_eq!(expected.len(), 25);
    for file in [
        "pizza.ofn",
        "pizza.omn",
        "pizza.owx",
        "pizza.owj",
        "pizza.owjl",
    ] {
        let (statements, codes) = collect(owl(file)?).await?;
        assert_eq!(statements, expected, "{file}");
        assert!(codes.is_empty(), "{file} reported {codes:?}");
    }
    Ok(())
}

#[tokio::test]
async fn an_unreadable_owl_document_is_skipped_with_an_issue()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("broken.ofn");
    async_fs_io::write_bytes(
        &path,
        b"Ontology(<https://example.org/pizza>\nSubClassOf(".as_ref(),
    )
    .await?;
    let (statements, codes) = collect(Arc::new(
        OwlFile::new("urn:project:test", "urn:collector:owl", path)?
            .as_content(),
    ))
    .await?;
    assert!(statements.is_empty(), "{statements:?}");
    assert!(
        codes
            .iter()
            .any(|code| code.contains("invalid-owl-file-skipped")),
        "{codes:?}"
    );
    Ok(())
}

#[tokio::test]
async fn an_rdf_document_is_refused_by_the_owl_collector() -> anyhow::Result<()>
{
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 2, 1024 * 1024)?;
    let error = OwlFile::new(
        "urn:project:test",
        "urn:collector:owl",
        fixture("pizza.owl"),
    )?
    .collect(&writer)
    .await
    .unwrap_err();
    assert!(
        format!("{error:#}").contains("RDF Collector Suite"),
        "{error:#}"
    );
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn an_unmapped_axiom_is_reported_and_the_rest_is_kept()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("partial.ofn");
    async_fs_io::write_bytes(
        &path,
        b"Prefix(:=<https://example.org/pizza#>)\n\
          Ontology(<https://example.org/pizza>\n\
          Declaration(Class(:Pizza))\n\
          Declaration(Class(:Food))\n\
          AnnotationAssertion(rdfs:subClassOf :Pizza :Food)\n\
          )\n"
        .as_ref(),
    )
    .await?;
    let (statements, codes) = collect(Arc::new(
        OwlFile::new("urn:project:test", "urn:collector:owl", path)?
            .as_content(),
    ))
    .await?;
    assert!(
        statements.iter().any(|statement| {
            statement.starts_with(
            "<https://example.org/pizza#Food> \
             <http://www.w3.org/1999/02/22-rdf-syntax-ns#type>"
        )
        }),
        "{statements:?}"
    );
    assert!(
        codes
            .iter()
            .any(|code| code.contains("owl-construct-not-mapped")),
        "{codes:?}"
    );
    Ok(())
}

#[tokio::test]
async fn import_locations_the_graph_cannot_hold_are_reported()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("imports.owjl");
    async_fs_io::write_bytes(
        &path,
        concat!(
            r#"{"owlJson":"1","ontology":"<https://example.org/pizza>","#,
            r#""imports":["<https://example.org/a>","#,
            r#"["<https://example.org/b>","b.owjl"]]}"#,
            "\n"
        )
        .as_bytes(),
    )
    .await?;
    let (statements, codes) = collect(Arc::new(
        OwlFile::new("urn:project:test", "urn:collector:owl", path)?
            .as_content(),
    ))
    .await?;
    for imported in ["a", "b"] {
        assert!(
            statements.contains(&format!(
                "<https://example.org/pizza> \
                 <http://www.w3.org/2002/07/owl#imports> \
                 <https://example.org/{imported}>"
            )),
            "{statements:?}"
        );
    }
    assert_eq!(codes.len(), 1, "{codes:?}");
    assert!(
        codes
            .iter()
            .any(|code| code.contains("owl-import-locations-dropped")),
        "{codes:?}"
    );
    Ok(())
}

/// Protégé and ROBOT write forms that the W3C grammar does not have. They mean
/// the same as their standard forms, and each place is reported.
#[tokio::test]
async fn the_forms_that_only_the_owl_api_writes_are_read_and_reported()
-> anyhow::Result<()> {
    let header = "Prefix: : <https://example.org/pizza#>\nPrefix: rdfs: \
                  <http://www.w3.org/2000/01/rdf-schema#>\nOntology: \
                  <https://example.org/pizza>\nAnnotationProperty: \
                  rdfs:comment\nObjectProperty: :topping\nObjectProperty: \
                  :base\nClass: :Food\n";
    let dir = tempfile::tempdir()?;
    let read = async |name: &str, body: &str| -> anyhow::Result<_> {
        let path = dir.path().join(name);
        async_fs_io::write_bytes(&path, format!("{header}{body}").as_bytes())
            .await?;
        collect(Arc::new(
            OwlFile::new("urn:project:test", "urn:collector:owl", path)?
                .as_content(),
        ))
        .await
    };
    let (standard, codes) = read(
        "standard.omn",
        "Class: :Pizza\n    HasKey: :topping :base\n",
    )
    .await?;
    assert!(codes.is_empty(), "{codes:?}");
    let reported = BTreeSet::from(["owl-form-outside-grammar".to_owned()]);
    let (commas, codes) = read(
        "commas.omn",
        "Class: :Pizza\n    HasKey: :topping, :base\n",
    )
    .await?;
    assert_eq!(codes, reported);
    // The identifier of the key's list depends on the file.
    let shapes = |statements: BTreeSet<String>| -> BTreeSet<String> {
        statements
            .iter()
            .map(|statement| {
                statement
                    .split(' ')
                    .map(|term| {
                        if term.starts_with("<urn:grapharch:skolem:") {
                            "_"
                        } else {
                            term
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    };
    assert_eq!(shapes(commas), shapes(standard));
    for (name, body) in [
        (
            "expression.omn",
            "Class: :topping some :Food\n    SubClassOf: :Food\n",
        ),
        (
            "inverse.omn",
            "ObjectProperty: inverse (:topping)\n    Domain: :Food\n",
        ),
        (
            "annotations.omn",
            "Class: Annotations: rdfs:comment \"Draft\" :Pizza\n",
        ),
    ] {
        let (statements, codes) = read(name, body).await?;
        assert_eq!(codes, reported, "{name}");
        assert!(
            statements.iter().any(|statement| {
                statement.contains("https://example.org/pizza#Food")
            }),
            "{name}: {statements:?}"
        );
    }
    Ok(())
}
