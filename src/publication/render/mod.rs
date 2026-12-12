//! Static HTML and embedded Typst/PDF publication from immutable target plans.

mod abbreviations;
mod appendix;
mod book_pool;
mod book_process;
mod book_worker;
mod bookshelf;
mod callouts;
mod class_diagram;
mod code;
mod collected_images;
mod companion_contents;
mod companion_headings;
mod content;
mod content_blocks;
mod cover;
mod credit;
mod credits;
mod diagnostic_graph;
mod diagram_notes;
mod document_metadata;
mod engine;
mod file_release;
mod files;
mod fonts;
mod html;
mod image_data;
mod job_subject;
mod legal_text;
mod markdown_html;
mod markup;
mod model;
mod native_typst;
mod nested;
mod normative;
mod notices;
mod ontology_card;
mod owned_file;
mod paired_pdf;
mod pdf_download;
mod pdf_file;
mod pdf_standard;
mod project_description;
mod rdf_file;
mod rdf_plan;
pub use pdf_file::typst_source;
mod people;
mod provenance;
mod publication_date;
mod quality;
mod rdf_tables;
mod record;
mod site_bar;
mod site_bar_skin;
mod software_cover;
mod specification;
pub(crate) use specification::edition_pages::edition_outline;
mod staging;
mod table_captions;
mod typst;
mod typst_breaks;
mod typst_entry;
mod typst_markdown;
mod website;
pub(crate) async fn prepare_book_worker(root: &Path) -> Result<()> {
    book_worker::prepare(root).await
}
pub(crate) async fn compile_book(root: &Path, main: &str) -> Result<()> {
    book_worker::compile(root, main).await
}
pub use {
    model::{BookPublication, PublicationManifest},
    site_bar::{SiteBar, SiteBarVersion},
    site_bar_skin::SiteBarSkin,
};
pub(crate) fn book_compiler_fingerprint() -> String {
    bookshelf::compiler_digest()
}
use {
    crate::publication::{
        dataset::Dataset,
        plan::ResolvedPlan,
        view::RevisionView,
    },
    anyhow::{Result, ensure},
    files::Ticket,
    staging::Staging,
    std::{
        future::Future,
        path::{Path, PathBuf},
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        },
    },
    tokio::sync::{Mutex, OnceCell, Semaphore},
    uuid::Uuid,
};
pub(crate) use {
    model::{Plan, title as page_title},
    pdf_standard::PdfStandard,
    rdf_file::RdfPublication,
};

/// A successfully promoted artifact generation.
pub struct Publication {
    /// Target-owned artifact directory.
    pub directory: PathBuf,
    /// Provenance identifying the input, plan, and output owner.
    pub manifest:  PublicationManifest,
    /// Directory retaining the generation's Typst source, which is the
    /// artifact directory unless the target owns only its PDF file.
    pub source:    PathBuf,
}

impl Publication {
    /// The published PDF edition, if this generation has one.
    pub fn pdf(&self) -> Option<PathBuf> {
        self.manifest
            .pdf
            .as_ref()
            .map(|name| self.directory.join(name))
    }

    /// The Typst source the PDF was compiled from.
    pub fn typst_source(&self) -> PathBuf { self.source.join("main.typ") }

    /// The quality-issues report, when this generation has one.
    pub fn quality_report(&self) -> Option<PathBuf> {
        let report = self.directory.join(QUALITY_REPORT);
        report.is_file().then_some(report)
    }

    /// Report every issue, print the one-line summary with the report path,
    /// and fail when the build policy says the issues fail the build. Call it
    /// after all output is written.
    pub fn conclude(&self) -> Result<()> { self.conclude_with(&[]) }

    /// [`Self::conclude`], counting the issues of publications built beside
    /// this one, such as a website's specifications.
    pub fn conclude_with(
        &self,
        beside: &[crate::publication::diagnostics::Diagnostic],
    ) -> Result<()> {
        for issue in beside {
            eprintln!("{issue}");
        }
        let verdict = self
            .manifest
            .policy
            .verdict(self.manifest.diagnostics.iter().chain(beside));
        for issue in &self.manifest.diagnostics {
            eprintln!("{issue}");
        }
        eprintln!(
            "{}",
            verdict.summary(self.quality_report().as_deref())
        );
        verdict.ensure_passed()
    }
}

/// Route of a website's quality-issues report.
pub const QUALITY_REPORT: &str = "quality-issues.html";

/// Superseded work never replaces a newer accepted request's artifacts.
pub enum PublishOutcome {
    /// A complete generation was promoted.
    Published(Box<Publication>),
    /// A newer request superseded this work.
    Superseded,
}

