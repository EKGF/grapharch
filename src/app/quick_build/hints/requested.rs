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
    grapharch_core::{
        dataset::{CONTROL, Dataset},
        namespace::term,
        source_file::SourceRoot,
    },
    oxrdf::{NamedNode, Term, vocab::rdf},
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
    },
};

/// The vocabulary that describes repositories.
const ARTGOV: &str = "https://ekgf.org/ontology/artifact-governance#";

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
            if overlays.is_empty() {
                Self::check_undeclared(&inspection, &own.files).await?;
            } else {
                Self::check_overlays(&inspection, &own.files).await?;
            }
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

    /// Definitions without a project or an overlay configure nothing, which
    /// is a mistake, unless they describe a repository, such as the family
    /// that it belongs to.
    async fn check_undeclared(
        inspection: &Inspection,
        files: &[HintFile],
    ) -> Result<()> {
        let describing = Self::describing(inspection).await?;
        // bounded: `files`.
        let others: Vec<&str> = files
            .iter()
            .map(|file| file.file.name())
            .filter(|file| !describing.contains(*file))
            .collect();
        if others.is_empty() {
            return Ok(());
        }
        bail!(
            "{} declares no ga:Project and no ga:SiteOverlay. To add a theme, \
             a site registry, exclusions or footer groups to the \
             zero-configuration website, declare them on one `a \
             ga:SiteOverlay` resource; a complete publication declares a \
             ga:Project with a ga:target",
            others.join(", ")
        )
    }

    /// The names of the files that describe a repository by its address.
    ///
    /// Any repository counts, not only the one that is built: a fork or a
    /// source archive carries the file of the original. Only the repository
    /// that the file names gets what it states.
    async fn describing(inspection: &Inspection) -> Result<BTreeSet<String>> {
        let mut files = BTreeSet::new(); // bounded: the own files.
        let mut rows = inspection
            .view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?file WHERE {{ {} GRAPH <{CONTROL}> {{ {} \
                 ?_attempt0 {} ?file }} FILTER(isIRI(?node) && \
                 REGEX(STR(?node), \"^https?://\", \"i\") && (?property IN \
                 (<{ARTGOV}inFamily>, <{ARTGOV}inModule>, {}, {}) || \
                 (?property = {} && ?value = <{ARTGOV}Repository>))) }}",
                inspection.view.pattern("?node ?property ?value", 0),
                Dataset::logical_attempt(0),
                term("source"),
                term("familiesRepository"),
                term("memberRepository"),
                rdf::TYPE
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            if let Term::Literal(file) = &row["file"] &&
                inspection.places.contains_key(file.value())
            {
                files.insert(file.value().to_owned());
            }
        }
        Ok(files)
    }

    /// An overlay refines the website, and does not define one.
    async fn check_overlays(
        inspection: &Inspection,
        files: &[HintFile],
    ) -> Result<()> {
        let path = files
            .iter()
            .map(|file| file.file.name())
            .collect::<Vec<_>>()
            .join(", ");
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
