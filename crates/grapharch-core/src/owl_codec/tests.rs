use {super::*, crate::rdf_codec::OwlSyntax, std::num::NonZeroUsize};

async fn events(file: &str, syntax: OwlSyntax) -> Vec<OwlEvent> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/ontology-formats")
        .join(file);
    let bytes = async_fs_io::read_bounded(&path, 1 << 20).await.unwrap();
    let mut reader = OwlReader::new(
        bytes.as_slice(),
        syntax,
        "file:///pizza",
        OwlReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap()),
    )
    .unwrap();
    let mut events = Vec::new();
    while let Some(event) = reader.next_event().await.unwrap() {
        events.push(event);
    }
    events
}

#[tokio::test]
async fn every_owl_syntax_reads_the_fixture() {
    for (file, syntax) in [
        ("pizza.ofn", OwlSyntax::Functional),
        ("pizza.omn", OwlSyntax::Manchester),
        ("pizza.owx", OwlSyntax::OwlXml),
    ] {
        let events = events(file, syntax).await;
        let axioms = events
            .iter()
            .filter(|event| matches!(event, OwlEvent::Axiom(_)))
            .count();
        assert!(
            events
                .iter()
                .any(|event| matches!(event, OwlEvent::Ontology(_))),
            "{file}: {events:?}"
        );
        assert_eq!(axioms, 21, "{file}: {events:#?}");
    }
}