/// Reusable publication runtime. Clones share bounded workers and compiler
/// assets.
#[derive(Clone)]
pub struct Publisher {
    book_executable: Option<PathBuf>,
    book_jobs:       usize,
    policy:          crate::publication::build_policy::BuildPolicy,
    dataset:         Dataset,
    session:         String,
    sequence:        Arc<AtomicU64>,
    coordination:    Arc<Mutex<()>>,
    workers:         Arc<Semaphore>,
    compile_slots:   Arc<Semaphore>,
    assets:          Arc<OnceCell<Arc<engine::Assets>>>,
    edition:         Option<crate::publication::pdf_name::Edition>,
    /// The website bar atop specification pages embedded in a website.
    site_bar:        Option<site_bar::SiteBar>,
    /// Where an embedding website moves the PDF edition, as linked from the
    /// edition's pages.
    pdf_link:        Option<String>,
    term_targets: Option<Arc<crate::publication::reference::NamespaceTargets>>,
}

impl Publisher {
    /// Create a runtime for one shared dataset. Reuse it for editor previews.
    pub fn new(dataset: Dataset) -> Self {
        Self {
            book_executable: None,
            book_jobs: 2,
            policy: crate::publication::build_policy::BuildPolicy::default(),
            dataset,
            session: Uuid::new_v4().to_string(),
            sequence: Arc::new(AtomicU64::new(1)),
            coordination: Arc::new(Mutex::new(())),
            workers: Arc::new(Semaphore::new(2)),
            compile_slots: Arc::new(Semaphore::new(1)),
            assets: Arc::new(OnceCell::new()),
            edition: None,
            site_bar: None,
            pdf_link: None,
            term_targets: None,
        }
    }

    /// Choose what quality issues do to the publication. Default is lenient.
    pub fn with_policy(
        mut self,
        policy: crate::publication::build_policy::BuildPolicy,
    ) -> Self {
        self.policy = policy;
        self
    }

    /// Name PDF editions for an explicit edition build input. Rendering a
    /// PDF without one fails.
    pub fn with_edition(
        mut self,
        edition: crate::publication::pdf_name::Edition,
    ) -> Self {
        self.edition = Some(edition);
        self
    }

    /// Show `bar` atop every page of a specification edition, which a
    /// website publishes in its Specs chapter.
    pub fn with_site_bar(mut self, bar: SiteBar) -> Self {
        self.site_bar = Some(bar);
        self
    }

    pub(crate) fn with_term_targets(
        mut self,
        targets: Arc<crate::publication::reference::NamespaceTargets>,
    ) -> Self {
        self.term_targets = Some(targets);
        self
    }

    /// Link the PDF edition at `href` from the edition's pages, where the
    /// website that embeds them moves it.
    pub(crate) fn with_pdf_link(mut self, href: String) -> Self {
        self.pdf_link = Some(href);
        self
    }

    /// The skin of the website `handle` publishes, for the site bar of the
    /// specifications it embeds.
    pub async fn site_bar_skin(
        &self,
        handle: &ResolvedPlan,
    ) -> Result<SiteBarSkin> {
        let plan = Plan::read(self.dataset.clone(), handle.clone()).await?;
        SiteBarSkin::read(&plan).await
    }

    /// Apply an optional command-line edition input; PDFs still require one.
    pub fn with_edition_input(
        mut self,
        edition: Option<crate::publication::pdf_name::Edition>,
    ) -> Self {
        self.edition = edition;
        self
    }

    /// Choose the native CLI executable and bounded PDF worker count.
    pub fn with_book_workers(
        mut self,
        executable: PathBuf,
        jobs: usize,
    ) -> Result<Self> {
        ensure!(
            executable.is_file(),
            "book worker executable does not exist"
        );
        ensure!(
            (1..=8).contains(&jobs),
            "book workers must be between 1 and 8"
        );
        self.book_executable = Some(executable);
        self.book_jobs = jobs;
        Ok(self)
    }

