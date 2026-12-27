//! Repeated anonymous values are ordered by their content, never by their
//! blank-node identity, source revision or triple order, so table rows,
//! numbered query sections and their anchors are stable across builds.
use {
    anyhow::Result,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        documentor::Documentor,
        file_identity::testing::graph_writer,
        view::RevisionView,
    },
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    grapharch_rdf_io::rdf::{DatasetWriter, Prefixes, RdfDocument, RdfSyntax},
    oxrdf::{BlankNode, GraphName, NamedNode, NamedOrBlankNode, Term, Triple},
    std::{
        collections::{BTreeMap, HashMap, HashSet},
        sync::Arc,
    },
};

const DPROD: &str = include_str!("../fixtures/shacl-sparql/dprod-schedule.ttl");
const DPROD_SHAPE: &str =
    "https://ekgf.org/dprod/spec/develop/contracts/shapes/ScheduleShape";

const ORDERED: &str = r#"
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<urn:ordered> a sh:NodeShape ;
  rdfs:label "ordered shape" ;
  sh:sparql [ sh:order 2 ; sh:message "Alpha." ;
    sh:select "SELECT $this WHERE { $this <urn:a> ?a }" ] ;
  sh:sparql [ sh:order 1 ; sh:message "Omega." ;
    sh:select "SELECT $this WHERE { $this <urn:z> ?z }" ] ;
  sh:sparql [ sh:message "Unordered." ;
    sh:select "SELECT $this WHERE { $this <urn:u> ?u }" ] .
"#;

/// Rewrite Turtle as N-Triples with permuted blank-node labels and the
/// triples in a different order.
async fn permuted(turtle: &str, rotate: usize) -> Result<String> {
    let triples: Vec<_> = RdfDocument::turtle(turtle, "urn:test:permuted")
        .quads()
        .await?
        .into_iter()
        .map(Triple::from)
        .collect();
    let mut labels = HashMap::new();
    for triple in &triples {
        for term in [Term::from(triple.subject.clone()), triple.object.clone()]
        {
            if let Term::BlankNode(blank) = term {
                let next = labels.len();
                labels.entry(blank).or_insert(next);
            }
        }
    }
    let count = labels.len();
    let relabel = |blank: &BlankNode| {
        BlankNode::new_unchecked(format!("b{}", count - labels[blank]))
    };
    let mut triples: Vec<_> = triples
        .into_iter()
        .map(|triple| {
            let subject = match &triple.subject {
                NamedOrBlankNode::BlankNode(blank) => relabel(blank).into(),
                subject => subject.clone(),
            };
            let object = match &triple.object {
                Term::BlankNode(blank) => relabel(blank).into(),
                object => object.clone(),
            };
            Triple::new(subject, triple.predicate, object)
        })
        .collect();
    triples.reverse();
    let rotate = rotate % triples.len();
    triples.rotate_left(rotate);
    let mut writer = DatasetWriter::new(
        Vec::new(),
        RdfSyntax::NTriples,
        &Prefixes::default(),
    )
    .await?;
    for triple in triples {
        writer
            .write(&triple.in_graph(GraphName::DefaultGraph))
            .await?;
    }
    Ok(String::from_utf8(writer.finish().await?)?)
}

/// Document `subject` from one source collected under `source`.
async fn body(
    source: &str,
    file: &str,
    text: &str,
    subject: &str,
) -> Result<String> {
    let directory = tempfile::tempdir()?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 1024 * 1024)?;
    let path = directory.path().join(file);
    async_fs_io::write_bytes(&path, (text).as_ref()).await?;
    RdfFile::new("urn:p", source, path)?
        .collect(&writer)
        .await?;
    let documentor = AnnotatedTermDocumentor::new(
        dataset.clone(),
        dataset.snapshot_for("urn:p").await?,
        "urn:p",
        NamedNode::new(subject)?,
        "en",
        Arc::new(BTreeMap::new()),
        Arc::new(HashSet::new()),
    )?
    .with_source_annotations();
    documentor.document(&writer).await?;
    let snapshot = dataset.snapshot_for("urn:p").await?;
    let body = RevisionView::new(dataset.clone(), snapshot)
        .text(&documentor.fragment_id(), "body")
        .await?;
    drop(writer);
    worker.await??;
    Ok(body)
}

fn captions(body: &str) -> Vec<String> {
    body.split("SPARQL query ")
        .skip(1)
        .filter_map(|section| {
            let (number, section) = section.split_once("\n\n")?;
            let caption = section.split_once("\n\n")?.0;
            Some(format!("{number}: {caption}"))
        })
        .collect()
}

