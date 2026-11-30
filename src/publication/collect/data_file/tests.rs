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
