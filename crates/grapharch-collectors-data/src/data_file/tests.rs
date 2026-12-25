use {super::DataFormat, std::path::Path};

#[test]
fn data_files_exclude_code_documentation_and_configuration() {
    for (path, format) in [
        ("data/berths.csv", Some(DataFormat::Csv)),
        ("data/berths.parquet", Some(DataFormat::Parquet)),
        ("ontology/harbour.ttl", Some(DataFormat::Turtle)),
        ("records.jsonl", Some(DataFormat::JsonLines)),
        ("src/lib.rs", None),
        ("README.md", None),
        ("package.json", None),
        ("tsconfig.build.json", None),
        ("schemas/berth.schema.json", None),
        (".github/workflows/data.json", None),
        ("node_modules/x/data.csv", None),
        ("grapharch.ttl", None),
    ] {
        assert_eq!(DataFormat::of(Path::new(path)), format, "{path}");
    }
}

#[tokio::test]
async fn json_ld_with_a_remote_context_is_previewed_without_fetching_it() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("example.jsonld");
    std::fs::write(
        &path,
        r#"{"@context":"https://example.test/context.jsonld","@id":"urn:x","name":"Berth"}"#,
    )
    .unwrap();
    let project = oxrdf::NamedNode::new("urn:project").unwrap();
    let file = super::DataFile::new(&project, root.path(), path.into())
        .unwrap()
        .unwrap();
    let preview = file.preview(0).await.unwrap();
    let names: Vec<_> = preview
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    assert_eq!(names, ["@context", "@id", "name"]);
    assert!(preview.terms.is_none());
}

#[test]
fn only_rdf_syntaxes_have_their_statements_counted() {
    for format in [
        DataFormat::Turtle,
        DataFormat::NTriples,
        DataFormat::NQuads,
        DataFormat::TriG,
        DataFormat::RdfXml,
    ] {
        assert!(format.rdf().is_some(), "{format:?}");
    }
    for format in [
        DataFormat::Json,
        DataFormat::JsonLines,
        DataFormat::JsonLd,
        DataFormat::Xml,
        DataFormat::Csv,
    ] {
        assert!(format.rdf().is_none(), "{format:?}");
    }
}
