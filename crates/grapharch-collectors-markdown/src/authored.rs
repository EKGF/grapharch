use {
    super::notation::MarkdownNotation,
    anyhow::{Context, Result, bail, ensure},
    async_trait::async_trait,
    grapharch_collector_support::source::FileInput,
    grapharch_core::{
        Collector,
        GeneratedMarkdown,
        GeneratedPage,
        file_identity::IdentifiedFile,
        mdx::{MdxPage, NamesOn, SiteNames},
        namespace::term,
        page::PageFormat,
        repository::resources::Document,
        source_file::SourceFile,
        writer::ContributionStream,
    },
    oxrdf::NamedNode,
    serde::Deserialize,
    sha2::{Digest, Sha256},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::PathBuf,
        sync::Arc,
    },
};

/// A Markdown-file collector supporting frontmatter and plain Markdown bodies.
pub struct MarkdownFile(
    FileInput,
    Option<PathBuf>,
    Option<(String, String)>,
    // Git-supplied Markdown provides its own repository-aware references.
    bool,
    // Quick-start builds derive absent titles from headings or filenames.
    bool,
    Vec<PathBuf>,
    Option<Arc<BTreeMap<String, NamedNode>>>,
    bool,
    // The page is the website's home page; its own route stays an alias.
    bool,
    Option<RepositoryInput>,
    // An address that the build gives in place of the one that the page
    // states.
    Option<GivenAddress>,
    /// Whether the page is one topic, whatever its headings.
    bool,
    /// The names that the components of the site's MDX pages have.
    Option<Arc<SiteNames>>,
    /// The identifiers that the page states and another page has.
    // bounded: one page's frontmatter.
    BTreeSet<NamedNode>,
    /// The notations beyond CommonMark that the page has. A page that
    /// GraphArch writes itself has none.
    Option<MarkdownNotation>,
);

/// The address that a build gives a page.
enum GivenAddress {
    /// This route, such as the README's when another page is the home page.
    Route(String),
    /// That of its file. The addresses that the page states, its former ones
    /// too, are those of another website.
    OfFile,
}

/// A conventional input selected by the zero-configuration repository build.
#[derive(Clone, Copy)]
pub enum RepositoryInput {
    Readme,
    Document(Document),
}

/// A SPARQL-file collector that documents statements without executing them.
pub struct SparqlFile(FileInput);

#[derive(Default, Deserialize)]
struct Frontmatter {
    title:         Option<String>,
    description:   Option<String>,
    letter_prefix: Option<String>,
    #[serde(default)]
    grapharch:     super::page_presentation::Hints,
    #[serde(flatten)]
    page:          grapharch_core::page::PageHints,
    /// Material for MkDocs' page icon, such as `material/eye`.
    icon:          Option<String>,
    /// Material for MkDocs' per-page `hide` list.
    #[serde(default)]
    hide:          Vec<super::page_regions::HiddenRegion>,
}

/// The Markdown collector that materializes generated pages for documentors.
pub struct GeneratedMarkdownFiles;

impl GeneratedMarkdown for GeneratedMarkdownFiles {
    fn page(
        &self,
        project: &str,
        processor: &str,
        page: GeneratedPage<'_>,
    ) -> Result<Box<dyn Collector>> {
        Ok(Box::new(MarkdownFile::generated(
            project, processor, page,
        )?))
    }

    fn whole_page(
        &self,
        project: &str,
        processor: &str,
        page: GeneratedPage<'_>,
    ) -> Result<Box<dyn Collector>> {
        let mut page = MarkdownFile::generated(project, processor, page)?;
        page.11 = true;
        Ok(Box::new(page))
    }
}

impl MarkdownFile {
    /// Materialize generated Markdown without touching an original source file.
    pub fn generated(
        project: &str,
        processor: &str,
        page: GeneratedPage<'_>,
    ) -> Result<Self> {
        let input = FileInput::generated(
            project,
            processor,
            PathBuf::from(page.path),
            page.source.into(),
            page.id.clone(),
            page.body,
            page.revision,
        )
        .with_context(|| format!("generated page {}", page.route))?;
        Ok(Self::supplied(
            input,
            true,
            Some((page.title.into(), page.route.into())),
        ))
    }