#[tokio::test]
async fn anonymous_values_ignore_blank_identity_and_triple_order() -> Result<()>
{
    let reference =
        body("urn:source-a", "schedule.ttl", DPROD, DPROD_SHAPE).await?;
    assert_eq!(captions(&reference).len(), 4, "{reference}");
    for rotate in [0, 7, 31] {
        let variant = body(
            &format!("urn:source-{rotate}"),
            "schedule.nt",
            &permuted(DPROD, rotate).await?,
            DPROD_SHAPE,
        )
        .await?;
        assert_eq!(reference, variant, "rotation {rotate}");
    }
    Ok(())
}

#[tokio::test]
async fn query_sections_follow_order_then_content() -> Result<()> {
    let body = body("urn:o", "ordered.ttl", ORDERED, "urn:ordered").await?;
    assert_eq!(captions(&body), [
        "1: Omega.",
        "2: Alpha.",
        "3: Unordered."
    ]);
    let dprod = body_captions().await?;
    assert_eq!(dprod, {
        let mut sorted = dprod.clone();
        sorted.sort_by(|a, b| a[3..].cmp(&b[3..]));
        sorted
    });
    Ok(())
}

/// The DPROD schedule queries carry no `sh:order`, so their message text
/// orders them.
async fn body_captions() -> Result<Vec<String>> {
    Ok(captions(
        &body("urn:d", "schedule.ttl", DPROD, DPROD_SHAPE).await?,
    ))
}

const CLASS: &str = r#"
@prefix ex: <https://example.org/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
ex:Core a owl:Class ; rdfs:label "Core" ;
  rdfs:subClassOf ex:Parent ,
    [ a owl:Restriction ; owl:onProperty ex:alpha ; owl:someValuesFrom ex:A ] ,
    [ a owl:Restriction ; owl:onProperty ex:beta ; owl:allValuesFrom ex:B ] ,
    [ a owl:Restriction ; owl:onProperty ex:gamma ;
      owl:someValuesFrom [ a owl:Restriction ; owl:onProperty ex:delta ;
        owl:someValuesFrom ex:D ] ] ;
  owl:equivalentClass [ owl:unionOf ( ex:A ex:B ) ] .
ex:CoreShape a sh:NodeShape ; sh:targetClass ex:Core ;
  sh:property [ sh:path ex:name ; sh:datatype xsd:string ; sh:maxCount 1 ] ,
    [ sh:path ex:code ; sh:datatype xsd:string ; sh:minCount 1 ] ,
    [ sh:path ex:part ; sh:class ex:Part ] .
"#;

#[tokio::test]
async fn class_diagrams_ignore_blank_identity_and_triple_order() -> Result<()> {
    let subject = "https://example.org/Core";
    let reference = body("urn:class-a", "class.ttl", CLASS, subject).await?;
    assert!(
        reference.contains("\"id\":\"expression-"),
        "anonymous expressions keep content-derived identities: {reference}"
    );
    assert!(
        reference.contains("property-shape-"),
        "{reference}"
    );
    assert!(!reference.contains("skolem"), "{reference}");
    for rotate in [0, 5, 23] {
        let variant = body(
            &format!("urn:class-{rotate}"),
            "class.nt",
            &permuted(CLASS, rotate).await?,
            subject,
        )
        .await?;
        assert_eq!(reference, variant, "rotation {rotate}");
    }
    Ok(())
}

/// One anonymous value may state many facts, as a scenario that lists
/// hundreds of example values does; all of them are documented.
#[tokio::test]
async fn an_anonymous_value_with_hundreds_of_facts_is_documented() -> Result<()>
{
    let mut source = String::from(
        "@prefix ex: <https://example.org/> .\n<urn:arrivals> a ex:Story ; \
         ex:scenario [ a ex:Scenario ; ex:then [ a ex:State",
    );
    for vessel in 0..700 {
        source.push_str(&format!(
            " ;\n  ex:sighting [ a ex:Sighting ; ex:vessel \
             \"vessel-{vessel:03}\" ]"
        ));
    }
    source.push_str(" ] ] .\n");
    let body = body(
        "urn:arrivals",
        "arrivals.ttl",
        &source,
        "urn:arrivals",
    )
    .await?;
    for vessel in [0, 64, 699] {
        assert!(
            body.contains(&format!("vessel-{vessel:03}")),
            "vessel {vessel} is missing"
        );
    }
    Ok(())
}

/// One term may state hundreds of facts, as the scheme of a large thesaurus
/// names each of its top concepts.
#[tokio::test]
async fn a_term_with_hundreds_of_facts_is_documented() -> Result<()> {
    let mut source = String::from(
        "@prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n<urn:quays> \
         a skos:ConceptScheme",
    );
    for quay in 0..700 {
        source.push_str(&format!(
            " ;\n  skos:hasTopConcept <urn:quay-{quay:03}>"
        ));
    }
    source.push_str(" .\n");
    let body = body(
        "urn:quays-site",
        "quays.ttl",
        &source,
        "urn:quays",
    )
    .await?;
    for quay in [0, 512, 699] {
        assert!(
            body.contains(&format!("quay-{quay:03}")),
            "quay {quay} is missing"
        );
    }
    Ok(())
}
