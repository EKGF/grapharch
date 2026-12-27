//! Websites written before 0.3.38, whose manifest did not list the
//! specifications placed in them. What such an output proves to be
//! GraphArch's joins the list, so the next build replaces it. Any other file
//! still stops the build.
use {
    super::{
        artifact_budget::{FILESYSTEM_ENTRIES, MAX_ARTIFACTS},
        files::{METADATA_LIMIT, validate_artifact_path},
        model::PublicationManifest,
        output_claim::{OutputClaim, OutputOwner},
    },
    anyhow::{Context, Result, ensure},
    grapharch_core::namespace::term,
    grapharch_rdf_io::rdf::{QuadReader, RdfSyntax, ReadBounds},
    oxrdf::{NamedOrBlankNode, Quad, Term},
    std::{
        collections::BTreeSet,
        num::NonZeroUsize,
        path::{Path, PathBuf},
    },
};

const MANIFEST: &str = "manifest.yaml";
/// The most one statement of the documentation graph takes.
const STATEMENT_BYTES: NonZeroUsize =
    NonZeroUsize::new(64 * 1024 * 1024).unwrap();

/// A website with files that its manifest does not list.
pub(crate) struct EarlierOutput {
    website:  PathBuf,
    manifest: PublicationManifest,
    // bounded: FILESYSTEM_ENTRIES.
    unlisted: BTreeSet<String>,
}

/// A specification in the website, by its own manifest.
struct Placed {
    target: String,
    // bounded: the unlisted files.
    files:  Vec<String>,
}

impl EarlierOutput {
    /// The website at `website`, when `own` may replace it by `claim` and an
    /// earlier version can have left files in it unlisted. `source` is the
    /// directory it was built from, when that is known.
    pub(crate) async fn find(
        website: &Path,
        own: &OutputOwner,
        claim: &OutputClaim,
        source: Option<&str>,
    ) -> Result<Option<Self>> {
        let Some(manifest) = Self::manifest(&website.join(MANIFEST)).await?
        else {
            return Ok(None);
        };
        let nested = format!("/{MANIFEST}");
        if manifest.version != 1 ||
            manifest.renderer != "website" ||
            manifest.files.iter().any(|file| file.ends_with(&nested)) ||
            !claim.accepts(own, &OutputOwner::of(&manifest), source)
        {
            return Ok(None);
        }
        let listed: BTreeSet<&str> =
            manifest.files.iter().map(String::as_str).collect(); // bounded: MAX_ARTIFACTS.
        let mut unlisted = BTreeSet::new();
        let mut folders = vec![String::new()]; // bounded: FILESYSTEM_ENTRIES.
        let mut visited = 0;
        while let Some(folder) = folders.pop() {
            let mut entries =
                async_fs_io::DirectoryReader::open(website.join(&folder))
                    .await?;
            while let Some(entry) = entries.next().await? {
                visited += 1;
                ensure!(
                    visited <= FILESYSTEM_ENTRIES,
                    "publication output exceeds filesystem-entry budget"
                );
                let Some(name) = entry.name().to_str() else {
                    continue
                };
                let name = format!("{folder}{name}");
                if validate_artifact_path(&name).is_err() {
                    continue;
                }
                match entry.kind() {
                    async_fs_io::DirectoryEntryKind::Directory => {
                        folders.push(format!("{name}/"));
                    },
                    async_fs_io::DirectoryEntryKind::File
                        if name != MANIFEST &&
                            !listed.contains(name.as_str()) =>
                    {
                        unlisted.insert(name);
                    },
                    _ => {},
                }
            }
        }
        Ok((!unlisted.is_empty())
            .then(|| Self { website: website.to_owned(), manifest, unlisted }))
    }

    /// The unlisted files that the documentation graph `graph` of the same
    /// build records, or that belong to a specification it names.
    pub(crate) async fn proven(
        &self,
        graph: &Path,
    ) -> Result<BTreeSet<String>> {
        let mut proven = BTreeSet::new(); // bounded: the unlisted files.
        let (Some(input), Some(folder)) = (
            async_fs_io::AsyncFile::open_if_exists(graph).await?,
            self.website.file_name().and_then(|name| name.to_str()),
        ) else {
            return Ok(proven);
        };
        let folder = format!("{folder}/");
        let mut placed = self.placed().await?;
        let mut named = false;
        let mut reader = QuadReader::new(
            input,
            RdfSyntax::NQuads,
            "urn:grapharch:earlier-output",
            ReadBounds::streamed(STATEMENT_BYTES),
        )?;
        let output_path = term("outputPath");
        while let Some(quad) = reader
            .next_quad()
            .await
            .with_context(|| format!("read {}", graph.display()))?
        {
            named |= Self::names(&quad, &self.manifest.target);
            placed.retain(|specification| {
                let known = Self::names(&quad, &specification.target);
                if known {
                    proven.extend(specification.files.iter().cloned());
                }
                !known
            });
            if quad.predicate == output_path &&
                let Term::Literal(path) = &quad.object &&
                let Some(file) = path.value().strip_prefix(&folder) &&
                self.unlisted.contains(file)
            {
                proven.insert(file.to_owned());
            }
        }
        // The graph of another build proves nothing here.
        if !named {
            proven.clear();
        }
        Ok(proven)
    }

    /// The specifications with a manifest of their own among the unlisted
    /// files, which vouches only for files beneath its folder.
    async fn placed(&self) -> Result<Vec<Placed>> {
        let mut placed = Vec::new(); // bounded: the unlisted files.
        for name in &self.unlisted {
            let Some(folder) = name.strip_suffix(MANIFEST) else {
                continue
            };
            if !folder.ends_with('/') {
                continue;
            }
            let Some(manifest) =
                Self::manifest(&self.website.join(name)).await?
            else {
                continue;
            };
            let files = manifest
                .files
                .iter()
                .filter(|file| validate_artifact_path(file).is_ok())
                .map(|file| format!("{folder}{file}"))
                .filter(|file| self.unlisted.contains(file))
                .chain([name.clone()])
                .collect(); // bounded: the unlisted files.
            placed.push(Placed { target: manifest.target, files });
        }
        Ok(placed)
    }

    fn names(quad: &Quad, iri: &str) -> bool {
        matches!(&quad.subject, NamedOrBlankNode::NamedNode(node)
            if node.as_str() == iri) ||
            matches!(&quad.object, Term::NamedNode(node)
                if node.as_str() == iri)
    }

    /// The manifest that the website has now, as it is written.
    pub(crate) fn listed(&self) -> Result<String> {
        Ok(grapharch_yaml::to_string(&self.manifest)?)
    }

    /// The manifest of the website with `proven` in its list.
    pub(crate) fn owning(
        self,
        proven: BTreeSet<String>,
    ) -> Result<PublicationManifest> {
        let mut manifest = self.manifest;
        manifest.files.extend(proven);
        manifest.files.sort();
        ensure!(
            manifest.files.len() <= MAX_ARTIFACTS,
            "website artifact ownership exceeds budget"
        );
        Ok(manifest)
    }

    async fn manifest(path: &Path) -> Result<Option<PublicationManifest>> {
        match async_fs_io::read_bounded(path, METADATA_LIMIT as usize).await {
            Ok(bytes) => Ok(grapharch_yaml::from_slice(&bytes).ok()),
            Err(error)
                if error.kind() == Some(std::io::ErrorKind::NotFound) =>
            {
                Ok(None)
            },
            Err(error) => Err(error.into()),
        }
    }
}
