//! The core crate compiles the GraphArch ontology in, and a crates.io
//! package cannot include files outside its own directory, so
//! `crates/grapharch-core/ontology` holds a byte-identical copy of the
//! published sources in `docs/other/ontology`.
use std::{collections::BTreeMap, fs, path::Path};

fn turtle_files(directory: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(directory)
        .expect("ontology directory")
        .map(|entry| entry.expect("ontology entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "ttl"))
        .map(|path| {
            let name = path.file_name().expect("name").to_string_lossy().into();
            (name, fs::read(&path).expect("ontology source"))
        })
        .collect()
}

#[test]
fn core_crate_packages_the_published_ontology_unchanged() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let published = turtle_files(&root.join("docs/other/ontology"));
    let packaged = turtle_files(&root.join("crates/grapharch-core/ontology"));
    assert!(!published.is_empty());
    let differing: Vec<_> = published
        .keys()
        .chain(packaged.keys())
        .filter(|name| published.get(*name) != packaged.get(*name))
        .collect();
    assert!(
        differing.is_empty(),
        "run `python3 packaging/distribute.py sync-ontology`; differing: \
         {differing:?}"
    );
}
