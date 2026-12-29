//! Class frames with composed expressions in Manchester Syntax.
use {
    super::*,
    crate::rdf::OwlSyntax,
    owl_structural_model::Axiom,
    std::num::NonZeroUsize,
};

const HEADER: &str = "Prefix: : <https://example.org/harbour#>\nPrefix: xsd: \
                      <http://www.w3.org/2001/XMLSchema#>\nOntology: \
                      <https://example.org/harbour>\n";
const PROPERTIES: &str = "ObjectProperty: :moors\nDataProperty: :length\n";
const CLASSES: &str = "Class: :Ship\nClass: :Tug\nClass: :Pier\n    \
                       EquivalentTo: :Ship and (:moors some :Tug)\n    \
                       SubClassOf: :moors only (:Ship or not :Tug), :length \
                       some xsd:integer[>= 5]\n";

async fn axioms(
    document: &str,
    syntax: OwlSyntax,
) -> Result<Vec<Axiom>, OwlCodecError> {
    let bounds =
        OwlReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap());
    let declared =
        DeclaredProperties::read(document.as_bytes(), syntax, bounds).await?;
    let mut reader = OwlReader::new(
        document.as_bytes(),
        syntax,
        "file:///harbour",
        bounds,
        declared,
    )?;
    let mut axioms = Vec::new();
    while let Some(event) = reader.next_event().await? {
        if let OwlEvent::Axiom(axiom) = event {
            axioms.push(*axiom);
        }
    }
    Ok(axioms)
}

#[tokio::test]
async fn composed_expressions_mean_what_they_mean_in_functional_syntax() {
    let manchester = axioms(
        &format!("{HEADER}{PROPERTIES}{CLASSES}"),
        OwlSyntax::Manchester,
    )
    .await
    .unwrap();
    let functional = axioms(
        r#"Prefix(:=<https://example.org/harbour#>)
Prefix(xsd:=<http://www.w3.org/2001/XMLSchema#>)
Ontology(<https://example.org/harbour>
Declaration(ObjectProperty(:moors))
Declaration(DataProperty(:length))
Declaration(Class(:Ship))
Declaration(Class(:Tug))
Declaration(Class(:Pier))
EquivalentClasses(:Pier ObjectIntersectionOf(:Ship ObjectSomeValuesFrom(:moors :Tug)))
SubClassOf(:Pier ObjectAllValuesFrom(:moors ObjectUnionOf(:Ship ObjectComplementOf(:Tug))))
SubClassOf(:Pier DataSomeValuesFrom(:length DatatypeRestriction(xsd:integer xsd:minInclusive "5"^^xsd:integer)))
)"#,
        OwlSyntax::Functional,
    )
    .await
    .unwrap();
    assert_eq!(manchester, functional);
}

#[tokio::test]
async fn a_property_can_be_declared_after_its_use() {
    let mut before = axioms(
        &format!("{HEADER}{PROPERTIES}{CLASSES}"),
        OwlSyntax::Manchester,
    )
    .await
    .unwrap();
    let after = axioms(
        &format!("{HEADER}{CLASSES}{PROPERTIES}"),
        OwlSyntax::Manchester,
    )
    .await
    .unwrap();
    // Only the two declarations have another place.
    before.rotate_left(2);
    assert_eq!(after, before);
}

/// The syntax does not say whether `:moors some :Tug` is about objects or
/// about data, so a property that the file does not declare is an error.
#[tokio::test]
async fn a_property_without_a_declaration_is_an_error() {
    let error = axioms(
        &format!("{HEADER}{CLASSES}"),
        OwlSyntax::Manchester,
    )
    .await
    .unwrap_err();
    assert!(error.is_document_error());
    let message = error.to_string();
    assert!(
        message.contains("does not declare the property"),
        "{message}"
    );
    // `:moors` is first used on the line of `EquivalentTo:`.
    assert!(message.contains("line 7"), "{message}");
}

#[tokio::test]
async fn each_form_outside_the_grammar_comes_with_its_event_and_line() {
    let document = format!(
        "{HEADER}{PROPERTIES}Class: :Ship\n    HasKey: :moors, \
         :length\nClass: :moors some :Ship\n    SubClassOf: :Ship\n"
    );
    let bounds =
        OwlReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap());
    let syntax = OwlSyntax::Manchester;
    let declared =
        DeclaredProperties::read(document.as_bytes(), syntax, bounds)
            .await
            .unwrap();
    let mut reader = OwlReader::new(
        document.as_bytes(),
        syntax,
        "file:///harbour",
        bounds,
        declared,
    )
    .unwrap();
    let mut found = Vec::new();
    while let Some(event) = reader.next_event().await.unwrap() {
        for deviation in reader.take_deviations() {
            assert!(matches!(event, OwlEvent::Axiom(_)), "{event:?}");
            found.push((
                deviation.construct,
                deviation.position.line().get(),
                deviation.subject.map(|entity| entity.iri().to_string()),
            ));
        }
    }
    assert_eq!(found, [
        (
            GrammarDeviation::KeyCommas,
            7,
            Some("https://example.org/harbour#Ship".to_owned())
        ),
        (GrammarDeviation::ClassExpressionFrame, 8, None),
    ]);
}
