//! The GraphArch ontology, compiled in. These files are part of the program:
//! they alone decide what a GraphArch term means.
mod built_in;
mod copies;
mod defined_terms;
pub use {built_in::BuiltIn, copies::is_copy, defined_terms::DefinedTerms};

/// The IRI of the GraphArch ontology, which its other files are part of.
pub const IRI: &str = "https://ekgf.org/ontology/grapharch";

/// The publication vocabulary.
pub const PUBLICATION: &str = include_str!("../ontology/publication.ttl");

/// The showcase runner catalogue.
pub const SHOWCASE_RUNNERS: &str =
    include_str!("../ontology/showcase-runners.ttl");

/// The MkDocs import mapping.
pub const MKDOCS_IMPORT: &str = include_str!("../ontology/mkdocs-import.ttl");

/// One file of the GraphArch ontology, compiled into the crate that holds it.
#[derive(Clone, Copy, Debug)]
pub struct OntologyFile {
    source: &'static str,
    text:   &'static str,
}

impl OntologyFile {
    /// The file at `source` in the GraphArch repository.
    pub const fn new(source: &'static str, text: &'static str) -> Self {
        Self { source, text }
    }

    /// The path of the file in the GraphArch repository.
    pub fn source(self) -> &'static str { self.source }

    pub fn name(self) -> &'static str {
        self.source
            .rsplit_once('/')
            .map_or(self.source, |(_, name)| name)
    }

    pub fn text(self) -> &'static str { self.text }
}

/// The files of the ontology that this crate compiles in and that declare
/// GraphArch terms. The files of the known vocabularies are in the crate
/// `grapharch-known-vocabularies`.
pub const FILES: [OntologyFile; 23] = [
    OntologyFile::new(
        "crates/grapharch-core/ontology/publication.ttl",
        include_str!("../ontology/publication.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/reasoning.ttl",
        include_str!("../ontology/reasoning.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/issue-kinds.ttl",
        include_str!("../ontology/issue-kinds.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/publication.shacl.ttl",
        include_str!("../ontology/publication.shacl.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/collectors.ttl",
        include_str!("../ontology/collectors.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/conformance-languages.ttl",
        include_str!("../ontology/conformance-languages.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/doc-component-categories.ttl",
        include_str!("../ontology/doc-component-categories.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/document-types.ttl",
        include_str!("../ontology/document-types.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/documentation.ttl",
        include_str!("../ontology/documentation.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/documentors.ttl",
        include_str!("../ontology/documentors.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/outputs.ttl",
        include_str!("../ontology/outputs.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/rdf-formats.ttl",
        include_str!("../ontology/rdf-formats.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/repository.ttl",
        include_str!("../ontology/repository.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/code.ttl",
        include_str!("../ontology/code.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/renderers.ttl",
        include_str!("../ontology/renderers.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/showcase-runners.ttl",
        include_str!("../ontology/showcase-runners.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/themes.ttl",
        include_str!("../ontology/themes.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/mkdocs-import.ttl",
        include_str!("../ontology/mkdocs-import.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/website-presentation.ttl",
        include_str!("../ontology/website-presentation.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/chapters.ttl",
        include_str!("../ontology/chapters.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/data.ttl",
        include_str!("../ontology/data.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/use-cases.ttl",
        include_str!("../ontology/use-cases.ttl"),
    ),
    OntologyFile::new(
        "crates/grapharch-core/ontology/vendoring.ttl",
        include_str!("../ontology/vendoring.ttl"),
    ),
];

#[cfg(test)]
mod tests {
    use {super::FILES, std::collections::BTreeSet};

    /// A file in the directory that no list names would be left out of the
    /// published ontology.
    #[test]
    fn every_ontology_file_is_listed() {
        let directory =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ontology");
        let present: BTreeSet<String> = std::fs::read_dir(directory)
            .expect("ontology directory")
            .map(|entry| entry.expect("entry").file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        let listed: BTreeSet<String> = FILES
            .into_iter()
            .map(|file| file.name().to_owned())
            .collect();
        assert_eq!(listed, present);
    }
}
