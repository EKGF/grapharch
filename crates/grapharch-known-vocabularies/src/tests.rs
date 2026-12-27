//! The provenance decision for each kind of copy.
use {
    super::{
        OntologyEvidence,
        Provenance,
        ProvenanceInput,
        Registry,
        TermDigests,
        VendoringOverrides,
    },
    grapharch_core::repository::forge::ForgeRepository,
    grapharch_rdf_io::rdf::RdfSyntax,
    oxrdf::NamedNode,
};

const SKOS: &str = "http://www.w3.org/2004/02/skos/core";
const UPSTREAM: &str = r#"
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<http://www.w3.org/2004/02/skos/core> a owl:Ontology .
skos:Concept a owl:Class ; rdfs:label "Concept"@en ;
    rdfs:comment """An idea or notion;
a unit of thought."""@en .
skos:prefLabel a owl:AnnotationProperty ; rdfs:label "preferred label"@en .
skos:broader a owl:ObjectProperty ; rdfs:label "has broader"@en ;
    owl:inverseOf [ a owl:ObjectProperty ] .
"#;

async fn triples(text: &str) -> Vec<oxrdf::Triple> {
    OntologyEvidence::parse_as(
        RdfSyntax::Turtle,
        text.as_bytes(),
        "urn:test:copy",
    )
    .await
    .unwrap()
}

async fn registry(authoritative: &str) -> Registry {
    let descriptions = format!(
        r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix kv: <https://ekgf.org/ontology/grapharch/known-vocabulary/> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix vann: <http://purl.org/vocab/vann/> .
kv:skos a ga:KnownVocabulary ;
    rdfs:label "SKOS" ;
    ga:knownOntology <{SKOS}> ;
    vann:preferredNamespaceUri "http://www.w3.org/2004/02/skos/core#" ;
    vann:preferredNamespacePrefix "skos" ;
    ga:specificationDocument <https://www.w3.org/TR/skos-reference/> ;
    ga:termAnchorTemplate "https://www.w3.org/TR/skos-reference/#{{localName}}" ;
    dct:publisher kv:w3c ;
    dct:license <https://www.w3.org/copyright/software-license-2023/> ;
    {authoritative}
    ga:knownVersion kv:skos-2009 .
kv:w3c rdfs:label "W3C" .
kv:skos-2009 owl:versionInfo "2009-08-18" ;
    dct:issued "2009-08-18" ;
    ga:distribution kv:skos-2009-rdf .
kv:skos-2009-rdf ga:retrievedFrom <http://www.w3.org/2004/02/skos/core.rdf> .
"#
    );
    let vocabulary = Registry::parse(&descriptions, "")
        .await
        .unwrap()
        .vocabularies[0]
        .clone();
    let upstream = OntologyEvidence::of_triples(
        &triples(UPSTREAM).await,
        &NamedNode::new_unchecked(SKOS),
        &vocabulary,
    );
    let digests = format!(
        "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n\
         <https://ekgf.org/ontology/grapharch/known-vocabulary/skos-2009-rdf> \
         ga:canonicalHash \"{}\" ; ga:termDigests \"{}\" .",
        upstream.hash,
        upstream.terms.render()
    );
    Registry::parse(&descriptions, &digests).await.unwrap()
}

async fn decide(
    registry: &Registry,
    copy: &str,
    repository: Option<&str>,
    overrides: &VendoringOverrides,
) -> Provenance {
    let ontology = NamedNode::new_unchecked(SKOS);
    let vocabulary = registry.by_ontology(&ontology).unwrap();
    let evidence = OntologyEvidence::of_triples(
        &triples(copy).await,
        &ontology,
        vocabulary,
    );
    let repository = repository
        .map(|remote| ForgeRepository::from_remote(remote).unwrap().unwrap());
    registry
        .decide(&ProvenanceInput {
            ontology: &ontology,
            evidence: Some(&evidence),
            repository: repository.as_ref(),
            overrides,
        })
        .unwrap()
}

