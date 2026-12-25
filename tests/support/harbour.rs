//! A small project with several publication targets: a website, and an
//! ontology family published as a specification, a PDF and an RDF file, or a
//! specification that the website generates from one ontology file.
use {
    anyhow::Result,
    std::{fmt::Write, fs, path::Path},
};

const FAMILY: &str = r#"
@prefix owl:<http://www.w3.org/2002/07/owl#> .
@prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
@prefix gov:<https://ekgf.org/ontology/artifact-governance#> .
@prefix sh:<http://www.w3.org/ns/shacl#> .
<urn:example:family> a gov:Family; rdfs:label "Harbour family"@en .
<https://example.org/harbour#> a owl:Ontology; gov:inFamily <urn:example:family>;
 rdfs:label "Harbour ontology"@en;
 sh:declare [sh:prefix "harbour"; sh:namespace "https://example.org/harbour#"] .
<https://example.org/harbour#Quay> a owl:Class; rdfs:label "Quay"@en;
 rdfs:comment "Where ships are moored."@en .
"#;

const VOCABULARY: &str = r#"
@prefix owl:<http://www.w3.org/2002/07/owl#> .
@prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
@prefix dct:<http://purl.org/dc/terms/> .
@prefix skos:<http://www.w3.org/2004/02/skos/core#> .
@prefix vann:<http://purl.org/vocab/vann/> .
@prefix ex:<https://example.org/berth#> .
<https://example.org/berth> a owl:Ontology; rdfs:label "Berths"@en;
 dct:description "The berths of a harbour."@en;
 skos:scopeNote "A test vocabulary."@en;
 rdfs:comment "Every berth is a class."@en;
 vann:preferredNamespacePrefix "berth"; vann:preferredNamespaceUri "https://example.org/berth#" .
ex:Berth a owl:Class; rdfs:label "Berth"@en; rdfs:isDefinedBy <https://example.org/berth>;
 dct:description "A place for one ship."@en; skos:definition "A place for one ship."@en .
"#;

const PREFIXES: &str = r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix pub:<https://ekgf.org/ontology/artifact-publication#> .
@prefix dct:<http://purl.org/dc/terms/> .
@prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
<urn:example:scope> a ga:Scope .
<urn:example:authority> a <https://ekgf.org/ontology/artifact-governance#Authority>;
 rdfs:label "Example authority"@en; ga:shortName "Example"; ga:slug "example" .
"#;

/// The project's sources with `definitions` as its configuration.
pub fn write(source: &Path, definitions: &str) -> Result<()> {
    fs::create_dir_all(source)?;
    for (path, text) in [
        (
            "index.md",
            "# Harbour\n\nSee the [guide](guide.md).\n",
        ),
        ("guide.md", "# Guide\n\nFirst edition.\n"),
        ("grapharch.ttl", definitions),
    ] {
        fs::write(source.join(path), text)?;
    }
    if definitions.contains("urn:example:spec>") {
        fs::write(source.join("family.ttl"), FAMILY)?;
    }
    if definitions.contains("urn:example:vocabulary>") {
        fs::write(source.join("vocabulary.ttl"), VOCABULARY)?;
    }
    Ok(())
}

/// Remove the family that the specification and the PDF publish.
#[allow(dead_code, reason = "not every test that uses this project")]
pub fn break_family(source: &Path) -> Result<()> {
    Ok(fs::write(
        source.join("family.ttl"),
        FAMILY.replace("gov:Family;", "gov:Other;"),
    )?)
}

/// A specification or PDF target of `key`.
fn document(key: &str, title: &str, renderer: &str, place: &str) -> String {
    format!(
        r#"
<urn:example:{key}> a ga:Target; dct:title "{title}";
 dct:description "The harbour's vocabulary."; rdfs:comment "Documentation preview.";
 ga:scope <urn:example:scope>; ga:profile <urn:example:{key}-profile>;
 ga:renderer ga:{renderer}; ga:documentType ga:SpecificationDocument; ga:slug "{key}"; ga:destination "{place}";
 ga:thisVersion <https://example.org/spec/>; ga:latestVersion <https://example.org/spec/>;
 ga:license <https://creativecommons.org/publicdomain/zero/1.0/>; ga:publicationStatus "Editor's Draft";
 ga:publicationDate "2026-11-12"^^<http://www.w3.org/2001/XMLSchema#date>; ga:publisher <urn:example:authority> .
"#
    )
}

