//! Zero-configuration collection of a tree materialized from a pinned source.
use {
    super::{discover::Inventory, plain::plain},
    anyhow::{Result, ensure},
    grapharch_collectors_git::{checkouts::PinnedTree, git::RepositoryOrigin},
    grapharch_collectors_repository::{
        ForgeAccess,
        RepositoryDiscoverer,
        RepositoryRecord,
        RustSource,
    },
    grapharch_core::{
        Collector,
        dataset::Dataset,
        network::Network,
        resolved_plan::ResolvedPlan,
    },
    oxrdf::NamedNode,
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// Collect a materialized tree with the zero-configuration defaults.
///
/// `origin` is the repository that the files are from. `project` and
/// `source` are the identities of the pinned origin, so they do
/// not depend on where the tree was materialized.
/// A tree carrying GraphArch or MkDocs configuration must use the runner that
/// honours that configuration instead.
pub(crate) async fn collect(
    root: &Path,
    origin: &RepositoryOrigin,
    project: NamedNode,
    source: &str,
    extra: Vec<Arc<dyn Collector>>,
    license_assets: &[PathBuf],
) -> Result<(Dataset, ResolvedPlan)> {
    ensure!(
        !super::hints::Requested::is_stated(root).await?,
        "a zero-configuration tree cannot contain GraphArch configuration; \
         use the exact-revision runner"
    );
    let mut inventory = Inventory::read(
        root,
        &root.join(".grapharch-output"),
        grapharch_core::source_walk::SourceBudget::DEFAULT,
        &super::hints::SiteHints::default(),
    )
    .await?;
    inventory.pinned = Some(Arc::new(
        PinnedTree::of(&project, origin, root).await?,
    ));
    ensure!(
        inventory.mkdocs.is_none(),
        "a zero-configuration tree cannot contain GraphArch or MkDocs \
         configuration; use the exact-revision or MkDocs runner"
    );
    // These sources are already collected as downloadable license resources.
    inventory.files.retain(|path| {
        !path.strip_prefix(root).is_ok_and(|relative| {
            license_assets.iter().any(|license| license == relative)
        })
    });
    // A pinned build never reads live forge data: Git and manifests only.
    let facts =
        RepositoryDiscoverer::new(ForgeAccess::Never, Network::offline())
            .discover(root)
            .await;
    let repository = super::plain::Repository {
        address:           crate::app::site_address::SettledAddress::default(),
        stated:            None,
        name:              facts.name(),
        package:           facts.has_package(),
        web:               facts.forge.as_ref().map(|forge| forge.web_url()),
        // A pinned build reads remote images only from the cache.
        network:           Network::offline(),
        forge:             ForgeAccess::Never,
        families_checkout: None,
        pdfs:              grapharch_preview::Pdfs::Compiled,
    };
    let mut extra = extra;
    if let Some(rust) =
        RustSource::new(project.clone(), root, source.to_owned(), &facts)
    {
        extra.push(Arc::new(rust));
    }
    extra.push(Arc::new(RepositoryRecord::new(
        project.clone(),
        source.to_owned(),
        facts,
    )));
    plain(
        &inventory,
        project,
        extra,
        &repository,
        &super::hints::SiteHints::default(),
        grapharch_documentors_rdf::ReferenceLimits::default(),
        super::plain::DefinedSite::default(),
    )
    .await
}