    pub fn supplied(
        input: FileInput,
        website: bool,
        hints: Option<(String, String)>,
    ) -> Self {
        Self(
            input,
            website.then(PathBuf::new),
            hints,
            false,
            false,
            Vec::new(),
            None,
            false,
            false,
            None,
            None,
            false,
            None,
            BTreeSet::new(),
            None,
        )
    }

    /// Configure one collector instance and source file.
    pub fn new(
        project: &str,
        collector: &str,
        file: impl Into<SourceFile>,
    ) -> Result<Self> {
        Ok(Self(
            FileInput::new(project, collector, file)?,
            None,
            None,
            true,
            false,
            Vec::new(),
            None,
            false,
            false,
            None,
            None,
            false,
            None,
            BTreeSet::new(),
            Some(MarkdownNotation::default()),
        ))
    }

    /// Collect page navigation and route hints relative to a documentation
    /// root.
    pub fn in_site(
        project: &str,
        collector: &str,
        root: PathBuf,
        file: impl Into<SourceFile>,
    ) -> Result<Self> {
        let file = file.into();
        grapharch_core::page::source_path(&root, file.path())?;
        Ok(Self(
            FileInput::new(project, collector, file)?,
            Some(root),
            None,
            true,
            false,
            Vec::new(),
            None,
            false,
            false,
            None,
            None,
            false,
            None,
            BTreeSet::new(),
            Some(MarkdownNotation::default()),
        ))
    }

    pub fn with_mkdocs_metadata(mut self, enabled: bool) -> Self {
        self.7 = enabled;
        self
    }

    /// Publish this page at the website root, keeping its own route as an
    /// alias.
    pub fn with_home_route(mut self) -> Self {
        self.8 = true;
        self
    }

    /// Bind source image paths to assets generated by configured collectors.
    pub fn with_image_bindings(
        mut self,
        bindings: Arc<BTreeMap<String, NamedNode>>,
    ) -> Self {
        self.6 = Some(bindings);
        self
    }

    /// Authorize additional roots for local Markdown includes.
    pub fn with_include_roots(mut self, roots: Vec<PathBuf>) -> Result<Self> {
        ensure!(
            roots.len() <= 8,
            "at most eight additional include roots are supported"
        );
        self.5 = roots;
        Ok(self)
    }

    /// Publish this page at `route`, a website route such as `readme/`,
    /// instead of its conventional route, when `condition` holds.
    pub fn with_route_if(mut self, condition: bool, route: &str) -> Self {
        if condition {
            self.10 = Some(GivenAddress::Route(route.to_owned()));
        }
        self
    }

    /// Publish this page at the address of its file, whatever address it
    /// states, when `condition` holds.
    pub fn with_address_of_file_if(mut self, condition: bool) -> Self {
        if condition {
            self.10 = Some(GivenAddress::OfFile);
        }
        self
    }

    /// Let references between the site's MDX pages lead to each other.
    pub fn with_mdx_names(mut self, names: Arc<SiteNames>) -> Self {
        self.12 = Some(names);
        self
    }

    /// Leave the identifiers that the page at `path` states and another page
    /// has to that page.
    pub fn with_identifiers(
        mut self,
        identifiers: &super::PageIdentifiers,
        path: &str,
    ) -> Self {
        self.13 = identifiers.elsewhere(path);
        self
    }

    /// Read the notations that `notation` names, unless the page states
    /// another value.
    pub fn with_notation(mut self, notation: MarkdownNotation) -> Self {
        self.14 = Some(notation);
        self
    }

    pub fn with_default_title(mut self) -> Self {
        self.4 = true;
        self
    }

    pub fn with_repository_input(
        mut self,
        input: Option<RepositoryInput>,
    ) -> Self {
        self.9 = input;
        self
    }

    pub fn copied_from(mut self, source: &IdentifiedFile) -> Self {
        self.0 = self.0.copied_from(source);
        self
    }

    /// Stable identity of the authored fragment.
    pub fn fragment_id(&self) -> NamedNode { self.0.fragment_id() }
}

impl SparqlFile {
    /// Configure one statement source.
    pub fn new(
        project: &str,
        collector: &str,
        file: impl Into<SourceFile>,
    ) -> Result<Self> {
        Ok(Self(FileInput::new(project, collector, file)?))
    }

    /// Stable identity of the statement fragment.
    pub fn fragment_id(&self) -> NamedNode { self.0.fragment_id() }
}

