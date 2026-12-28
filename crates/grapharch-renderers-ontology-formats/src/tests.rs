use {
    super::*,
    grapharch_rdf_io::{
        owl::{DeclaredProperties, Mapped, OwlReadBounds, OwlReader, OwlToRdf},
        rdf::{
            OwlSyntax,
            QuadReader,
            RdfSyntax,
            ReadBounds,
            SourceSyntax,
            TermBridge,
        },
    },
    std::{collections::BTreeSet, num::NonZeroUsize, path::Path},
};

const BASE: &str = "https://example.org/pizza";

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/ontology-formats")
        .join(name)
}

/// The statements of one published file, written as N-Triples lines.
async fn statements(path: &Path, syntax: SourceSyntax) -> BTreeSet<String> {
    let bytes = async_fs_io::read_bounded(path, 1 << 20).await.unwrap();
    let limit = NonZeroUsize::new(1 << 20).unwrap();
    let mut out = BTreeSet::new();
    match syntax {
        SourceSyntax::Rdf(syntax) => {
            let mut reader = QuadReader::new(
                bytes.as_slice(),
                syntax,
                BASE,
                ReadBounds::for_document(limit),
            )
            .unwrap();
            while let Some(quad) = reader.next_quad().await.unwrap() {
                out.insert(format!(
                    "{} {} {}",
                    quad.subject, quad.predicate, quad.object
                ));
            }
        },
        SourceSyntax::Owl(syntax) => {
            let bounds = OwlReadBounds::for_document(limit);
            let declared =
                DeclaredProperties::read(bytes.as_slice(), syntax, bounds)
                    .await
                    .unwrap();
            let mut reader = OwlReader::new(
                bytes.as_slice(),
                syntax,
                BASE,
                bounds,
                declared,
            )
            .unwrap();
            let mut mapping = OwlToRdf::new(BASE);
            while let Some(event) = reader.next_event().await.unwrap() {
                let Mapped::Triples(triples) =
                    mapping.event(&event).await.unwrap()
                else {
                    panic!("{path:?}: an unmapped construct")
                };
                for triple in triples {
                    let quad = TermBridge::quad_of_triple(
                        &triple,
                        oxrdf::GraphName::DefaultGraph,
                    )
                    .unwrap();
                    out.insert(format!(
                        "{} {} {}",
                        quad.subject, quad.predicate, quad.object
                    ));
                }
            }
        },
    }
    out
}

async fn publish(
    name: &str,
    syntax: SourceSyntax,
) -> (tempfile::TempDir, Downloads) {
    let bytes = async_fs_io::read_bounded(&fixture(name), 1 << 20)
        .await
        .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let downloads = OntologySource::try_new(&bytes, syntax, BASE, name)
        .unwrap()
        .publish(directory.path(), &OntologyDeclarations::new())
        .await
        .unwrap();
    let copied =
        async_fs_io::read_bounded(&directory.path().join(name), 1 << 20)
            .await
            .unwrap();
    assert_eq!(
        copied, bytes,
        "the original is published byte for byte"
    );
    (directory, downloads)
}

async fn every_format_holds_the_ontology(name: &str, syntax: SourceSyntax) {
    let expected = statements(&fixture(name), syntax).await;
    assert_eq!(expected.len(), 26);
    let (directory, downloads) = publish(name, syntax).await;
    assert!(
        downloads.skipped.is_empty(),
        "{:?}",
        downloads.skipped
    );
    let files = downloads
        .files
        .iter()
        .map(|file| file.file.as_str())
        .collect::<BTreeSet<_>>();
    let expected_files = [
        "pizza.ttl",
        "pizza.owl",
        "pizza.rdf",
        "pizza.nt",
        "pizza.jsonld",
        "pizza.ofn",
        "pizza.omn",
        "pizza.owx",
        "pizza.owj",
        "pizza.owjl",
    ]
    .into_iter()
    .collect::<BTreeSet<_>>();
    assert_eq!(files, expected_files);
    for download in &downloads.files {
        let syntax = download.format.map_or(syntax, DownloadFormat::syntax);
        assert_eq!(download.media_type, syntax.media_type());
        let found =
            statements(&directory.path().join(&download.file), syntax).await;
        assert_eq!(found, expected, "{}", download.file);
    }
}

#[tokio::test]
async fn a_turtle_ontology_is_published_in_every_format() {
    every_format_holds_the_ontology(
        "pizza.ttl",
        SourceSyntax::Rdf(RdfSyntax::Turtle),
    )
    .await;
}

#[tokio::test]
async fn a_functional_ontology_is_published_in_every_format() {
    every_format_holds_the_ontology(
        "pizza.ofn",
        SourceSyntax::Owl(OwlSyntax::Functional),
    )
    .await;
}

#[tokio::test]
async fn an_owl_json_ontology_is_published_in_every_format() {
    for (name, syntax) in [
        ("pizza.owj", OwlSyntax::OwlJson),
        ("pizza.owjl", OwlSyntax::OwlJsonLines),
    ] {
        every_format_holds_the_ontology(name, SourceSyntax::Owl(syntax)).await;
    }
}

#[tokio::test]
async fn a_dataset_keeps_its_graphs_and_names_the_formats_that_cannot() {
    let (_, downloads) =
        publish("pizza.trig", SourceSyntax::Rdf(RdfSyntax::TriG)).await;
    let files = downloads
        .files
        .iter()
        .map(|file| file.file.as_str())
        .collect::<Vec<_>>();
    assert_eq!(files, ["pizza.trig", "pizza.nq", "pizza.jsonld"]);
    assert!(
        downloads
            .skipped
            .iter()
            .all(|skipped| skipped.reason == SkipReason::NamedGraphs)
    );
    assert_eq!(downloads.skipped.len(), 9);
}

#[tokio::test]
async fn rdf_that_is_not_an_ontology_document_skips_the_owl_syntaxes() {
    let bytes = b"<https://example.org/a> <https://example.org/p> \"x\" .\n";
    let directory = tempfile::tempdir().unwrap();
    let downloads = OntologySource::try_new(
        bytes,
        SourceSyntax::Rdf(RdfSyntax::NTriples),
        BASE,
        "data.nt",
    )
    .unwrap()
    .publish(directory.path(), &OntologyDeclarations::new())
    .await
    .unwrap();
    let skipped = downloads
        .skipped
        .iter()
        .map(|skipped| skipped.format)
        .collect::<Vec<_>>();
    assert_eq!(skipped, [
        DownloadFormat::Functional,
        DownloadFormat::Manchester,
        DownloadFormat::OwlXml,
        DownloadFormat::OwlJson,
        DownloadFormat::OwlJsonLines
    ]);
    assert!(matches!(
        downloads.skipped[0].reason,
        SkipReason::NotOwlMappable { .. }
    ));
    for skipped in &downloads.skipped {
        assert!(
            !directory
                .path()
                .join(format!("data.{}", skipped.format.extension()))
                .exists()
        );
    }
}

fn assert_send<T: Send>(_: T) {}

#[test]
fn publishing_is_send() {
    let declarations = OntologyDeclarations::new();
    let source = OntologySource::try_new(
        b"",
        SourceSyntax::Rdf(RdfSyntax::Turtle),
        BASE,
        "a.ttl",
    )
    .unwrap();
    assert_send(source.publish(Path::new("/x"), &declarations));
    let mut declarations = OntologyDeclarations::new();
    assert_send(declarations.observe(&source));
}
