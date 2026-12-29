//! Build a source-owned MkDocs publication from a pinned, non-executing Git
//! tree.
use {
    super::{showcase_configuration::ShowcaseConfiguration, website},
    anyhow::{Result, ensure},
    grapharch_collectors_asset::TextAssetFile,
    grapharch_collectors_git::git,
    grapharch_collectors_markdown::mkdocs::MkDocs,
    grapharch_core::{
        Collector,
        dataset::{Dataset, identity},
        resolved_plan::ResolvedPlan,
    },
    oxrdf::NamedNode,
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// The GraphArch settings of a MkDocs showcase.
const SETTINGS: &[&str] = &[
    "gitRepository",
    "gitCommit",
    "mkdocsConfiguration",
    "materializedPath",
    "licensePath",
];

/// The pinned MkDocs tree a showcase imports.
struct Source {
    repository:    String,
    commit:        String,
    configuration: PathBuf,
    paths:         Vec<PathBuf>,
    license:       PathBuf,
}

impl Source {
    fn read(configuration: &ShowcaseConfiguration) -> Result<Self> {
        configuration.accept_only("MkDocs", SETTINGS)?;
        let paths = configuration
            .texts("materializedPath")?
            .into_iter()
            .map(PathBuf::from)
            .collect::<Vec<_>>();
        ensure!(
            !paths.is_empty(),
            "MkDocs showcase {} requires ga:materializedPath",
            configuration.id()
        );
        Ok(Self {
            repository: configuration.text("gitRepository")?,
            commit: configuration.text("gitCommit")?,
            configuration: configuration.text("mkdocsConfiguration")?.into(),
            paths,
            license: configuration.text("licensePath")?.into(),
        })
    }
}

/// Collect a pinned public documentation example without running MkDocs or
/// Python.
pub async fn build(
    configuration: &Path,
    cache: &Path,
) -> Result<(Dataset, Vec<ResolvedPlan>)> {
    configured(
        &ShowcaseConfiguration::read(configuration).await?,
        cache,
        &grapharch_core::network::Network::online(),
    )
    .await
}

pub async fn configured(
    configuration: &ShowcaseConfiguration,
    cache: &Path,
    network: &grapharch_core::network::Network,
) -> Result<(Dataset, Vec<ResolvedPlan>)> {
    let source = Source::read(configuration)?;
    ensure!(
        gix::hash::ObjectId::from_hex(source.commit.as_bytes()).is_ok(),
        "MkDocs showcase requires an immutable Git commit"
    );
    let source_id = NamedNode::new(
        git::documentation_source(&source.repository, &source.configuration)
            .await?,
    )?;
    let project = MkDocs::project_for_source(&source_id);
    let repository = Arc::new(
        git::remote_documentation(
            network,
            &source.repository,
            &source.commit,
            cache,
            project.as_str(),
        )
        .await?,
    );
    ensure!(
        repository.commit == source.commit,
        "resolved documentation commit differs from the selected revision"
    );
    let tree = tempfile::tempdir()?;
    repository
        .materialize_documentation(&source.paths, tree.path())
        .await?;
    let root = async_fs_io::canonicalize(tree.path()).await?;
    let config_path = root.join(&source.configuration);
    let importer = MkDocs::new(&root, &config_path, source_id).await?;
    let target = importer.target.clone();
    let license_blob = repository.blob(&source.license).await?;
    let configuration_blob = repository.blob(&source.configuration).await?;
    let license = TextAssetFile::new(
        project.as_str(),
        identity("upstream-license", &[project.as_str()]).as_str(),
        root.clone(),
        root.join(&source.license),
    )?
    .copied_from(license_blob.file());
    let extra_collectors: Vec<Arc<dyn Collector>> = vec![
        Arc::new(license),
        license_blob.provenance_collector(),
        configuration_blob.provenance_collector(),
    ];
    let publication = website::collect_with_configuration(
        &root,
        &config_path,
        project.as_str(),
        target.as_str(),
        4,
        &grapharch_collectors_image::default_http_image_factory,
        website::SourceConfiguration {
            max_prefixes: None,
            pdfs: grapharch_preview::Pdfs::Compiled,
            edition: &grapharch_core::pdf_name::Edition::Default,
            omitted: &[],
            gallery: Default::default(),
            hints: None,
            address: super::site_address::SiteAddress::Unneeded,
            collector: Arc::new(importer),
            data_root: crate::app::website::DataRoot::ContentRoot,
            mkdocs_metadata: true,
            repository: Some(repository),
            extra_collectors,
            network: network.clone(),
            forge: grapharch_collectors_repository::ForgeAccess::Never,
            families_checkout: None,
        },
    )
    .await?;
    Ok((publication.dataset, vec![publication.plan]))
}
