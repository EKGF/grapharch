//! The original file of each ontology page, published byte for byte beside
//! the page with every RDF and OWL 2 serialization of it, linked from the
//! page and announced to clients as alternates.
use {
    super::catalog::{Catalog, Page},
    anyhow::Result,
    grapharch_core::{
        diagnostics::{Diagnostic, Severity, SourceLocation},
        rdf_target::SourceText,
    },
    grapharch_known_vocabularies::Registry,
    grapharch_rdf_io::rdf::{OwlSyntax, RdfSyntax, SourceSyntax},
    grapharch_render_engine::{
        artifact_budget::ONTOLOGY_DOWNLOAD_PAGES,
        markup::html_escape as esc,
        model::Plan,
    },
    grapharch_renderers_ontology_formats::{
        Downloads,
        OntologyDeclarations,
        OntologySource,
    },
    oxrdf::{NamedNode, Term},
    std::{
        collections::BTreeMap,
        path::Path,
        sync::atomic::{AtomicUsize, Ordering},
    },
};

/// Stable diagnostic code of a serialization left out of an ontology's
/// downloads.
const FORMAT_SKIPPED: &str = "ontology-format-skipped";

/// Stable diagnostic code of the properties that an ontology's downloads
/// declare as annotation properties, only because of the way it uses them.
const PROPERTY_GUESSED: &str = "undeclared-property-read-as-annotation";

/// Stable diagnostic code of the ontology pages beyond the website's
/// download allowance, which publish no downloads.
const OVER_BUDGET: &str = "ontology-downloads-over-budget";

/// Stable diagnostic code of an ontology page whose original file was not
/// retained, so nothing is published beside it.
const NOT_RETAINED: &str = "ontology-original-not-retained";

/// The ontology pages of one website and the declarations of all their
/// ontologies.
pub(super) struct OntologyDownloads {
    /// The collector use retaining each ontology page's original, by page.
    /// bounded: at most `ONTOLOGY_DOWNLOAD_PAGES`.
    sources:      BTreeMap<String, NamedNode>,
    declarations: OntologyDeclarations,
    /// Names the declared properties on the page.
    registry:     Registry,
    /// Files published so far, for the website's artifact budget.
    published:    AtomicUsize,
}

/// What one ontology page gains: a downloads section, alternate links for
/// its head, and the published files.
pub(super) struct Published {
    pub(super) html:  String,
    pub(super) head:  String,
    pub(super) files: Vec<String>,
}

impl OntologyDownloads {
    /// Find the ontology pages and observe the declarations of every
    /// ontology, one retained file at a time.
    pub(super) async fn read(plan: &Plan, catalog: &Catalog) -> Result<Self> {
        let mut sources = BTreeMap::new();
        let registry = Registry::shipped().await?;
        let mut declarations = OntologyDeclarations::with_known_annotations(
            registry.declared_annotations(),
            registry.customary_annotations(),
        );
        let mut over = 0_usize;
        for (id, page) in &catalog.pages {
            if page.asset {
                continue;
            }
            let Some(Term::NamedNode(processor)) = plan
                .source
                .optional(&page.id, "ontologyDownloadSource")
                .await?
            else {
                continue;
            };
            if sources.len() == ONTOLOGY_DOWNLOAD_PAGES {
                over += 1;
                continue;
            }
            if let Some(text) =
                SourceText::retained(&plan.source, &processor).await? &&
                let Some(syntax) = Self::syntax(&text)
            {
                declarations
                    .observe(&OntologySource::try_new(
                        text.text.as_bytes(),
                        syntax,
                        &text.base,
                        Self::name(page)?,
                    )?)
                    .await?;
            }
            sources.insert(id.clone(), processor);
        }
        if over > 0 {
            catalog.issues.report(Diagnostic::new(
                Severity::Warning,
                OVER_BUDGET,
                format!(
                    "{over} ontology pages beyond the first \
                     {ONTOLOGY_DOWNLOAD_PAGES} publish no downloads"
                ),
                "website",
            ))?;
        }
        Ok(Self {
            sources,
            declarations,
            registry,
            published: AtomicUsize::new(0),
        })
    }

    fn syntax(text: &SourceText) -> Option<SourceSyntax> {
        let media_type = text.media_type.as_str();
        RdfSyntax::from_media_type(media_type)
            .map(SourceSyntax::Rdf)
            .or_else(|| {
                OwlSyntax::from_media_type(media_type).map(SourceSyntax::Owl)
            })
    }