#[async_trait]
impl Collector for MarkdownFile {
    fn identity(&self) -> Result<grapharch_core::SourceIdentity<'_>> {
        self.0.identity()
    }

    /// The path of the page, by which a menu names it.
    fn in_place_of_unreadable(&self) -> Result<Vec<oxrdf::Quad>> {
        let Some(root) = &self.1 else {
            return Ok(Vec::new());
        };
        Ok(vec![oxrdf::Quad::new(
            self.fragment_id(),
            grapharch_core::namespace::term("sourcePath"),
            oxrdf::Literal::new_simple_literal(
                grapharch_core::page::source_path(root, self.0.path())?,
            ),
            oxrdf::GraphName::DefaultGraph,
        )])
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let (source, mut revision) = self.0.authored().await?;
        let normalized = source.replace("\r\n", "\n");
        let plain_license =
            matches!(
                self.9,
                Some(RepositoryInput::Document(Document::License))
            ) && !self.0.path().extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("md") ||
                    ext.eq_ignore_ascii_case("mdx")
            });
        let normalized = if plain_license {
            let name = self
                .0
                .path()
                .file_name()
                .and_then(|name| name.to_str())
                .context("license filename must be UTF-8")?;
            let mut markdown = format!("# {name}\n\n");
            for line in normalized.lines() {
                markdown.push_str("    ");
                markdown.push_str(line);
                markdown.push('\n');
            }
            markdown
        } else {
            normalized
        };
        let normalized = if self.7 {
            super::mkdocs::metadata::normalize(&normalized)?
        } else {
            normalized
        };
        let mut repeated = Vec::new(); // bounded: one page's frontmatter.
        let (mut frontmatter, body) =
            if let Some(rest) = normalized.strip_prefix("---\n") {
                let Some(end) = rest.find("\n---\n") else {
                    bail!(
                        "{}: unterminated frontmatter",
                        self.0.path().display()
                    )
                };
                let read = super::frontmatter::Frontmatter::read(&rest[..end])
                    .context("invalid Markdown frontmatter")?;
                repeated = read.repeated;
                (read.value, &rest[end + 5..])
            } else {
                (Frontmatter::default(), normalized.as_str())
            };
        let skipped = normalized[..normalized.len() - body.len()]
            .matches('\n')
            .count();
        let mut figure_lines =
            super::figures::FigureLines::read(body, skipped)?;
        let jsx = if PageFormat::of(self.0.path()) == Some(PageFormat::Mdx) {
            let source = match &self.1 {
                Some(root) => {
                    grapharch_core::page::source_path(root, self.0.path())?
                },
                None => String::new(),
            };
            let names = match &self.12 {
                Some(names) => names.on(&source),
                None => NamesOn::default(),
            };
            Some(MdxPage::read(body, skipped, names)?)
        } else {
            None
        };
        let body = jsx.as_ref().map_or(body, |page| page.markdown.as_str());
        let containers = super::figures::separate(
            &super::material_blocks::normalize(body)?,
            &mut figure_lines,
        )?;
        let qualified =
            grapharch_core::footnotes::qualify(self.0.source(), &containers)?;
        let body = qualified.as_str();
        let expansion = super::includes::Expansion::read(
            &self.0,
            self.1.as_deref(),
            &self.5,
            body,
            self.3,
        )
        .await?;
        let containers = super::figures::separate(
            &super::material_blocks::normalize(&expansion.body)?,
            // A figure without its line now is that of an included file.
            &mut super::figures::FigureLines::default(),
        )?;
        // The text of a license stays as it is.
        let notation = self
            .14
            .filter(|_| {
                !matches!(
                    self.9,
                    Some(RepositoryInput::Document(Document::License))
                )
            })
            .map(|notation| {
                frontmatter.grapharch.markdown_notation.unwrap_or(notation)
            });
        let containers = match notation {
            Some(notation) => {
                revision = format!("{}:{revision}", notation.revision());
                notation.normalize(&containers)?
            },
            None => containers,
        };
        let icons = super::inline_icons::normalize(&containers)?;
        let semantic_images =
            grapharch_collectors_image::semantic_images::normalize(
                &icons.body,
            )?;
        let attributes =
            grapharch_collectors_image::image_attributes::normalize(
                &semantic_images,
            )?;
        let image_fragments =
            grapharch_collectors_image::image_fragments::normalize(
                &attributes.body,
                &grapharch_collectors_image::image_fragments::VariantProbe {
                    project:  self.0.project.as_str(),
                    root:     self.1.as_deref(),
                    source:   self.0.path(),
                    bindings: self.6.as_deref(),
                },
            )
            .await?;
        let figures = super::figures::normalize(&image_fragments.body)?;
        let normalized_blocks = super::badges::normalize(
            &figures.body,
            frontmatter.letter_prefix.as_deref(),
        )?;
        let mut normalized_anchors = super::anchors::normalize(
            &super::html_links::normalize(&normalized_blocks),
        )?;
        if jsx.is_some() {
            // A component may have the id of a heading.
            normalized_anchors = super::anchors::distinct(&normalized_anchors);
        }
        let body = normalized_anchors.as_str();
        revision = format!(
            "semantic-includes-v2:{}:{revision}",
            expansion.revision
        );
        if self.4 && frontmatter.title.is_none() {
            frontmatter.title = Some(grapharch_core::page::default_title(
                body,
                self.0.path(),
            ));
        }
        if !self.13.is_empty() {
            frontmatter.grapharch.leave(&self.13);
            // Another page's file decides this.
            let left: Vec<_> = self.13.iter().map(NamedNode::as_str).collect(); // bounded: `self.13`.
            revision = grapharch_core::dataset::identity(
                "page-identifiers-elsewhere",
                &[&[revision.as_str()], left.as_slice()].concat(),
            )
            .into_string();
        }
        let input = match &frontmatter.grapharch.fragment {
            Some(fragment) => {
                self.0.select_fragment(NamedNode::new(fragment)?)?
            },
            None => self.0.clone(),
        };
        let fragments = super::markdown_structure::fragment_hints(
            &frontmatter.grapharch.fragments,
            &input.fragment_id(),
        )?;
        if let Some((title, route)) = &self.2 {
            ensure!(
                frontmatter
                    .title
                    .as_ref()
                    .is_none_or(|value| value == title),
                "conflicting Markdown title hints"
            );
            if let Some(value) = &frontmatter.page.permalink {
                ensure!(
                    grapharch_core::page::route(input.source(), Some(value))? ==
                        grapharch_core::page::route(
                            input.source(),
                            Some(route)
                        )?,
                    "conflicting Markdown route hints"
                );
            }
            frontmatter.title = Some(title.clone());
            frontmatter.page.permalink = Some(route.clone());
        }
        match &self.10 {
            Some(GivenAddress::Route(route)) => {
                frontmatter.page.permalink = Some(route.clone());
            },
            Some(GivenAddress::OfFile) => {
                frontmatter.page.permalink = None;
                frontmatter.page.aliases.clear();
            },
            None => {},
        }
        if let (true, Some(root)) = (self.8, &self.1) {
            let own = grapharch_core::page::route(
                &grapharch_core::page::source_path(root, input.path())?,
                frontmatter.page.permalink.as_deref(),
            )?;
            if !own.is_empty() {
                frontmatter.page.aliases.push(own);
            }
            frontmatter.page.permalink = Some("/".into());
        }
        let mut subject = frontmatter
            .grapharch
            .subject
            .as_deref()
            .map(NamedNode::new)
            .transpose()?;
        let mut metadata = expansion.metadata;
        let file = match &self.1 {
            Some(root) => {
                grapharch_core::page::source_path(root, input.path())?
            },
            None => input.source().to_owned(),
        };
        for key in &repeated {
            metadata.extend(key.quads(&input, &file)?);
        }
        let diagrams = grapharch_core::mermaid::MermaidPlace::quads(
            &input.fragment_id(),
            &file,
            &source,
        )?;
        if !diagrams.is_empty() {
            revision = format!("mermaid-places-v1:{revision}");
            metadata.extend(diagrams);
        }
        if let Some(page) = &jsx {
            // The names on other pages decide where references lead.
            let digest = Sha256::digest(page.markdown.as_bytes());
            revision = format!("mdx-v1:{}:{revision}", hex::encode(digest));
            metadata.extend(super::mdx_issues::quads(page, &input, &file)?);
        }
        for warning in &icons.warnings {
            metadata.extend(warning.quads(&input.fragment_id())?);
        }
        for warning in &figures.warnings {
            metadata.extend(warning.quads(&input.fragment_id(), &file)?);
        }
        for warning in &attributes.warnings {
            metadata.extend(warning.quads(&input.fragment_id())?);
        }
        for warning in &image_fragments.warnings {
            metadata.extend(warning.quads(&input.fragment_id())?);
        }
        let (display_body, repository_sections) =
            if matches!(self.9, Some(RepositoryInput::Readme)) {
                super::repository_sections::collect(
                    &input,
                    body,
                    subject.as_ref(),
                )?
            } else {
                (body.to_owned(), Vec::new())
            };
        metadata.extend(repository_sections);
        if self.1.is_some() || !fragments.is_empty() {
            let page = subject.clone().unwrap_or_else(|| input.fragment_id());
            let heading_rule = if self.7 || self.1.is_none() {
                grapharch_core::markdown::heading_ids::HeadingRule::Collapsed
            } else {
                grapharch_core::markdown::heading_ids::HeadingRule::Github
            };
            metadata.extend(super::markdown_structure::describe(
                &input,
                &page,
                &display_body,
                &fragments,
                heading_rule,
                self.11,
            )?);
        }
        if let Some(root) = &self.1 {
            use oxrdf::Literal;
            let fragment =
                subject.clone().unwrap_or_else(|| input.fragment_id());
            let source = grapharch_core::page::source_path(root, input.path())?;
            let aliases = super::route_aliases::RouteAliases::declared(
                &frontmatter.page.aliases,
            );
            metadata.extend(aliases.issues(&input.fragment_id())?);
            for route in aliases.routes {
                metadata.push(input.quad(
                    &fragment,
                    "routeAlias",
                    Literal::new_simple_literal(route),
                ));
            }

            if let Some(topic) =
                grapharch_core::repository::topic::Topic::authored(&source)
            {
                metadata.push(input.quad(
                    &fragment,
                    "repositoryTopic",
                    term(topic.term()),
                ));
            }
            if let Some(RepositoryInput::Document(document)) = self.9 {
                metadata.extend([
                    input.quad(&fragment, "type", term(document.term())),
                    input.quad(
                        &input.project,
                        "repositoryResource",
                        fragment.clone(),
                    ),
                ]);
                revision = format!("repository-document-v1:{revision}");
            }
            revision = format!("site-page-v13:{source}:{revision}");
            subject = Some(fragment.clone());
            metadata.push(input.quad(
                &input.fragment_id(),
                "partOf",
                fragment.clone(),
            ));
            if let Some(title) = &frontmatter.title {
                metadata.push(oxrdf::Quad::new(
                    fragment.clone(),
                    NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
                    Literal::new_simple_literal(title),
                    oxrdf::GraphName::DefaultGraph,
                ));
            }
            if let Some(description) = &frontmatter.description {
                anyhow::ensure!(
                    !description.trim().is_empty() && description.len() <= 2048,
                    "page description must contain 1–2048 bytes"
                );
                metadata.push(oxrdf::Quad::new(
                    fragment.clone(),
                    NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/description",
                    ),
                    Literal::new_simple_literal(description),
                    oxrdf::GraphName::DefaultGraph,
                ));
            }
            if let Some(hero) = &frontmatter.grapharch.hero {
                metadata.push(input.quad(
                    &fragment,
                    "heroKind",
                    Literal::new_simple_literal(hero),
                ));
            }
            metadata.extend(frontmatter.grapharch.quads(&input, &fragment)?);
            if let Some(icon) = super::page_regions::HeroIcon::parse(
                frontmatter.icon.as_deref(),
            )? {
                metadata.push(input.quad(&fragment, "heroIcon", icon));
            }
            if let Some(frame) = frontmatter.grapharch.frame {
                metadata.push(input.quad(&fragment, "pageFrame", frame.term()));
                for region in frame.hidden_regions() {
                    metadata.push(input.quad(
                        &fragment,
                        "hiddenRegion",
                        region,
                    ));
                }
            }
            for region in &frontmatter.hide {
                if let Some(region) = region.term() {
                    metadata.push(input.quad(
                        &fragment,
                        "hiddenRegion",
                        region,
                    ));
                }
            }
            if frontmatter.grapharch.showcase_gallery {
                metadata.push(input.quad(
                    &fragment,
                    "showcaseGallery",
                    Literal::from(true),
                ));
            }
            let license_route =
                plain_license.then(|| format!("licenses/{source}"));
            let route = grapharch_core::page::route(
                &source,
                frontmatter
                    .page
                    .permalink
                    .as_deref()
                    .or(license_route.as_deref()),
            )?;
            let navigation_order =
                frontmatter.page.nav_order.unwrap_or_else(|| {
                    grapharch_core::page::default_navigation_order(&route)
                });
            metadata.extend([
                input.quad(
                    &fragment,
                    "type",
                    grapharch_core::namespace::term("Page"),
                ),
                input.quad(
                    &fragment,
                    "sourcePath",
                    Literal::new_simple_literal(&source),
                ),
                input.quad(
                    &fragment,
                    "route",
                    Literal::new_simple_literal(route),
                ),
                input.quad(
                    &fragment,
                    "navigationOrder",
                    Literal::from(navigation_order),
                ),
                input.quad(
                    &fragment,
                    "navigationHidden",
                    Literal::from(frontmatter.page.nav_exclude),
                ),
            ]);
            if frontmatter.page.noindex {
                metadata.push(input.quad(
                    &fragment,
                    "noindex",
                    Literal::from(true),
                ));
            }
            if let Some(parent) = &frontmatter.page.parent {
                metadata.push(input.quad(
                    &fragment,
                    "parentTitle",
                    Literal::new_simple_literal(parent),
                ));
            }
            ensure!(
                frontmatter.title.is_some(),
                "{}: website pages require a frontmatter title",
                source
            );
        }
        if self.3 {
            // The hero's background image is an image reference of the page.
            let described = match &frontmatter.grapharch.hero_image {
                Some(image) => format!("{body}\n\n![Hero image]({image})\n"),
                None => body.to_owned(),
            };
            let images = grapharch_collectors_image::markdown_images::describe(
                &input,
                self.1.as_deref(),
                &described,
                self.6.as_deref(),
                &grapharch_collectors_image::markdown_images::AuthoredPage {
                    file:   match &self.1 {
                        Some(root) => {
                            grapharch_core::page::source_path(
                                root,
                                input.path(),
                            )?
                        },
                        None => {
                            input
                                .path()
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned()
                        },
                    },
                    source: &source,
                },
            )
            .await?;
            if !images.is_empty() {
                // Whether an image file exists is observed input too.
                revision = format!(
                    "markdown-images-v2:{}:{revision}",
                    digest(&images)
                );
            }
            metadata.extend(images);
        }
        if let Some(root) = &self.1 {
            // Repository-file existence is observed input: it joins the
            // revision so a changed tree never reuses stale references.
            let relative =
                grapharch_core::page::source_path(root, input.path())?;
            let files = grapharch_collector_support::reference_facts::RepositoryFiles::open(root);
            let references =
                grapharch_collector_support::reference_facts::describe(
                    &input,
                    root,
                    &relative,
                    (&source, body),
                    &files,
                    matches!(self.9, Some(RepositoryInput::Readme)),
                )
                .await?;
            revision =
                format!("references-v1:{}:{revision}", digest(&references));
            metadata.extend(references);
        }
        let mut quads = input.description(
            &display_body,
            "text/markdown",
            subject,
            frontmatter.title.as_deref(),
            &revision,
        )?;
        quads.extend(metadata);
        for quad in quads {
            stream.write(quad).await?;
        }
        Ok(revision)
    }
}

/// The digest of observed statements, for a source revision.
fn digest(quads: &[oxrdf::Quad]) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for quad in quads {
        hash.update(quad.to_string().as_bytes());
    }
    hex::encode(hash.finalize())
}

#[async_trait]
impl Collector for SparqlFile {
    fn identity(&self) -> Result<grapharch_core::SourceIdentity<'_>> {
        self.0.identity()
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let (source, revision) = self.0.authored().await?;
        let mut subject = None;
        for line in source.lines() {
            if let Some(pragma) = line.trim().strip_prefix("# grapharch:") {
                let Some(value) = pragma.strip_prefix("subject ") else {
                    bail!("unsupported SPARQL documentation pragma: {pragma}")
                };
                ensure!(
                    subject.is_none(),
                    "conflicting SPARQL subject pragmas"
                );
                subject = Some(NamedNode::new(value.trim())?);
            }
        }
        let quads = self.0.description(
            &source,
            "application/sparql-query",
            subject,
            None,
            &revision,
        )?;
        stream.push(quads).await?;
        Ok(revision)
    }
}

#[cfg(test)]
mod tests;
