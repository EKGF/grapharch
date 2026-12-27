use {
    anyhow::{Context, Result, ensure},
    async_fs_io::AsyncFile as File,
    grapharch_core::{
        Described,
        dataset::identity,
        file_identity::IdentifiedFile,
        namespace::term,
        source_file::SourceFile,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad},
    sha2::{Digest, Sha256},
    std::path::Path,
    tokio::io::AsyncReadExt,
};

/// Maximum authored file size. Large corpora consist of independently processed
/// fragments.
pub const MAX_AUTHORED_BYTES: u64 = 256 * 1024;
pub use grapharch_rdf_io::MAX_RDF_BYTES;

#[derive(Clone)]
pub struct FileInput {
    pub project:   NamedNode,
    pub collector: NamedNode,
    pub file:      SourceFile,
    supplied:      Option<(String, String)>,
    source_uri:    Option<String>,
    describes:     Described,
    fragment:      Option<NamedNode>,
}

impl FileInput {
    pub fn new(
        project: &str,
        collector: &str,
        file: impl Into<SourceFile>,
    ) -> Result<Self> {
        let file = file.into().checked()?;
        Ok(Self {
            project: NamedNode::new(project)?,
            collector: NamedNode::new(collector)?,
            describes: Described::File(file.clone()),
            file,
            supplied: None,
            source_uri: None,
            fragment: None,
        })
    }

    /// A page a documentor wrote, which may be as long as a website's page.
    pub fn generated(
        project: &str,
        collector: &str,
        file: impl Into<SourceFile>,
        source: String,
        fragment: NamedNode,
        body: String,
        revision: String,
    ) -> Result<Self> {
        ensure!(
            body.len() <= grapharch_core::limits::PAGE_CONTENT_BYTES,
            "generated page exceeds byte budget"
        );
        let mut input = Self::new(project, collector, file)?;
        input.supplied = Some((body, revision));
        input.source_uri = Some(source);
        input.describes = Described::Project;
        input.fragment = Some(fragment);
        Ok(input)
    }

    /// The text of `source`, a file of a pinned commit.
    pub fn supplied(
        project: &str,
        collector: &str,
        file: impl Into<SourceFile>,
        source: &IdentifiedFile,
        fragment: NamedNode,
        body: String,
        revision: String,
    ) -> Result<Self> {
        ensure!(
            body.len() as u64 <= MAX_AUTHORED_BYTES,
            "authored Git blob exceeds byte budget"
        );
        let mut input = Self::generated(
            project,
            collector,
            file,
            source.iri.as_str().to_owned(),
            fragment,
            body,
            revision,
        )?;
        input.describes = Described::Pinned(source.clone());
        Ok(input)
    }

    /// The identity of the source: its own IRI when it has one, else the
    /// path of the file in its repository.
    pub fn source(&self) -> &str {
        self.source_uri
            .as_deref()
            .unwrap_or_else(|| self.file.name())
    }

    /// Where the file is read. This path is never published.
    pub fn path(&self) -> &Path { self.file.path() }

    /// The name of the file, as a reader recognizes it in a message.
    pub fn file_name(&self) -> String {
        self.path().file_name().map_or_else(
            || self.file.name().to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// The file is a copy of `source`, a file of a pinned commit.
    pub fn copied_from(mut self, source: &IdentifiedFile) -> Self {
        self.source_uri = Some(source.iri.as_str().to_owned());
        self.describes = Described::Pinned(source.clone());
        self
    }

    /// What a contribution made from this input describes.
    pub fn describes(&self) -> Described { self.describes.clone() }

    pub fn identity(&self) -> Result<grapharch_core::SourceIdentity<'_>> {
        Ok(grapharch_core::SourceIdentity {
            project:   self.project.as_str(),
            processor: self.collector.as_str(),
            source:    self.source(),
            describes: self.describes(),
        })
    }

    pub fn select_fragment(&self, fragment: NamedNode) -> Result<Self> {
        ensure!(
            self.fragment
                .as_ref()
                .is_none_or(|existing| existing == &fragment),
            "conflicting Markdown fragment hints"
        );
        let mut selected = self.clone();
        selected.fragment = Some(fragment);
        Ok(selected)
    }

    pub fn fragment_id(&self) -> NamedNode {
        if let Some(fragment) = &self.fragment {
            return fragment.clone();
        }
        identity("fragment", &[
            self.project.as_str(),
            self.collector.as_str(),
            self.source(),
        ])
    }

    pub async fn authored(&self) -> Result<(String, String)> {
        if let Some(supplied) = &self.supplied {
            return Ok(supplied.clone());
        }
        let mut file =
            File::open(self.path()).await?.take(MAX_AUTHORED_BYTES + 1);
        // bounded: a single authored fragment file, at most MAX_AUTHORED_BYTES
        // + 1.
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).await?;
        ensure!(
            bytes.len() as u64 <= MAX_AUTHORED_BYTES,
            "{} exceeds authored file limit",
            self.file.name()
        );
        let revision = format!(
            "authored-v2:{}",
            hex::encode(Sha256::digest(&bytes))
        );
        Ok((
            String::from_utf8(bytes)
                .context("authored source must be UTF-8")?,
            revision,
        ))
    }

    pub fn description(
        &self,
        body: &str,
        format: &str,
        subject: Option<NamedNode>,
        title: Option<&str>,
        revision: &str,
    ) -> Result<Vec<Quad>> {
        let fragment = self.fragment_id();
        let contribution = identity("contribution", &[
            self.project.as_str(),
            self.collector.as_str(),
            self.source(),
        ]);
        // bounded: fixed metadata plus one capped authored body literal.
        let mut quads = vec![
            self.quad(&self.collector, "type", term("Processor")),
            self.quad(&fragment, "type", term("Fragment")),
            self.quad(
                &fragment,
                "body",
                Literal::new_simple_literal(body),
            ),
            self.quad(
                &fragment,
                "format",
                Literal::new_simple_literal(format),
            ),
            self.quad(&fragment, "contribution", contribution.clone()),
            self.quad(&contribution, "type", term("Contribution")),
            self.quad(&contribution, "project", self.project.clone()),
            self.quad(
                &contribution,
                "source",
                Literal::new_simple_literal(self.source()),
            ),
            self.quad(&contribution, "processor", self.collector.clone()),
            self.quad(
                &contribution,
                "revision",
                Literal::new_simple_literal(revision),
            ),
        ];
        let subject = subject.unwrap_or_else(|| {
            identity("source-artifact", &[
                self.project.as_str(),
                self.collector.as_str(),
                self.file.name(),
            ])
        });
        quads.push(self.quad(&fragment, "subject", subject));
        if let Some(title) = title {
            quads.push(Quad::new(
                fragment,
                NamedNode::new("http://purl.org/dc/terms/title")?,
                Literal::new_simple_literal(title),
                GraphName::DefaultGraph,
            ));
        }
        Ok(quads)
    }

    pub fn quad(
        &self,
        subject: &NamedNode,
        predicate: &str,
        object: impl Into<oxrdf::Term>,
    ) -> Quad {
        let predicate = if predicate == "type" {
            NamedNode::new_unchecked(grapharch_core::namespace::RDF_TYPE)
        } else {
            term(predicate)
        };
        Quad::new(
            subject.clone(),
            predicate,
            object,
            GraphName::DefaultGraph,
        )
    }
}
