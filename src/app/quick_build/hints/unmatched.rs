//! The exclusions of an imported website that leave nothing out. Their paths
//! start in the source directory, and not in that of the tool's pages.
use {
    super::{
        super::{
            discover,
            imported::{ImportedSite, ImportedTool},
        },
        merge::Merged,
        rules::{ExclusionForm, Rule},
        statement::HintStatement,
    },
    anyhow::Result,
    grapharch_core::{
        site_issue::SiteIssue,
        source_discovery::{
            discovery::content_source,
            exclusions::{EntryKind, SourceExclusions},
        },
        source_walk::SourceWalk,
    },
    oxrdf::Term,
    std::path::{Path, PathBuf},
};

/// The files that an imported website uses when nothing is left out.
pub(super) struct UsedFiles {
    // bounded: the source budget.
    files: Vec<PathBuf>,
}

impl UsedFiles {
    /// Those in `source`, whose pages are in `pages`.
    pub(super) async fn of(
        source: &Path,
        site: &ImportedSite,
        pages: PathBuf,
        output: PathBuf,
    ) -> Result<Self> {
        let docusaurus = site.tool == ImportedTool::Docusaurus;
        let page = content_source(pages.clone());
        let files = SourceWalk::new(source, move |path| {
            discover::rdf(path) ||
                if docusaurus {
                    path.starts_with(&pages) &&
                        discover::docusaurus_source(path)
                } else {
                    grapharch_collectors_data::api::supported(path) ||
                        page(path)
                }
        })
        .skipping(output)
        .select()
        .await?
        .files;
        Ok(Self { files })
    }

    /// An issue for each of `exclusions` that matches none of the files.
    pub(super) async fn unmatched(
        &self,
        source: &Path,
        site: &ImportedSite,
        exclusions: &[HintStatement],
    ) -> Result<Vec<SiteIssue>> {
        let mut issues = Vec::new(); // bounded: `exclusions`.
        for statement in exclusions {
            let rule = Rule::of(&statement.property);
            let (Some(form), Term::Literal(value)) =
                (rule.exclusion(), &statement.value)
            else {
                continue;
            };
            let exclusion = match form {
                ExclusionForm::Path => {
                    SourceExclusions::of_path(source, value.value()).await?
                },
                ExclusionForm::Pattern => {
                    SourceExclusions::of_pattern(source, value.value())?
                },
            };
            if self
                .files
                .iter()
                .any(|path| exclusion.excludes(path, EntryKind::File))
            {
                continue;
            }
            issues.push(SiteIssue::UnusableHint {
                file:     statement.file.clone(),
                property: rule.name(),
                reason:   format!(
                    "it matches no file of this website: its paths start in \
                     the source directory, and {} (its value is {})",
                    site.content_rule(),
                    Merged::shown(&statement.value)
                ),
            });
        }
        Ok(issues)
    }
}
