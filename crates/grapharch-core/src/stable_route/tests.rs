use {
    super::{
        IriSlug,
        OntologySlug,
        SourcePath,
        TermAnchor,
        TermAnchors,
        namespace,
    },
    oxrdf::NamedNode,
};

#[test]
fn source_paths_that_hyphen_joining_conflated_stay_apart() {
    let first = SourcePath::new("a-b/c.ttl").unwrap();
    let second = SourcePath::new("a/b-c.ttl").unwrap();
    assert_eq!(first.as_str(), "a-b/c.ttl/");
    assert_eq!(second.as_str(), "a/b-c.ttl/");
    assert_eq!(
        SourcePath::new("a/bc.ttl").unwrap().as_str(),
        "a/bc.ttl/"
    );
    assert_eq!(
        SourcePath::new("ab/c.ttl").unwrap().as_str(),
        "ab/c.ttl/"
    );
    assert!(SourcePath::new("../x.ttl").is_err());
}

#[test]
fn a_term_is_anchored_by_its_local_name() {
    assert_eq!(
        TermAnchor::plain(
            "https://spec.edmcouncil.org/fibo/ontology/FND/Relations/Relations/hasName"
        )
        .as_str(),
        "term:hasName"
    );
    assert_eq!(
        TermAnchor::plain("http://www.w3.org/2004/02/skos/core#prefLabel")
            .as_str(),
        "term:prefLabel"
    );
    assert_eq!(
        TermAnchor::plain("urn:x:a.b").as_str(),
        "term:a.2eb"
    );
    assert_eq!(
        namespace("https://example.org/core#Berth"),
        "https://example.org/core#"
    );
}

#[test]
fn terms_sharing_a_local_name_keep_one_plain_anchor() {
    let own = NamedNode::new("https://example.org/core/Name").unwrap();
    let other = NamedNode::new("https://example.net/x#Name").unwrap();
    let single = NamedNode::new("https://example.org/core/Port").unwrap();
    let naming = NamedNode::new("https://example.org/core/").unwrap();
    let anchors = TermAnchors::new(Some(&naming), [&other, &own, &single]);
    assert_eq!(anchors.get(&own).unwrap().as_str(), "term:Name");
    assert_eq!(
        anchors.get(&single).unwrap().as_str(),
        "term:Port"
    );
    let qualified = anchors.get(&other).unwrap().as_str();
    assert!(qualified.starts_with("term:Name-"), "{qualified}");
    assert_eq!(qualified.len(), "term:Name-".len() + 16);
    // Without a naming IRI the first in IRI order keeps the plain anchor.
    let anchors = TermAnchors::new(None, [&own, &other]);
    assert_eq!(anchors.get(&other).unwrap().as_str(), "term:Name");
}

#[test]
fn a_readable_slug_keeps_the_meaningful_path_words() {
    for (iri, slug) in [
        (
            "https://spec.edmcouncil.org/fibo/ontology/FND/Relations/Relations/",
            "fibo-fnd-relations",
        ),
        (
            "https://spec.edmcouncil.org/fibo/ontology/BE/LegalEntities/LegalPersons/",
            "fibo-be-legal-entities-legal-persons",
        ),
        ("http://www.w3.org/2004/02/skos/core#", "skos-core"),
        ("https://ekgf.org/ontology/dprod/", "dprod"),
        ("https://example.org/harbour/", "harbour"),
        ("urn:example:notes", "example-notes"),
        ("https://w3id.org/x/v1.2/Core.ttl", "x-core"),
    ] {
        assert_eq!(
            OntologySlug::readable(iri).map(|slug| slug.as_str().to_owned()),
            Some(slug.to_owned()),
            "{iri}"
        );
    }
    assert!(OntologySlug::readable("https://example.org/ontology/").is_none());
}

#[test]
fn a_colliding_slug_takes_a_short_hash() {
    let slug = OntologySlug::readable("https://a.example/harbour/").unwrap();
    let qualified = slug.qualified("https://a.example/harbour/").unwrap();
    assert!(qualified.as_str().starts_with("harbour-"));
    assert_eq!(qualified.as_str().len(), "harbour-".len() + 6);
}

#[test]
fn an_iri_resolver_route_is_computed_from_the_iri_alone() {
    for iri in [
        "https://spec.edmcouncil.org/fibo/ontology/FND/Relations/Relations/",
        "http://spec.edmcouncil.org/fibo/ontology/FND/Relations/Relations#",
    ] {
        assert_eq!(
            IriSlug::new(iri).route(),
            "iri/spec.edmcouncil.org_fibo_ontology_FND_Relations_Relations/"
        );
    }
    assert_eq!(
        IriSlug::new("urn:example:x").route(),
        "iri/urn~3aexample~3ax/"
    );
    assert_ne!(
        IriSlug::new("https://example.org/a_b").route(),
        IriSlug::new("https://example.org/a/b").route()
    );
}

#[test]
fn a_named_term_anchor_is_the_prefix_and_the_local_name() {
    let anchor = |prefix, local| {
        super::NamedTermAnchor::new(prefix, local)
            .map(|anchor| anchor.as_str().to_owned())
    };
    assert_eq!(
        anchor("ekg-artgov", "Authority").as_deref(),
        Some("ekg-artgov-Authority")
    );
    assert_eq!(
        anchor("ex", "a/b é").as_deref(),
        Some("ex-a.2fb.20.c3.a9")
    );
    assert_eq!(anchor("", "Authority"), None);
    assert_eq!(anchor("ex", ""), None);
    assert_eq!(anchor("ex", &"a".repeat(600)), None);
}
