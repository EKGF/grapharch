//! The GraphArch ontology as something to publish. GraphArch reads its own
//! terms only from the files compiled into it, so its website and
//! specification are made from those files too, not from a copy.
use {
    anyhow::{Context, Result, bail, ensure},
    async_fs_io::TempDir,
    grapharch_core::{
        namespace::term,
        ontology::{self, OntologyFile},
        source_file::{SourceFile, SourceRoot},
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term, vocab::xsd},
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    },
};

/// The published directory of the ontology files. Their pages and downloads
/// keep the addresses they have always had.
const DIRECTORY: &str = "other/ontology";
/// The file that declares the ontology.
const DECLARING: &str = "publication.ttl";

/// What `ga:ontologySource` names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OntologySource {
    /// A file, by its path beneath the documentation root.
    File(String),
    /// The ontology of GraphArch itself, by its IRI.
    Own,
}

impl OntologySource {
    pub(crate) fn parse(value: &Term) -> Result<Self> {
        let Term::Literal(value) = value else {
            bail!(
                "ga:ontologySource must be a path literal, or an xsd:anyURI \
                 literal with the IRI of the GraphArch ontology"
            )
        };
        if value.datatype() != xsd::ANY_URI {
            return Ok(Self::File(
                value.value().trim_start_matches("./").to_owned(),
            ));
        }
        ensure!(
            value.value() == ontology::IRI,
            "ga:ontologySource names the ontology {}, but only {} is part of \
             GraphArch; name the file of any other ontology",
            value.value(),
            ontology::IRI
        );
        Ok(Self::Own)
    }

    /// The path of the declaring file beneath the documentation root.
    pub(crate) fn relative(&self) -> String {
        match self {
            Self::File(path) => path.clone(),
            Self::Own => format!("{DIRECTORY}/{DECLARING}"),
        }
    }
}

/// The files of the GraphArch ontology, written out so that they are
/// collected like the files of any other ontology.
pub(crate) struct OwnOntology {
    directory: TempDir,
    // bounded: the files compiled in.
    files:     BTreeMap<PathBuf, OntologyFile>,
}

impl OwnOntology {
    /// The ontology, when a target of `project` publishes it.
    pub(crate) async fn published_by(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Option<Self>> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?source WHERE {{ {} }}",
                view.pattern(
                    &format!(
                        "{project} {} ?target . ?target {} ?source",
                        term("target"),
                        term("ontologySource")
                    ),
                    0
                )
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            if OntologySource::parse(&row["source"])? == OntologySource::Own {
                return Ok(Some(Self::write().await?));
            }
        }
        Ok(None)
    }

    async fn write() -> Result<Self> {
        let directory = TempDir::create(std::env::temp_dir()).await?;
        let mut place = directory.path().to_owned();
        for part in DIRECTORY.split('/') {
            place.push(part);
            async_fs_io::create_dir(&place).await?;
        }
        let mut files = BTreeMap::new();
        for file in ontology::FILES
            .into_iter()
            .chain(grapharch_known_vocabularies::ONTOLOGY_FILES)
        {
            let path = place.join(file.name());
            async_fs_io::write_bytes(&path, file.text().as_bytes()).await?;
            files.insert(path, file);
        }
        Ok(Self { directory, files })
    }

    /// The directory that the files have their published paths beneath.
    pub(crate) fn root(&self) -> &Path { self.directory.path() }

    pub(crate) fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.files.keys()
    }

    /// The file at `path`, called what it is called in the GraphArch
    /// repository; `None` for a file that is not part of the ontology.
    pub(crate) fn file(&self, path: &Path) -> Option<SourceFile> {
        self.files.get(path).map(|file| {
            SourceRoot::at(self.root()).built_in(file.source(), path)
        })
    }

    /// The file that declares the ontology.
    pub(crate) fn declaring(&self) -> Result<SourceFile> {
        self.file(&self.root().join(DIRECTORY).join(DECLARING))
            .context("GraphArch holds its publication ontology")
    }
}

#[cfg(test)]
mod tests {
    use {
        super::OntologySource,
        anyhow::Result,
        oxrdf::{Literal, vocab::xsd},
    };

    #[test]
    fn a_source_is_a_path_or_the_iri_of_the_grapharch_ontology() -> Result<()> {
        let path = Literal::new_simple_literal("./ontology/harbour.ttl");
        assert_eq!(
            OntologySource::parse(&path.into())?,
            OntologySource::File("ontology/harbour.ttl".to_owned())
        );
        let iri = |iri: &str| Literal::new_typed_literal(iri, xsd::ANY_URI);
        assert_eq!(
            OntologySource::parse(
                &iri("https://ekgf.org/ontology/grapharch").into()
            )?,
            OntologySource::Own
        );
        let error =
            OntologySource::parse(&iri("https://example.org/harbour").into())
                .unwrap_err();
        assert!(
            error.to_string().contains("name the file"),
            "{error}"
        );
        Ok(())
    }
}
