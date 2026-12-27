//! What the project's own definitions ask a build for.
use {
    super::{
        super::imported::ImportedSite,
        files::{HintFile, HintFiles},
        inspection::Inspection,
        reader::SiteHints,
        statement::HintNode,
    },
    anyhow::{Result, bail},
    grapharch_core::source_file::SourceRoot,
    oxrdf::NamedNode,
    std::path::{Path, PathBuf},
};

/// What the project's own definitions ask for.
pub(in crate::app::quick_build) enum Requested {
    /// The targets that a `ga:Project` of these files declares.
    // bounded: the definitions files of one repository.
    Targets(Vec<PathBuf>),
    /// The website inferred from the sources, refined by hints.
    Website(Box<SiteHints>),
}

impl Requested {
    /// What the definitions of `source` ask for. `output` is where the build
    /// writes, which holds no hints.
    pub(in crate::app::quick_build) async fn read(
        source: &Path,
        output: PathBuf,
        imported: Option<ImportedSite>,
    ) -> Result<Self> {
        if !async_fs_io::metadata(source).await?.is_dir() {
            return Ok(Self::Website(Box::default()));
        }
        let names = SourceRoot::enclosing(source).await?;
        let own = HintFiles::own(source, &names).await?;
        let inspection = Inspection::of(&own.files).await?;
        let mut targets = Vec::new(); // bounded: the own files.
        let projects =
            HintNode::declared(&inspection.view, "Project", &inspection.places)
                .await?;
        for (file, project) in &projects {
            let declares = inspection
                .view
                .objects(project, "target")
                .await?
                .next()
                .await?
                .is_some();
            if declares && !targets.contains(file) {
                targets.push(file.clone());
            }
        }
        Self::check_projects(&projects, &targets)?;
        let overlays = HintNode::declared(
            &inspection.view,
            "SiteOverlay",
            &inspection.places,
        )
        .await?;
        if let Some(file) = targets.first() {
            if let Some((overlay, _)) = overlays.first() {
                bail!(
                    "{file} declares a ga:Project with targets and {overlay} \
                     a ga:SiteOverlay. Those targets replace the \
                     zero-configuration website, so move the theme, registry \
                     and exclusions of the overlay to the project and its \
                     profile, or remove the targets to refine the generated \
                     website"
                )
            }
            let (first, others): (Vec<_>, Vec<_>) =
                own.files.iter().partition(|own| own.file.name() == file);
            return Ok(Self::Targets(
                first
                    .into_iter()
                    .chain(others)
                    .map(|own| own.file.path().to_owned())
                    .collect(),
            ));
        }
        if projects.is_empty() && !own.files.is_empty() {
            Self::check_overlays(&inspection, &own.files, overlays.is_empty())
                .await?;
        }
        SiteHints::read(source, &names, own, inspection, output, imported)
            .await
            .map(Box::new)
            .map(Self::Website)
    }

    /// The project's own definitions describe one website. Nothing decides
    /// between two, and choosing neither would publish something else than
    /// was asked for.
    fn check_projects(
        projects: &[(String, NamedNode)],
        targeted: &[String],
    ) -> Result<()> {
        // bounded: `projects`.
        let others: Vec<&(String, NamedNode)> = projects
            .iter()
            .filter(|(file, _)| !targeted.contains(file))
            .collect();
        let several = others
            .iter()
            .any(|(_, project)| Some(project) != others.first().map(|f| &f.1));
        if several || (!targeted.is_empty() && !others.is_empty()) {
            // bounded: `projects`.
            let mut files: Vec<&str> =
                projects.iter().map(|(file, _)| file.as_str()).collect();
            files.dedup();
            bail!(
                "{} declare several ga:Project resources, and nothing says \
                 which one this build publishes; keep one, or give them the \
                 same IRI",
                files.join(" and ")
            )
        }
        Ok(())
    }

    /// Whether the conventional places of `source` state something.
    pub(in crate::app::quick_build) async fn is_stated(
        source: &Path,
    ) -> Result<bool> {
        let names = SourceRoot::enclosing(source).await?;
        let own = HintFiles::own(source, &names).await?;
        Ok(!own.files.is_empty() || !own.issues.is_empty())
    }

    /// Definitions without a project configure an overlay, or nothing.
    async fn check_overlays(
        inspection: &Inspection,
        files: &[HintFile],
        none: bool,
    ) -> Result<()> {
        let path = files
            .iter()
            .map(|file| file.file.name())
            .collect::<Vec<_>>()
            .join(", ");
        if none {
            bail!(
                "{path} declares no ga:Project and no ga:SiteOverlay. To add \
                 a theme, a site registry, exclusions or footer groups to the \
                 zero-configuration website, declare them on one `a \
                 ga:SiteOverlay` resource; a complete publication declares a \
                 ga:Project with a ga:target"
            )
        }
        for kind in ["Scope", "Target"] {
            if !HintNode::declared(&inspection.view, kind, &inspection.places)
                .await?
                .is_empty()
            {
                bail!(
                    "{path} declares a ga:{kind} beside its ga:SiteOverlay. \
                     An overlay keeps the zero-configuration scope, target \
                     and generated header, sidebar and footer; a scope or \
                     target is needed only by a ga:Project that replaces them"
                )
            }
        }
        Ok(())
    }
}