    /// Schedule a render. Request order is assigned synchronously, before the
    /// returned future is polled, so reordered task scheduling cannot revive
    /// old work.
    pub fn render(
        &self,
        plan: &ResolvedPlan,
        root: &Path,
    ) -> impl Future<Output = Result<PublishOutcome>> + Send + 'static {
        let sequence = self.next_sequence();
        let publisher = self.clone();
        let plan = plan.clone();
        let root = root.to_owned();
        let job = Uuid::new_v4().to_string();
        async move {
            let sequence = sequence?;
            publisher.run(plan, root, sequence, job).await
        }
    }

    fn next_sequence(&self) -> Result<u64> {
        let mut current = self.sequence.load(Ordering::Relaxed);
        loop {
            let next = current.checked_add(1).ok_or_else(|| {
                anyhow::anyhow!("publication request sequence overflow")
            })?;
            match self.sequence.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Ok(current),
                Err(observed) => current = observed,
            }
        }
    }

    async fn run(
        &self,
        handle: ResolvedPlan,
        root: PathBuf,
        sequence: u64,
        job: String,
    ) -> Result<PublishOutcome> {
        let _worker = self.workers.clone().acquire_owned().await?;
        let renderer =
            RevisionView::new(self.dataset.clone(), handle.snapshot.clone())
                .renderer(&handle.id)
                .await?;
        if !renderer.arranges_scope() {
            return self.run_rdf(handle, root, job).await;
        }
        let mut plan = Plan::read(self.dataset.clone(), handle).await?;
        plan.policy = self.policy;
        let paired_pdf =
            paired_pdf::PairedPdf::read(&plan.source, &plan.target, renderer)
                .await?;
        plan.companion_pdf = paired_pdf == paired_pdf::PairedPdf::Compiled;
        plan.site_bar = self.site_bar.clone();
        plan.term_targets = self.term_targets.clone();
        plan.pdf_link = self.pdf_link.clone();
        if plan.companion_pdf &&
            plan.renderer != crate::publication::Renderer::Website
        {
            plan.pdf_file = Some(
                crate::publication::pdf_name::PdfName::read(
                    &plan.source,
                    &plan.target,
                    self.edition.as_ref(),
                )
                .await?
                .file_name(),
            );
        }
        // Links by target IRI reach each PDF target's named edition.
        plan.targets = crate::publication::target_links::TargetLinks::read(
            &plan.dataset,
            &plan.source,
            &plan.project,
            &plan.target,
            self.edition.as_ref(),
        )
        .await?;
        let destination =
            files::prepare(&root, &plan.destination, &plan.targets).await?;
        let ticket = Ticket {
            session: self.session.clone(),
            sequence,
            job: job.clone(),
            project: plan.project.as_str().to_owned(),
            target: plan.target.as_str().to_owned(),
        };
        record::begin(
            &plan.job_subject(),
            &destination,
            &job,
            self.policy,
        )
        .await?;
        let result = async {
            // Collection, documentation and planning recorded their issues in
            // the plan; a fail-fast build stops at the first before rendering,
            // and the failed job records it.
            self.policy.admit_all(&plan.quality)?;
            plan.images = collected_images::Images::read(&plan).await?;
            if plan.renderer == crate::publication::Renderer::Typst {
                self.publish_pdf_file(&plan, &root, destination, &job).await
            } else {
                self.publish(&mut plan, destination, ticket, &job).await
            }
        }
        .await;
        record::conclude(&plan.job_subject(), &job, result).await
    }

    async fn publish(
        &self,
        plan: &mut Plan,
        destination: PathBuf,
        ticket: Ticket,
        job: &str,
    ) -> Result<PublishOutcome> {
        if !files::register(
            destination.clone(),
            ticket.clone(),
            self.coordination.clone(),
            plan.targets.nested().to_vec(),
        )
        .await?
        {
            return Ok(PublishOutcome::Superseded);
        }
        let stage = Staging::new(&destination).await?;
        let result = async {
            let image_files =
                if plan.renderer == crate::publication::Renderer::Website {
                    Vec::new()
                } else {
                    plan.images.write(plan, &stage.path).await?
                };
            let cover_logo = if matches!(
                plan.renderer.as_str(),
                "typst" | "specification" | "bookshelf"
            ) {
                let theme = typst::theme(plan).await?;
                cover::write_logo(plan, &theme, &stage.path).await?
            } else {
                None
            };
            let website_files =
                if plan.renderer == crate::publication::Renderer::Website {
                    Some(website::write(plan, &stage.path).await?)
                } else {
                    None
                };
            let page_files = if plan.renderer ==
                crate::publication::Renderer::SpecificationPages
            {
                Some(specification::pages::write(plan, &stage.path).await?)
            } else {
                None
            };
            let book_files =
                if plan.renderer == crate::publication::Renderer::Bookshelf {
                    Some(
                        Box::pin(bookshelf::write(
                            plan,
                            &stage.path,
                            &destination,
                            self.policy,
                            self.book_executable.as_deref(),
                            self.book_jobs,
                        ))
                        .await?,
                    )
                } else {
                    None
                };
            // Every issue of this publication: those recorded in the plan and
            // those the renderer found.
            let mut diagnostics = plan.quality.clone();
            if let Some((_, rendered)) = &book_files {
                diagnostics.extend(rendered.iter().cloned());
            } else if let Some((_, rendered)) = &page_files {
                diagnostics.extend(rendered.iter().cloned());
            } else if let Some((_, catalog)) = &website_files {
                diagnostics.extend(catalog.issues()?);
            } else {
                let rendered = content::write(plan, &stage.path).await?;
                diagnostics.extend(
                    rendered
                        .into_iter()
                        .filter(|issue| !plan.quality.contains(issue)),
                );
            }
            // Every issue carries the severity its code is declared with.
            let diagnostics: Vec<_> = diagnostics
                .into_iter()
                .map(|issue| plan.issue_severities.apply(issue))
                .collect();
            if plan.is_html() {
                let style = if matches!(
                    plan.renderer.as_str(),
                    "specification" | "specification-pages" | "bookshelf"
                ) {
                    specification::STYLE
                } else {
                    html::STYLE
                };
                let keywords = plan
                    .conformance
                    .css(
                        plan,
                        crate::publication::core::theme_builtin::Builtin::Specification,
                    )
                    .await?;
                async_fs_io::write_bytes(
                    stage.path.join("style.css"),
                    (format!(
                        "{style}\n{}\n{}\n{}\n{keywords}",
                        concat!(
                            include_str!("callouts.css"),
                            include_str!("diagrams.css"),
                            include_str!("inline-code.css")
                        ),
                        include_str!("provenance.css"),
                        if plan.renderer ==
                            crate::publication::Renderer::Bookshelf
                        {
                            include_str!("bookshelf.css")
                        } else {
                            ""
                        }
                    ))
                    .as_ref(),
                )
                .await?;
            }
            if let Some(name) = &plan.pdf_file {
                let pdf = if let Some((_, catalog)) = &website_files {
                    ensure!(
                        !async_fs_io::try_exists(stage.path.join(name)).await?,
                        "website PDF route conflicts with a published \
                         resource: {name}"
                    );
                    self.compile_website_pdf(plan, catalog, &stage.path).await?
                } else {
                    self.compile(&stage.path).await?
                };
                async_fs_io::write_bytes(stage.path.join(name), (pdf).as_ref())
                    .await?;
            }
            let mut manifest = plan.manifest(job);
            if let Some((files, _)) = website_files {
                manifest.files = files;
                manifest.files.extend(plan.pdf_file.iter().cloned());
            }
            if let Some((files, _)) = page_files {
                manifest.files = files;
            }
            if let Some((files, _)) = book_files {
                manifest.files = files;
                manifest.books =
                    bookshelf::manifest_books(plan, &stage.path).await?;
            }
            manifest.files.extend(image_files);
            manifest.files.extend(cover_logo);
            manifest.files.push(
                crate::publication::icon::write_licenses(&stage.path).await?,
            );
            manifest.diagnostics = diagnostics;
            manifest.policy = self.policy;
            let metadata = serde_yaml::to_string(&manifest)?;
            ensure!(
                metadata.len() as u64 <= files::METADATA_LIMIT,
                "publication manifest exceeds byte budget"
            );
            async_fs_io::write_bytes(
                stage.path.join("manifest.yaml"),
                (metadata).as_ref(),
            )
            .await?;
            if !files::promote(
                &stage,
                destination.clone(),
                ticket,
                self.coordination.clone(),
                plan.targets.nested().to_vec(),
            )
            .await?
            {
                return Ok(PublishOutcome::Superseded);
            }
            Ok(PublishOutcome::Published(Box::new(Publication {
                source: destination.clone(),
                directory: destination,
                manifest,
            })))
        }
        .await;
        stage.finish(result).await
    }
}

#[cfg(test)]
mod future_budget_tests {
    use super::*;
    #[test]
    fn publication_future_stays_within_the_stack_budget() -> Result<()> {
        let publisher = Publisher::new(Dataset::memory()?);
        let plan = ResolvedPlan {
            id:       oxrdf::NamedNode::new("urn:test:plan")?,
            snapshot: oxrdf::NamedNode::new("urn:test:snapshot")?,
        };
        let future = publisher.render(&plan, Path::new("unused"));
        let bytes = std::mem::size_of_val(&future);
        ensure!(
            bytes < 64 * 1024,
            "publication future uses {bytes} stack bytes"
        );
        Ok(())
    }
}

mod image_variants;

mod footnotes;
