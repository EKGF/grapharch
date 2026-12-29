use {
    super::DefinedTerms,
    crate::{dataset::Dataset, view::RevisionView, writer::GraphWriter},
    anyhow::Result,
    oxrdf::{GraphName, NamedNode, Quad},
};

const PROJECT: &str = "urn:example:project";
const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const OWL: &str = "http://www.w3.org/2002/07/owl#";
const HARBOUR: &str = "https://example.org/harbour/";

/// The names of the classes, object properties and datatype properties that
/// `ontology` defines among `terms`: each an IRI, its kinds in OWL and the
/// ontologies it names.
async fn defined(
    ontology: &str,
    terms: &[(&str, &[&str], &[&str])],
) -> Result<[Vec<String>; 3]> {
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 8, 1024 * 1024)?;
    let mut stream = writer
        .begin(PROJECT, "urn:example:source", PROJECT, "1")
        .await?;
    for (iri, kinds, definers) in terms {
        let kinds = kinds.iter().map(|kind| (TYPE, format!("{OWL}{kind}")));
        let definers = definers
            .iter()
            .map(|iri| (super::IS_DEFINED_BY, (*iri).to_owned()));
        for (predicate, object) in kinds.chain(definers) {
            stream
                .write(Quad::new(
                    NamedNode::new(*iri)?,
                    NamedNode::new(predicate)?,
                    NamedNode::new(object)?,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
    }
    stream.complete().await?;
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(PROJECT).await?,
    );
    let terms = DefinedTerms::read(&view, &NamedNode::new(ontology)?).await?;
    drop(writer);
    worker.await??;
    Ok([
        terms.classes,
        terms.object_properties,
        terms.datatype_properties,
    ]
    .map(|terms| {
        terms
            .iter()
            .map(|term| term.as_str().rsplit(['#', '/']).next().unwrap().into())
            .collect()
    }))
}

#[tokio::test]
async fn a_term_that_names_no_ontology_belongs_to_the_one_it_extends()
-> Result<()> {
    let [classes, objects, data] = defined(HARBOUR, &[
        ("https://example.org/harbour/Ship", &["Class"], &[
            HARBOUR,
        ]),
        (
            "https://example.org/harbour/Berth",
            &["Class"],
            &[],
        ),
        (
            "https://example.org/harbour/moors",
            &["ObjectProperty"],
            &[],
        ),
        (
            "https://example.org/harbour/draught",
            &["DatatypeProperty"],
            &[],
        ),
        // Of another vocabulary, and named as part of this one.
        ("https://example.org/fleet/Tug", &["Class"], &[
            HARBOUR,
        ]),
        // In the namespace of this one, and named as part of another.
        ("https://example.org/harbour/Crew", &["Class"], &[
            "https://example.org/people/",
        ]),
        // Of other ontologies.
        ("https://example.org/fleet/Fleet", &["Class"], &[]),
        (
            "https://example.org/harbour/tide/High",
            &["Class"],
            &[],
        ),
        (
            "https://example.org/harbours/Port",
            &["Class"],
            &[],
        ),
        (
            "https://example.org/harbour/note",
            &["AnnotationProperty"],
            &[],
        ),
    ])
    .await?;
    assert_eq!(classes, ["Tug", "Berth", "Ship"]);
    assert_eq!(objects, ["moors"]);
    assert_eq!(data, ["draught"]);
    Ok(())
}

#[tokio::test]
async fn a_name_follows_a_hash_or_a_slash() -> Result<()> {
    for ontology in [
        "https://example.org/harbour",
        "https://example.org/harbour#",
    ] {
        let [classes, ..] = defined(ontology, &[
            ("https://example.org/harbour#Ship", &["Class"], &[
            ]),
            (
                "https://example.org/harbour/Berth",
                &["Class"],
                &[],
            ),
            ("https://example.org/harbour#", &["Class"], &[]),
        ])
        .await?;
        assert_eq!(classes, ["Ship", "Berth"], "{ontology}");
    }
    Ok(())
}

#[tokio::test]
async fn a_term_of_two_kinds_is_listed_once() -> Result<()> {
    for definers in [&[][..], &[HARBOUR]] {
        assert_eq!(
            defined(HARBOUR, &[(
                "https://example.org/harbour/Berth",
                &["DatatypeProperty", "Class"],
                definers
            )])
            .await?,
            [vec!["Berth".to_owned()], vec![], vec![]]
        );
    }
    Ok(())
}
