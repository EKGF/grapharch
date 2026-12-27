//! One declarative legal disclosure from a specification source, without
//! executing its template or publication scripts.
use {
    super::git::PinnedGitBlob,
    anyhow::{Result, ensure},
    async_trait::async_trait,
    grapharch_collector_support::source::{FileInput, MAX_AUTHORED_BYTES},
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        native_html,
        source_file::SourceFile,
        writer::ContributionStream,
    },
    oxrdf::NamedNode,
    scraper::{ElementRef, Html, Selector},
    std::path::PathBuf,
    url::Url,
};

/// Collect a single legal preamble as an explicitly identified fragment.
/// Publication definitions, not this collector, bind it to targets as an
/// ordered `ga:notice`.
pub struct HtmlPreambleFile {
    input: FileInput,
    base:  Url,
    blob:  Option<PinnedGitBlob>,
}

impl HtmlPreambleFile {
    /// Read the unique `details.preamble-section` disclosure in an HTML source.
    /// No surrounding template expressions or JavaScript are evaluated.
    pub fn new(
        project: &str,
        processor: &str,
        file: impl Into<SourceFile>,
        base: &str,
        fragment: NamedNode,
    ) -> Result<Self> {
        let base = Url::parse(base)?;
        ensure!(
            !base.cannot_be_a_base(),
            "preamble base must be a hierarchical source URL"
        );
        Ok(Self {
            input: FileInput::new(project, processor, file)?
                .select_fragment(fragment)?,
            base,
            blob: None,
        })
    }

    /// Use bytes from the same cached, pinned commit as the other collectors.
    pub fn from_git(
        project: &str,
        processor: &str,
        blob: &PinnedGitBlob,
        fragment: NamedNode,
    ) -> Result<Self> {
        let mut collector = Self::new(
            project,
            processor,
            PathBuf::from(blob.location()),
            blob.location(),
            fragment,
        )?;
        collector.blob = Some(blob.clone());
        Ok(collector)
    }

    /// Configured identity of the retained legal fragment.
    pub fn fragment_id(&self) -> NamedNode { self.input.fragment_id() }
}

#[async_trait]
impl Collector for HtmlPreambleFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.input.project.as_str(),
            processor: self.input.collector.as_str(),
            source:    match &self.blob {
                Some(blob) => blob.source(),
                None => self.input.source(),
            },
            describes: match &self.blob {
                Some(blob) => Described::Pinned(blob.file().clone()),
                None => self.input.describes(),
            },
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let input = match &self.blob {
            Some(blob) => {
                FileInput::supplied(
                    self.input.project.as_str(),
                    self.input.collector.as_str(),
                    self.input.file.clone(),
                    blob.file(),
                    self.fragment_id(),
                    String::from_utf8(blob.bytes(MAX_AUTHORED_BYTES).await?)?,
                    blob.revision(),
                )?
            },
            None => self.input.clone(),
        };
        let (source, revision) = input.authored().await?;
        let base = self.base.clone();
        let (title, body) =
            tokio::task::spawn_blocking(move || -> Result<_> {
                let document = Html::parse_document(&source);
                let selector =
                    Selector::parse("details.preamble-section").unwrap();
                let mut matches = document.select(&selector);
                let preamble = matches.next().ok_or_else(|| {
                    anyhow::anyhow!("missing legal preamble disclosure")
                })?;
                ensure!(
                    matches.next().is_none(),
                    "ambiguous legal preamble disclosures"
                );
                let mut title = None;
                let mut body = String::new();
                for child in preamble.children() {
                    if let Some(element) = ElementRef::wrap(child) {
                        if element.value().name() == "summary" {
                            ensure!(
                                title.is_none(),
                                "ambiguous legal preamble title"
                            );
                            title = Some(native_html::title(element));
                        } else {
                            body.push_str(&element.html());
                        }
                    } else if let Some(text) = child.value().as_text() {
                        body.push_str(text);
                    }
                }
                let title = title.ok_or_else(|| {
                    anyhow::anyhow!("legal preamble requires summary")
                })?;
                ensure!(
                    !title.trim().is_empty() && !body.trim().is_empty(),
                    "legal preamble cannot be empty"
                );
                Ok((
                    title,
                    native_html::read(
                        &body,
                        native_html::Links::Source(&base),
                        &mut |_| Ok(None),
                    )?
                    .html,
                ))
            })
            .await??;
        let revision = format!("html-preamble-v2:{revision}:{}", self.base);
        let fragment = self.fragment_id();
        stream
            .push(input.description(
                &body,
                "text/html",
                Some(fragment),
                Some(&title),
                &revision,
            )?)
            .await?;
        Ok(revision)
    }
}
