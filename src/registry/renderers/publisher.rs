//! The reusable publication runtime: schedules renders of resolved plans and
//! hands each to the renderer suite that writes it.
use {
    super::{PublishOutcome, suite::RendererSuite},
    anyhow::{Result, ensure},
    grapharch_core::{
        dataset::Dataset,
        resolved_plan::ResolvedPlan,
        view::RevisionView,
    },
    grapharch_known_vocabularies::Registry,
    grapharch_planner::outputs::PairedPdf,
    grapharch_render_engine::{
        collected_images,
        compile_engine as engine,
        files::{
            Ticket,
            {self},
        },
        model::Plan,
        output_claim::OutputClaim,
        record,
        site_bar::{
            SiteBar,
            {self},
        },
        site_bar_skin::SiteBarSkin,
    },
    grapharch_renderers_rdf::RdfRenderer,
    grapharch_renderers_website::WebsiteSiteBarSkin,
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

/// Reusable publication runtime. Clones share bounded workers and compiler
/// assets.
#[derive(Clone)]
pub struct Publisher {
    pub book_executable:          Option<PathBuf>,
    pub book_jobs:                usize,
    pub policy:                   grapharch_core::build_policy::BuildPolicy,
    /// Whether PDFs are compiled now or when a preview opens them.
    pub pdfs:                     grapharch_preview::Pdfs,
    pub dataset:                  Dataset,
    pub session:                  String,
    pub sequence:                 Arc<AtomicU64>,
    pub coordination:             Arc<Mutex<()>>,
    pub workers:                  Arc<Semaphore>,
    pub compile_slots:            Arc<Semaphore>,
    pub assets:                   Arc<OnceCell<Arc<engine::Assets>>>,
    pub edition:                  Option<grapharch_core::pdf_name::Edition>,
    /// Whether a PDF target's file replaces those of its other editions.
    pub(super) replaces_editions: bool,
    /// Whether the outputs of contained targets are part of the website's.
    pub(super) owns_contained:    bool,
    /// The website bar atop specification pages embedded in a website.
    pub site_bar:                 Option<site_bar::SiteBar>,
    /// Where an embedding website moves the PDF edition, as linked from the
    /// edition's pages.
    pub pdf_link:                 Option<String>,
    pub term_targets: Option<Arc<grapharch_core::reference::NamespaceTargets>>,
    /// What one publication may hold.
    pub(super) capacity:
        grapharch_core::publication_capacity::PublicationCapacity,
    /// Which earlier output may be replaced.
    pub(super) claim:             OutputClaim,
}

impl Publisher {
    /// Create a runtime for one shared dataset. Reuse it for editor previews.
    pub fn new(dataset: Dataset) -> Self {
        Self {
            book_executable: None,
            book_jobs: 2,
            policy: grapharch_core::build_policy::BuildPolicy::default(),
            pdfs: grapharch_preview::Pdfs::Compiled,
            dataset,
            session: Uuid::new_v4().to_string(),
            sequence: Arc::new(AtomicU64::new(1)),
            coordination: Arc::new(Mutex::new(())),
            workers: Arc::new(Semaphore::new(2)),
            compile_slots: Arc::new(Semaphore::new(1)),
            assets: Arc::new(OnceCell::new()),
            edition: None,
            replaces_editions: false,
            owns_contained: false,
            site_bar: None,
            pdf_link: None,
            term_targets: None,
            capacity: Default::default(),
            claim: OutputClaim::default(),
        }
    }

    /// Choose what quality issues do to the publication. Default is lenient.
    pub fn with_policy(
        mut self,
        policy: grapharch_core::build_policy::BuildPolicy,
    ) -> Self {
        self.policy = policy;
        self
    }

    /// Choose whether PDFs are compiled now. Default is now.
    pub(crate) fn with_pdfs(mut self, pdfs: grapharch_preview::Pdfs) -> Self {
        self.pdfs = pdfs;
        self
    }

    /// Publish within `capacity` instead of the default limits.
    pub(crate) fn with_capacity(
        mut self,
        capacity: grapharch_core::publication_capacity::PublicationCapacity,
    ) -> Self {
        self.capacity = capacity;
        self
    }

    /// Replace the earlier output that `claim` admits. The default is only
    /// the output of the same target.
    pub(crate) fn with_claim(mut self, claim: OutputClaim) -> Self {
        self.claim = claim;
        self
    }

    /// Name PDF editions for an explicit edition build input. Rendering a
    /// PDF without one fails.
    pub fn with_edition(
        mut self,
        edition: grapharch_core::pdf_name::Edition,
    ) -> Self {
        self.edition = Some(edition);
        self
    }

    /// Remove the PDFs of a target's other editions when it is published,
    /// because the output directory describes one build. By default they stay
    /// beside each other.
    pub(crate) fn replacing_editions(mut self) -> Self {
        self.replaces_editions = true;
        self
    }

    /// Replace the outputs of the targets that the website contains together
    /// with the website, because the same build writes them into it again. By
    /// default each contained target replaces its own output.
    pub(crate) fn owning_contained(mut self) -> Self {
        self.owns_contained = true;
        self
    }

    /// Where outputs of other publications within that of `plan` stay when
    /// it is replaced.
    pub(super) fn retained(&self, plan: &Plan) -> Vec<String> {
        if self.owns_contained {
            Vec::new()
        } else {
            plan.targets.nested().to_vec() // bounded: the project's targets.
        }
    }

    /// Show `bar` atop every page of a specification edition, which a
    /// website publishes in its Specs chapter.
    pub fn with_site_bar(mut self, bar: SiteBar) -> Self {
        self.site_bar = Some(bar);
        self
    }

    pub(crate) fn with_term_targets(
        mut self,
        targets: Arc<grapharch_core::reference::NamespaceTargets>,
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
        if RendererSuite::of(renderer) == RendererSuite::Rdf {
            return RdfRenderer::new(self.dataset.clone(), self.policy)
                .run(handle, root, job)
                .await;
        }
        let mut plan = Plan::read(self.dataset.clone(), handle).await?;
        plan.policy = self.policy;
        plan.capacity = self.capacity;
        let paired_pdf =
            PairedPdf::read(&plan.source, &plan.target, renderer).await?;
        plan.companion_pdf = paired_pdf == PairedPdf::Compiled;
        plan.site_bar = self.site_bar.clone();
        plan.term_targets = match &self.term_targets {
            Some(targets) => Some(targets.clone()),
            // A website decides where its links lead by itself.
            None if RendererSuite::of(plan.renderer) ==
                RendererSuite::Website =>
            {
                None
            },
            None => Some(Registry::official_targets().await?),
        };
        plan.pdf_link = self.pdf_link.clone();
        if plan.companion_pdf &&
            RendererSuite::of(plan.renderer) != RendererSuite::Website
        {
            plan.pdf_file = Some(
                grapharch_core::pdf_name::PdfName::read(
                    &plan.source,
                    &plan.target,
                    self.edition.as_ref(),
                )
                .await?
                .file_name(),
            );
        }
        // Links by target IRI reach each PDF target's named edition.
        plan.targets = grapharch_core::target_links::TargetLinks::read(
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
            source: None,
            replaces: None,
            successor: None,
        };
        let subject = plan.job_subject();
        let published = subject.published_name(&[
            &self.policy.to_string(),
            &format!("{:?}", self.edition),
            &format!("{:?}", self.pdfs),
        ]);
        record::begin(&subject, &job, &published, self.policy).await?;
        let result = async {
            // Collection, documentation and planning recorded their issues in
            // the plan; a fail-fast build stops at the first before rendering,
            // and the failed job records it.
            self.policy.admit_all(&plan.quality)?;
            plan.images = collected_images::Images::read(&plan).await?;
            if RendererSuite::of(plan.renderer) == RendererSuite::PdfFile {
                self.publish_pdf_file(&plan, &root, destination, &published)
                    .await
            } else {
                self.publish(&mut plan, destination, ticket, &published)
                    .await
            }
        }
        .await;
        record::conclude(&subject, &root, &job, result).await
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