    fn name(page: &Page) -> Result<&str> {
        page.source
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "ontology page {} has no file name",
                    page.source
                )
            })
    }

    /// Publish the files of the ontology page `page` into its directory of
    /// `stage`; `None` for any other page.
    pub(super) async fn publish(
        &self,
        plan: &Plan,
        catalog: &Catalog,
        page: &Page,
        stage: &Path,
    ) -> Result<Option<Published>> {
        let Some(processor) = self.sources.get(page.id.as_str()) else {
            return Ok(None);
        };
        let text = SourceText::retained(&plan.source, processor).await?;
        let Some((text, syntax)) = text
            .and_then(|text| Self::syntax(&text).map(|syntax| (text, syntax)))
        else {
            catalog.issues.report(
                Diagnostic::new(
                    Severity::Warning,
                    NOT_RETAINED,
                    format!(
                        "{} was not retained as text, so its downloads are \
                         not published",
                        page.source
                    ),
                    &page.source,
                )
                .at(SourceLocation::file(&page.source)),
            )?;
            return Ok(None);
        };
        let directory = stage.join(&page.route);
        async_fs_io::ensure_dir(&directory).await?;
        let downloads = OntologySource::try_new(
            text.text.as_bytes(),
            syntax,
            &text.base,
            Self::name(page)?,
        )?
        .publish(&directory, &self.declarations)
        .await?;
        if let Some(omissions) = downloads.omissions() {
            catalog.issues.report(
                Diagnostic::new(
                    Severity::Warning,
                    FORMAT_SKIPPED,
                    format!("{} is not published as {omissions}", page.source),
                    &page.source,
                )
                .at(SourceLocation::file(&page.source)),
            )?;
        }
        let guessed = downloads.guessed_declarations();
        if !guessed.is_empty() {
            let names = guessed
                .iter()
                .map(|property| format!("<{property}>"))
                .collect::<Vec<_>>();
            catalog.issues.report(
                Diagnostic::new(
                    Severity::Info,
                    PROPERTY_GUESSED,
                    format!(
                        "{} describes its terms with {} without declaring \
                         what they are, so its OWL 2 formats declare them as \
                         annotation properties",
                        page.source,
                        names.join(", ")
                    ),
                    &page.source,
                )
                .at(SourceLocation::file(&page.source)),
            )?;
        }
        self.published
            .fetch_add(downloads.files.len(), Ordering::Relaxed);
        Ok(Some(self.section(page, &downloads)))
    }

    /// How many files the ontology pages published.
    pub(super) fn published(&self) -> usize {
        self.published.load(Ordering::Relaxed)
    }

    /// The downloads section and head links of a page's published files.
    fn section(&self, page: &Page, downloads: &Downloads) -> Published {
        let mut html = String::from(
            "<section class=\"ontology-downloads\" \
             aria-labelledby=\"ontology-downloads\"><h2 \
             id=\"ontology-downloads\">Downloads</h2><table><thead><tr><th \
             scope=\"col\">Format</th><th scope=\"col\">File</th><th \
             scope=\"col\">Media type</th></tr></thead><tbody>",
        );
        let mut head = String::new();
        // bounded: the original and one file per download format.
        let mut files = Vec::new();
        for file in &downloads.files {
            let label = match file.format {
                None => format!("{} (original)", file.label),
                Some(_) => file.label.to_owned(),
            };
            html.push_str(&format!(
                "<tr><td>{}</td><td><a href=\"{}\" type=\"{}\" \
                 download>{}</a></td><td><code>{}</code></td></tr>",
                esc(&label),
                esc(&file.file),
                esc(file.media_type),
                esc(&file.file),
                esc(file.media_type)
            ));
            head.push_str(&format!(
                "<link rel=\"alternate\" type=\"{}\" href=\"{}\" title=\"{}\">",
                esc(file.media_type),
                esc(&file.file),
                esc(&label)
            ));
            files.push(format!("{}{}", page.route, file.file));
        }
        html.push_str("</tbody></table>");
        if let Some((formats, properties)) = downloads.added_declarations() {
            html.push_str(&format!(
                "<p>The original uses these annotation properties without \
                 declaring them. Its files in {} declare them: {}.</p>",
                esc(&formats.join(", ")),
                properties
                    .iter()
                    .map(|property| {
                        let name = self.registry.prefixed_name(property);
                        let name = name.as_deref().unwrap_or(property);
                        format!("<code>{}</code>", esc(name))
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        html.push_str(
            "<p>Clients may also request the ontology in any of these formats \
             by its media type, where the host negotiates \
             content.</p></section>",
        );
        Published { html, head, files }
    }
}