/// The same statements, reformatted and reordered, with other blank node
/// labels.
const REFORMATTED: &str = r#"
@prefix s: <http://www.w3.org/2004/02/skos/core#> .
s:broader <http://www.w3.org/2002/07/owl#inverseOf> _:other ;
    <http://www.w3.org/2000/01/rdf-schema#label> "has broader"@en ;
    a <http://www.w3.org/2002/07/owl#ObjectProperty> .
_:other a <http://www.w3.org/2002/07/owl#ObjectProperty> .
s:prefLabel <http://www.w3.org/2000/01/rdf-schema#label> "preferred label"@en ; a <http://www.w3.org/2002/07/owl#AnnotationProperty> .
s:Concept <http://www.w3.org/2000/01/rdf-schema#comment> "An idea or notion;\na unit of thought."@en ;
    <http://www.w3.org/2000/01/rdf-schema#label> "Concept"@en ; a <http://www.w3.org/2002/07/owl#Class> .
<http://www.w3.org/2004/02/skos/core> a <http://www.w3.org/2002/07/owl#Ontology> .
"#;

#[tokio::test]
async fn identical_copy_is_vendored_whatever_its_formatting() {
    let registry = registry("").await;
    let decision =
        decide(&registry, REFORMATTED, None, &Default::default()).await;
    let Provenance::Vendored { vocabulary, version } = &decision else {
        panic!("{decision:?}")
    };
    assert_eq!(vocabulary.label, "SKOS");
    assert_eq!(version.label, "2009-08-18");
    assert!(decision.is_vendored());
}

#[tokio::test]
async fn modified_copy_is_own_with_its_differences() {
    let copy = UPSTREAM
        .replace("\"Concept\"@en ;", "\"Idea\"@en ;")
        .replace(
            "skos:prefLabel a owl:AnnotationProperty ; rdfs:label \"preferred \
             label\"@en .",
            "skos:hiddenNote a owl:AnnotationProperty .",
        );
    let decision = decide(
        &registry("").await,
        &copy,
        None,
        &Default::default(),
    )
    .await;
    let Provenance::Modified { diff: Some(diff), version, .. } = &decision
    else {
        panic!("{decision:?}")
    };
    assert_eq!(diff.added, ["hiddenNote"]);
    assert_eq!(diff.removed, ["prefLabel"]);
    assert_eq!(diff.changed, ["Concept"]);
    assert!(!decision.is_vendored());
    assert_eq!(
        decision.note(),
        format!(
            "Differs from upstream SKOS {}: adds 1 term, removes 1 term, \
             changes 1 term.",
            version.label
        )
    );
}

#[tokio::test]
async fn authoritative_source_repository_is_own_even_when_identical() {
    let registry =
        registry("ga:authoritativeSource <https://github.com/EKGF/skos> ;")
            .await;
    let decision = decide(
        &registry,
        UPSTREAM,
        Some("git@github.com:ekgf/SKOS.git"),
        &Default::default(),
    )
    .await;
    assert!(
        matches!(decision, Provenance::Authoritative { .. }),
        "{decision:?}"
    );
    let elsewhere = decide(
        &registry,
        UPSTREAM,
        Some("https://github.com/someone/skos"),
        &Default::default(),
    )
    .await;
    assert!(elsewhere.is_vendored(), "{elsewhere:?}");
}

#[tokio::test]
async fn overlay_declarations_override_both_ways() {
    let registry = registry("").await;
    let namespace = NamedNode::new_unchecked("http://www.w3.org/2004/02/skos/");
    let own = VendoringOverrides::declared(vec![namespace], vec![], None);
    assert!(matches!(
        decide(&registry, UPSTREAM, None, &own).await,
        Provenance::DeclaredOwn { .. }
    ));
    // An ontology GraphArch does not know is declared vendored.
    let unknown = NamedNode::new_unchecked("https://example.org/copied");
    let spec = NamedNode::new_unchecked("https://example.org/spec");
    let vendored = VendoringOverrides::declared(
        vec![],
        vec![unknown.clone()],
        Some(spec.clone()),
    );
    let decision = registry
        .decide(&ProvenanceInput {
            ontology:   &unknown,
            evidence:   None,
            repository: None,
            overrides:  &vendored,
        })
        .unwrap();
    let Provenance::DeclaredVendored { upstream_spec, vocabulary, .. } =
        &decision
    else {
        panic!("{decision:?}")
    };
    assert_eq!(upstream_spec.as_ref(), Some(&spec));
    assert!(vocabulary.is_none());
    assert!(decision.is_vendored());
}

