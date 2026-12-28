use {super::*, crate::rdf::OwlSyntax, std::num::NonZeroUsize};

async fn events(file: &str, syntax: OwlSyntax) -> Vec<OwlEvent> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/ontology-formats")
        .join(file);
    let bytes = async_fs_io::read_bounded(&path, 1 << 20).await.unwrap();
    let bounds =
        OwlReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap());
    let declared = DeclaredProperties::read(bytes.as_slice(), syntax, bounds)
        .await
        .unwrap();
    let mut reader = OwlReader::new(
        bytes.as_slice(),
        syntax,
        "file:///pizza",
        bounds,
        declared,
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
        ("pizza.owj", OwlSyntax::OwlJson),
        ("pizza.owjl", OwlSyntax::OwlJsonLines),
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
        assert_eq!(axioms, 22, "{file}: {events:#?}");
    }
}

const IMPORTS: &str = concat!(
    r#"{"owlJson":"1","ontology":"<https://example.org/o>","#,
    r#""imports":["<https://example.org/a>","#,
    r#"["<https://example.org/b>","b.owjl","https://example.net/b.owjl"]]}"#,
    "\n",
);

async fn read(document: &str, syntax: OwlSyntax) -> Vec<OwlEvent> {
    let bounds =
        OwlReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap());
    let declared =
        DeclaredProperties::read(document.as_bytes(), syntax, bounds)
            .await
            .unwrap();
    let mut reader = OwlReader::new(
        document.as_bytes(),
        syntax,
        "file:///o",
        bounds,
        declared,
    )
    .unwrap();
    let mut events = Vec::new();
    while let Some(event) = reader.next_event().await.unwrap() {
        events.push(event);
    }
    events
}

/// What a Manchester document with the prefix `prefix` says, without the
/// prefix itself.
async fn said_with(prefix: &str) -> String {
    let document = format!(
        "Prefix: {prefix}: <https://example.org/v#>\nOntology: \
         <https://example.org/v>\nClass: {prefix}:Berth\n    SubClassOf: \
         {prefix}:Place\nClass: {prefix}:Place\n"
    );
    let mut events = read(&document, OwlSyntax::Manchester).await;
    events.retain(|event| !matches!(event, OwlEvent::Prefix { .. }));
    assert_eq!(events.len(), 4, "{events:?}");
    format!("{events:?}")
}

#[tokio::test]
async fn a_manchester_prefix_can_look_like_a_keyword_or_a_datatype() {
    let ordinary = said_with("harbour").await;
    for prefix in ["o", "some", "integer"] {
        assert_eq!(said_with(prefix).await, ordinary, "{prefix}");
    }
}

async fn write(events: &[OwlEvent], syntax: OwlSyntax) -> String {
    let base = iri_rfc3987::Iri::parse_owned("file:///o".to_owned()).unwrap();
    let mut document = Vec::new();
    let mut writer = OwlWriter::new(&mut document, syntax, &base).unwrap();
    for event in events {
        writer.write(event).await.unwrap();
    }
    writer.finish().await.unwrap();
    String::from_utf8(document).unwrap()
}

#[tokio::test]
async fn owl_json_keeps_the_locations_of_an_import() {
    let events = read(IMPORTS, OwlSyntax::OwlJsonLines).await;
    let locations = events
        .iter()
        .filter_map(|event| {
            match event {
                OwlEvent::Import(import) => {
                    Some(
                        import
                            .locations()
                            .iter()
                            .map(ImportLocation::as_str)
                            .collect::<Vec<_>>(),
                    )
                },
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(locations, [vec![], vec![
        "b.owjl",
        "https://example.net/b.owjl"
    ]]);
    assert_eq!(
        write(&events, OwlSyntax::OwlJsonLines).await,
        IMPORTS
    );
    let pretty = write(&events, OwlSyntax::OwlJson).await;
    assert_eq!(read(&pretty, OwlSyntax::OwlJson).await, events);
}

#[tokio::test]
async fn both_owl_json_forms_write_every_event_of_the_fixture() {
    for syntax in [OwlSyntax::OwlJson, OwlSyntax::OwlJsonLines] {
        let expected = events("pizza.owjl", OwlSyntax::OwlJsonLines).await;
        let document = write(&expected, syntax).await;
        assert_eq!(
            read(&document, syntax).await,
            expected,
            "{document}"
        );
    }
}

#[tokio::test]
async fn an_owl_json_document_with_named_graphs_is_refused() {
    let document = "{\"owlJson\":\"1\",\"extensions\":[\"graph\"]}\n";
    let mut reader = OwlReader::new(
        document.as_bytes(),
        OwlSyntax::OwlJsonLines,
        "file:///o",
        OwlReadBounds::for_document(NonZeroUsize::new(1 << 20).unwrap()),
        DeclaredProperties::default(),
    )
    .unwrap();
    let error = reader.next_event().await.unwrap_err();
    assert!(error.is_document_error(), "{error}");
}

fn assert_send<T: Send>(_: T) {}

#[test]
fn writing_every_syntax_is_send() {
    fn check<W: tokio::io::AsyncWrite + Unpin + Send>(
        mut writer: OwlWriter<W>,
        event: &OwlEvent,
    ) {
        assert_send(writer.write(event));
        assert_send(writer.finish());
    }
    let _: fn(OwlWriter<Vec<u8>>, &OwlEvent) = check;
}
