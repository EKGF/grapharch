//! A configuration that declares a `ga:Project` builds its single target with
//! the configured publication pipeline.
use {
    super::request::BuildRequest,
    anyhow::{Result, ensure},
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        resolved_plan::ResolvedPlan,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::Term,
    std::path::Path,
};

impl BuildRequest {
    pub(super) async fn configured(
        &self,
        root: &Path,
        definitions: &Path,
    ) -> Result<(Dataset, ResolvedPlan)> {
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let result = RdfFile::new(
            "urn:grapharch:configuration-inspection",
            "urn:grapharch:configuration-inspection",
            definitions.to_owned(),
        )?
        .collect(&writer)
        .await;
        drop(writer);
        worker.await??;
        result?;
        let view =
            RevisionView::new(dataset.clone(), dataset.snapshot().await?);
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?project ?target ?renderer WHERE {{ {} }} \
                 LIMIT 3",
                view.pattern(
                    &format!(
                        "?project a {} ; {} ?target . ?target {} ?renderer",
                        grapharch_core::namespace::term("Project"),
                        grapharch_core::namespace::term("target"),
                        grapharch_core::namespace::term("renderer")
                    ),
                    0
                )
            ))
            .await?;
        let row = rows.next().await?.ok_or_else(|| {
            anyhow::anyhow!(
                "{} must declare a ga:Project and target; use explicit \
                 publication commands for a multi-target configuration",
                definitions.display()
            )
        })?;
        ensure!(
            rows.next().await?.is_none(),
            "multiple configured targets: choose one with publication \
             build-site/build-family --project ... --target ..."
        );
        let (
            Term::NamedNode(project),
            Term::NamedNode(target),
            Term::NamedNode(renderer),
        ) = (&row["project"], &row["target"], &row["renderer"])
        else {
            anyhow::bail!("invalid configured publication identities")
        };
        ensure!(
            matches!(
                view.optional(target, "scope").await?,
                Some(Term::NamedNode(_))
            ),
            "{} declares ga:Project {project}, which replaces the \
             zero-configuration website, so its target {target} needs a \
             ga:scope naming a ga:Scope of the subjects to publish. To keep \
             the generated website and only add a theme, a site registry or \
             exclusions, remove the ga:Project and declare those statements \
             on an `a ga:SiteOverlay` resource instead",
            definitions.display()
        );
        if grapharch_core::definitions::Renderer::from_node(renderer)? ==
            grapharch_core::definitions::Renderer::Website
        {
            let built = crate::app::website::collect_with_access(
                root,
                definitions,
                project.as_str(),
                target.as_str(),
                4,
                &|project, request| {
                    grapharch_collectors_image::cached_http_image(
                        project,
                        request,
                        self.options.image_cache_mode(),
                    )
                },
                crate::app::website::WebsiteBuildOptions {
                    forge:        self.options.forge_access(),
                    site_url:     self.options.site_url.as_ref(),
                    max_prefixes: self.options.max_prefixes,
                    pdfs:         self.options.pdfs,
                },
            )
            .await?;
            Ok((built.dataset, built.plan))
        } else {
            ensure!(
                self.options.site_url.is_none(),
                "--site-url requires a website target"
            );
            ensure!(
                self.options.max_prefixes.is_none(),
                "--max-prefixes requires a website target"
            );
            let source =
                if grapharch_collector_scanner::git::enclosing_repository(
                    root,
                    project.as_str(),
                )
                .await?
                .is_some()
                {
                    crate::app::ontology_family::FamilySource::LocalRepository(
                        root,
                    )
                } else {
                    crate::app::ontology_family::FamilySource::Directory(root)
                };
            let built = Box::pin(crate::app::ontology_family::collect_from(
                Dataset::memory()?,
                source,
                definitions,
                project.as_str(),
                target.as_str(),
                4,
            ))
            .await?;
            Ok((built.dataset, built.plan))
        }
    }
}