#[tokio::test]
async fn shipped_registry_is_complete() {
    let registry = Registry::shipped().await.unwrap();
    for vocabulary in registry.vocabularies() {
        for version in &vocabulary.versions {
            assert!(
                !version.distributions.is_empty(),
                "{}",
                version.node
            );
            for distribution in &version.distributions {
                assert!(
                    distribution.hash.is_some(),
                    "{} has no refreshed hash",
                    distribution.node
                );
            }
        }
    }
    let skos = registry
        .by_ontology(&NamedNode::new_unchecked(SKOS))
        .expect("SKOS is known");
    assert_eq!(skos.prefix, "skos");
    assert!(TermDigests::parse("a=0123456789abcdef").is_ok());
}

#[tokio::test]
async fn a_windows_checkout_with_crlf_literals_is_still_identical() {
    // Git's core.autocrlf rewrites the line breaks inside a multi-line
    // literal; the copy is still the published version.
    let checkout = UPSTREAM.replace('\n', "\r\n");
    let decision = decide(
        &registry("").await,
        &checkout,
        None,
        &Default::default(),
    )
    .await;
    assert!(
        matches!(decision, Provenance::Vendored { .. }),
        "{decision:?}"
    );
}

#[tokio::test]
async fn fibo_ontologies_are_placed_in_their_module() -> anyhow::Result<()> {
    let registry = super::Registry::shipped().await?;
    let placement = registry
        .placement(&oxrdf::NamedNode::new(
            "https://spec.edmcouncil.org/fibo/ontology/FND/Relations/Relations/",
        )?)?
        .expect("FIBO Foundations is a registered module");
    assert_eq!(placement.family.slug.as_str(), "fibo");
    assert_eq!(placement.module.2.as_str(), "fibo-fnd");
    Ok(())
}

/// A file in the directory that no list names would be left out of the
/// published ontology.
#[test]
fn every_ontology_file_is_listed() {
    let directory =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ontology");
    let present: std::collections::BTreeSet<String> =
        std::fs::read_dir(directory)
            .expect("ontology directory")
            .map(|entry| entry.expect("entry").file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
    let listed = super::ONTOLOGY_FILES
        .into_iter()
        .map(|file| file.name().to_owned())
        .collect();
    assert_eq!(present, listed);
}

/// A repository may hold a copy of these files, which a discovery passes
/// over like copies of the other files of the GraphArch ontology.
#[tokio::test]
async fn a_copy_of_either_file_is_recognised() -> anyhow::Result<()> {
    let directory = tempfile::tempdir()?;
    for file in super::ONTOLOGY_FILES {
        let path = directory.path().join(file.name());
        std::fs::write(&path, file.text())?;
        assert!(
            grapharch_core::ontology::is_copy(&path).await?,
            "{}",
            file.name()
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_known_term_has_a_prefixed_name() -> anyhow::Result<()> {
    let registry = Registry::shipped().await?;
    for (term, name) in [
        (
            "http://purl.org/dc/elements/1.1/date",
            Some("dc:date"),
        ),
        (
            "http://purl.org/dc/terms/license",
            Some("dcterms:license"),
        ),
        ("http://www.w3.org/2004/02/skos/core#", None),
        ("https://example.org/kite#Tail", None),
    ] {
        assert_eq!(
            registry.prefixed_name(term).as_deref(),
            name,
            "{term}"
        );
    }
    Ok(())
}