fn site(place: &str) -> String {
    format!(
        r#"
<urn:example:site> a ga:Target; dct:title "Harbour guide"; ga:scope <urn:example:site-scope>;
 ga:profile <urn:example:site-profile>; ga:renderer ga:WebsiteRenderer; ga:destination "{place}" .
<urn:example:site-scope> a ga:Scope .
<urn:example:site-profile> a ga:Profile .
"#
    )
}

fn family_profile(key: &str) -> String {
    format!(
        "<urn:example:{key}-profile> a ga:Profile; pub:publishesFamily \
         <urn:example:family>; ga:theme ga:SpecificationTheme .\n"
    )
}

fn project(places: [&str; 4]) -> String {
    let [website, specification, pdf, rdf] = places;
    let mut text = format!(
        r#"{PREFIXES}
<urn:example:project> a ga:Project; dct:title "Harbour"; ga:scope <urn:example:site-scope>;
 ga:collector <urn:example:source>;
 ga:target <urn:example:site>, <urn:example:spec>, <urn:example:pdf>, <urn:example:rdf> .
<urn:example:source> a ga:CollectorUse; ga:collectorType ga:RdfFileCollector; ga:source "family.ttl" .
<urn:example:rdf> a ga:Target; dct:title "Harbour vocabulary files"; ga:renderer ga:RdfRenderer;
 ga:destination "{rdf}"; ga:slug "harbour"; ga:rdfSource <urn:example:source>; ga:rdfFormat ga:TurtleFormat .
"#
    );
    text.push_str(&site(website));
    text.push_str(&document(
        "spec",
        "Harbour specification",
        "SpecificationPagesRenderer",
        specification,
    ));
    text.push_str(&document(
        "pdf",
        "Harbour review copy",
        "TypstRenderer",
        pdf,
    ));
    text.push_str(&family_profile("spec"));
    text.push_str(&family_profile("pdf"));
    text
}

/// Four targets beside each other.
#[allow(dead_code, reason = "not every test that uses this project")]
pub fn separate() -> String {
    project(["website", "specification", "pdf", "rdf"])
}

/// A website that contains the three others.
#[allow(dead_code, reason = "not every test that uses this project")]
pub fn contained() -> String {
    let mut text = project(["site", "site/spec/main", "site/pdf", "site/rdf"]);
    text.push_str(
        "<urn:example:site> ga:containsTarget <urn:example:spec>, \
         <urn:example:pdf>, <urn:example:rdf> .\n",
    );
    text
}

/// A website and the specification it generates from an ontology file.
#[allow(dead_code, reason = "not every test that uses this project")]
pub fn hosted() -> String {
    let mut text = format!(
        r#"{PREFIXES}
<urn:example:project> a ga:Project; dct:title "Harbour"; ga:scope <urn:example:site-scope>;
 ga:target <urn:example:site>, <urn:example:vocabulary> .
<urn:example:vocabulary> ga:ontologySource "vocabulary.ttl" .
<urn:example:vocabulary-profile> a ga:Profile .
"#
    );
    text.push_str(&site("site"));
    text.push_str(&document(
        "vocabulary",
        "Berths",
        "SpecificationRenderer",
        "spec/develop",
    ));
    text
}

/// [`hosted`] with a family specification published at `place`.
#[allow(dead_code, reason = "not every test that uses this project")]
pub fn hosted_beside(place: &str) -> String {
    let mut text = hosted();
    text.push_str(&document(
        "spec",
        "Harbour specification",
        "SpecificationPagesRenderer",
        place,
    ));
    text.push_str(&family_profile("spec"));
    write!(
        text,
        "<urn:example:project> ga:target <urn:example:spec> \
         .\n<urn:example:site> ga:containsTarget <urn:example:spec> .\n"
    )
    .expect("writing to a string");
    text
}
