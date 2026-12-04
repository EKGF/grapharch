use {
    super::{IriSlug, SourcePath, TermAnchor, TermAnchors, namespace},
    oxrdf::NamedNode,
};

#[test]
fn an_iri_slug_drops_the_scheme_and_trailing_separator() {
    for iri in [
        "https://spec.edmcouncil.org/fibo/ontology/FND/Relations/Relations/",
        "https://spec.edmcouncil.org/fibo/ontology/FND/Relations/Relations",
        "http://spec.edmcouncil.org/fibo/ontology/FND/Relations/Relations#",
    ] {
        assert_eq!(
            IriSlug::new(iri).as_str(),
            "spec.edmcouncil.org_fibo_ontology_FND_Relations_Relations"
        );
    }
    assert_eq!(
        IriSlug::new("urn:example:x").as_str(),
        "urn~3aexample~3ax"
    );
    assert_eq!(
        IriSlug::new("https://example.org/a_b/c d?e").as_str(),
        "example.org_a~5fb_c~20d~3fe"
    );
    assert_ne!(
        IriSlug::new("https://example.org/a_b").as_str(),
        IriSlug::new("https://example.org/a/b").as_str()
    );
    assert_eq!(IriSlug::new("https://..").as_str(), "~..");
}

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
