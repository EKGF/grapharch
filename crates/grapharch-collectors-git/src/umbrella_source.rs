//! A project family published by its hub site (`ga:UmbrellaSource`): one
//! Turtle document, fetched over HTTP(S) or read from a project file at build
//! time, holding exactly the `ga:Umbrella` its member websites show. Adding a
//! member then means editing the hub's document, not every member repository
//! or the engine's theme catalogue.
//!
//! The collector selects the document's umbrella, keeps only the statements
//! describing it and the nodes it presents (brand, partner marks, header links
//! and members), and records which umbrella it selected as `ga:umbrella` of
//! the reference. The contribution's revision carries the document's SHA-256
//! digest; a `ga:contentDigest` pin on the reference must match it.
use {
    anyhow::{Context, Result, bail, ensure},
    async_trait::async_trait,
    futures::StreamExt,
    grapharch_collector_support::blank_nodes::BlankNodes,
    grapharch_collectors_rdf::{http_rdf, unavailable::Unavailable},
    grapharch_core::{
        Collector,
        Described,
        MissingSource,
        SourceIdentity,
        collect_all,
        dataset::Dataset,
        diagnostic_graph::Observer,
        namespace::{NAMESPACE, RDF_TYPE, term},
        network::{Network, NetworkError},
        source_file::{SourceFile, SourceRoot},
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    grapharch_rdf_io::rdf::{RdfDocument, RdfSyntax},
    oxrdf::{GraphName, NamedNode, NamedOrBlankNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::{
        collections::HashSet,
        fmt,
        path::{Component, Path, PathBuf},
        sync::Arc,
    },
};

/// The largest umbrella document read, embedded brand images included.
const MAX_BYTES: usize = 2 * 1024 * 1024;

/// The most umbrella references one project may declare.
const MAX_REFERENCES: usize = 8;

/// The most statements an umbrella document may hold.
const MAX_STATEMENTS: usize = 4096;

/// The properties through which an umbrella presents further nodes.
const PRESENTED: [&str; 4] =
    ["brandLogo", "identityMark", "headerLink", "umbrellaMember"];

/// The lowercase hexadecimal SHA-256 digest of a document's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContentDigest(String);

impl ContentDigest {
    fn of(bytes: &[u8]) -> Self { Self(hex::encode(Sha256::digest(bytes))) }

    fn parse(text: &str) -> Result<Self> {
        ensure!(
            text.len() == 64 &&
                text.bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')),
            "ga:contentDigest {text:?} is not a lowercase hexadecimal SHA-256 \
             digest"
        );
        Ok(Self(text.to_owned()))
    }
}

impl fmt::Display for ContentDigest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Where an umbrella document is read from.
#[derive(Debug, Clone)]
enum Location {
    /// A credential-free HTTP(S) URL, fetched at build time.
    Remote(url::Url),
    /// A Turtle file inside the project root, for offline builds and tests.
    Local { declared: String, root: PathBuf },
}

impl Location {
    fn describes(&self) -> Described {
        match self {
            Self::Remote(_) => Described::Address,
            // The file may not be there, which `read` finds out.
            Self::Local { declared, root } => {
                Described::File(root.join(declared).into())
            },
        }
    }

    /// Interpret `ga:source`: an `http:` or `https:` URL, else a path relative
    /// to the project root without traversal.
    fn parse(source: &str, root: &Path) -> Result<Self> {
        if source.starts_with("http://") || source.starts_with("https://") {
            return Ok(Self::Remote(http_rdf::checked_url(source)?));
        }
        let relative = Path::new(source);
        ensure!(
            !source.is_empty() &&
                relative
                    .components()
                    .all(|part| matches!(part, Component::Normal(_))),
            "umbrella source {source:?} must be an HTTP(S) URL or a path \
             relative to the project without traversal"
        );
        Ok(Self::Local {
            declared: source.to_owned(),
            root:     root.to_owned(),
        })
    }

    /// The file `declared` beneath `root`.
    async fn local(declared: &str, root: &Path) -> Result<SourceFile> {
        let path = async_fs_io::canonicalize(root.join(declared)).await?;
        ensure!(
            path.starts_with(root),
            "umbrella source {declared} escapes the project root"
        );
        Ok(SourceRoot::enclosing(root).await?.file(path))
    }

    /// The source identity recorded in provenance.
    fn identity(&self) -> &str {
        match self {
            Self::Remote(url) => url.as_str(),
            Self::Local { declared, .. } => declared,
        }
    }

    /// The document bytes and the base IRI its relative IRIs resolve
    /// against.
    async fn read(&self, network: &Network) -> Result<(String, Vec<u8>)> {
        match self {
            Self::Remote(url) => {
                let http_rdf::FetchedRdf { base, content_type, mut body } =
                    http_rdf::get(network, url, RdfSyntax::Turtle).await?;
                let mut bytes = Vec::new();
                while let Some(chunk) = body.next().await {
                    let chunk = chunk?;
                    ensure!(
                        bytes.len() + chunk.len() <= MAX_BYTES,
                        "umbrella source exceeds the {MAX_BYTES}-byte limit"
                    );
                    bytes.extend_from_slice(&chunk);
                }
                http_rdf::keep(
                    network,
                    url,
                    &base,
                    content_type.as_deref(),
                    &bytes,
                )
                .await;
                Ok((base.into(), bytes))
            },
            Self::Local { declared, root } => {
                let file = Self::local(declared, root).await?;
                let bytes = async_fs_io::read_bounded(file.path(), MAX_BYTES)
                    .await
                    .context(
                        "umbrella source missing or over the byte limit",
                    )?;
                Ok((file.base()?.into(), bytes))
            },
        }
    }
}

/// One parsed umbrella document.
struct UmbrellaDocument(Vec<Quad>);

impl UmbrellaDocument {
    async fn parse(bytes: &[u8], base: &str) -> Result<Self> {
        let mut quads = Vec::new();
        let mut statements =
            RdfDocument::new(bytes, RdfSyntax::Turtle, base).reader()?;
        while let Some(quad) = statements
            .next_quad()
            .await
            .context("umbrella source is not valid Turtle")?
        {
            ensure!(
                quad.graph_name == GraphName::DefaultGraph,
                "umbrella source must not use named graphs"
            );
            ensure!(
                quads.len() < MAX_STATEMENTS,
                "umbrella source exceeds {MAX_STATEMENTS} statements"
            );
            quads.push(quad);
        }
        Ok(Self(quads))
    }

    /// The document's `ga:Umbrella` instances, in IRI order.
    fn umbrellas(&self) -> Vec<NamedNode> {
        let umbrella = term("Umbrella");
        let mut found = self
            .0
            .iter()
            .filter(|quad| {
                quad.predicate.as_str() == RDF_TYPE &&
                    quad.object == Term::NamedNode(umbrella.clone())
            })
            .filter_map(|quad| {
                match &quad.subject {
                    NamedOrBlankNode::NamedNode(node) => Some(node.clone()),
                    NamedOrBlankNode::BlankNode(_) => None,
                }
            })
            .collect::<Vec<_>>();
        found.sort();
        found.dedup();
        found
    }

    /// The umbrella the reference names, else the document's only one.
    fn select(&self, named: Option<&NamedNode>) -> Result<NamedNode> {
        let umbrellas = self.umbrellas();
        if let Some(named) = named {
            ensure!(
                umbrellas.contains(named),
                "umbrella source does not declare {named} as a ga:Umbrella"
            );
            return Ok(named.clone());
        }
        match umbrellas.as_slice() {
            [] => bail!("umbrella source declares no ga:Umbrella"),
            [umbrella] => Ok(umbrella.clone()),
            several => {
                bail!(
                    "umbrella source declares {} ga:Umbrella instances; name \
                     one with ga:umbrella on the reference",
                    several.len()
                )
            },
        }
    }

    /// The subjects `umbrella` presents, itself included.
    fn presented_by(
        &self,
        umbrella: &NamedNode,
    ) -> Result<HashSet<NamedOrBlankNode>> {
        let subject = NamedOrBlankNode::from(umbrella.clone());
        let presenting = PRESENTED.map(term);
        // bounded: at most MAX_STATEMENTS subjects.
        let mut presented = HashSet::from([subject.clone()]);
        for quad in &self.0 {
            if quad.subject == subject && presenting.contains(&quad.predicate) {
                match &quad.object {
                    Term::NamedNode(node) => {
                        presented.insert(node.clone().into());
                    },
                    Term::BlankNode(node) => {
                        presented.insert(node.clone().into());
                    },
                    Term::Literal(_) => {
                        bail!(
                            "umbrella {umbrella} {} must be a node",
                            quad.predicate
                        )
                    },
                }
            }
        }
        Ok(presented)
    }

    /// The statements describing `umbrella` and the nodes it presents. The
    /// document may describe further umbrellas, but nothing else: a statement
    /// about any other subject could change the member's own definitions, so
    /// it is rejected rather than dropped.
    fn presented(self, umbrella: &NamedNode) -> Result<Vec<Quad>> {
        // bounded: at most MAX_STATEMENTS subjects.
        let mut described = HashSet::new();
        for other in self.umbrellas() {
            described.extend(self.presented_by(&other)?);
        }
        for quad in &self.0 {
            ensure!(
                described.contains(&quad.subject),
                "umbrella source states {} about {}, which no ga:Umbrella of \
                 the document presents; it may describe only umbrellas",
                quad.predicate,
                quad.subject
            );
        }
        let selected = self.presented_by(umbrella)?;
        Ok(self
            .0
            .into_iter()
            .filter(|quad| selected.contains(&quad.subject))
            .collect())
    }
}

/// A website's reference to an umbrella published elsewhere.
struct UmbrellaSource {
    project:   NamedNode,
    reference: NamedNode,
    location:  Location,
    pin:       Option<ContentDigest>,
    /// The umbrella the reference names, required when the document holds
    /// several.
    named:     Option<NamedNode>,
    /// The file that describes the reference.
    named_in:  Option<String>,
}

impl UmbrellaSource {
    async fn read(
        view: &RevisionView,
        project: &NamedNode,
        reference: &NamedNode,
        root: &Path,
    ) -> Result<Self> {
        ensure!(
            view.has_type(reference, "UmbrellaSource").await?,
            "{reference} is not a declared ga:UmbrellaSource"
        );
        let location =
            Location::parse(&view.text(reference, "source").await?, root)?;
        let pin = match view.optional(reference, "contentDigest").await? {
            None => None,
            Some(Term::Literal(text)) => {
                Some(ContentDigest::parse(text.value())?)
            },
            Some(_) => bail!("{reference} ga:contentDigest must be a literal"),
        };
        let named = match view.optional(reference, "umbrella").await? {
            None => None,
            Some(Term::NamedNode(node)) => Some(node),
            Some(_) => bail!("{reference} ga:umbrella must be an IRI"),
        };
        Ok(Self {
            project: project.clone(),
            reference: reference.clone(),
            location,
            pin,
            named,
            named_in: view.described_in(reference).await?,
        })
    }
}

impl UmbrellaSource {
    /// Report that this build has no copy of the document, and mark the
    /// reference so that renderers know it was read.
    async fn unavailable(
        &self,
        error: &anyhow::Error,
        output: &mut ContributionStream,
    ) -> Result<String> {
        if let Location::Remote(url) = &self.location {
            let observer = Observer {
                project:   self.project.as_str(),
                processor: self.reference.as_str(),
                source:    self.location.identity(),
            };
            Unavailable::report(&observer, url, error, output).await?;
        }
        for quad in self.in_place_of_missing() {
            output.write(quad).await?;
        }
        Ok("umbrella-source-not-kept-v1".into())
    }
}

#[async_trait]
impl Collector for UmbrellaSource {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: self.reference.as_str(),
            source:    self.location.identity(),
            describes: self.location.describes(),
        })
    }

    fn role(&self) -> grapharch_core::SourceRole {
        grapharch_core::SourceRole::Definition
    }

    /// Renderers then know that the document was asked for.
    fn in_place_of_missing(&self) -> Vec<Quad> {
        vec![Quad::new(
            self.reference.clone(),
            NamedNode::new_unchecked(RDF_TYPE),
            term("UnavailableUmbrellaSource"),
            GraphName::DefaultGraph,
        )]
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let (base, bytes) = match self.location.read(output.network()).await {
            // An offline build without a copy publishes the websites without
            // the umbrella's header.
            Err(error)
                if Unavailable::is(&error) &&
                    NetworkError::is_offline(&error) =>
            {
                return self.unavailable(&error, output).await;
            },
            read => {
                read.with_context(|| {
                    MissingSource {
                        source:    self.location.identity().to_owned(),
                        reference: self.reference.clone(),
                        file:      self.named_in.clone(),
                    }
                })?
            },
        };
        let digest = ContentDigest::of(&bytes);
        if let Some(pin) = &self.pin {
            ensure!(
                *pin == digest,
                "umbrella source SHA-256 {digest} does not match the pinned \
                 ga:contentDigest {pin}"
            );
        }
        let document = UmbrellaDocument::parse(&bytes, &base).await?;
        let umbrella = document.select(self.named.as_ref())?;
        let revision = format!("umbrella-source-v1:sha256:{digest}");
        let mut blanks = BlankNodes::new(
            self.project.as_str(),
            self.reference.as_str(),
            self.location.identity(),
            &revision,
        );
        for quad in document.presented(&umbrella)? {
            output.write(blanks.normalize(quad)).await?;
        }
        let reference = NamedOrBlankNode::from(self.reference.clone());
        if self.named.is_none() {
            output
                .write(Quad::new(
                    reference.clone(),
                    term("umbrella"),
                    umbrella,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        if self.pin.is_none() {
            output
                .write(Quad::new(
                    reference,
                    term("contentDigest"),
                    oxrdf::Literal::new_simple_literal(digest.to_string()),
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        Ok(revision)
    }
}

/// Fetch every umbrella the project's profiles and themes reference.
pub async fn collect(
    root: &Path,
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    concurrency: usize,
) -> Result<()> {
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project).await?,
    );
    let project = NamedNode::new(project)?;
    let pattern = view.pattern(
        &format!("?subject <{NAMESPACE}umbrellaSource> ?reference"),
        0,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?reference WHERE {{ {pattern} }} ORDER BY \
             ?reference LIMIT {}",
            MAX_REFERENCES + 1
        ))
        .await?;
    // bounded: at most MAX_REFERENCES references.
    let mut work: Vec<Arc<dyn Collector>> = Vec::new();
    while let Some(row) = rows.next().await? {
        ensure!(
            work.len() < MAX_REFERENCES,
            "{project} declares more than {MAX_REFERENCES} umbrella sources"
        );
        let Term::NamedNode(reference) = &row["reference"] else {
            bail!("ga:umbrellaSource must identify an IRI")
        };
        work.push(Arc::new(
            UmbrellaSource::read(&view, &project, reference, root)
                .await
                .with_context(|| format!("umbrella source {reference}"))?,
        ));
    }
    collect_all(work, writer, concurrency).await
}
