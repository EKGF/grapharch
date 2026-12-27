//! What is published beneath the address of a website and is not in it.
use {
    super::{
        super::{catalog::Catalog, site_base::SiteBases},
        version_folder::FolderName,
    },
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::publication_inventory::model::{Inventory, configured_job},
    grapharch_render_engine::model::Plan,
    oxrdf::{NamedNode, Term},
    url::Url,
};

/// Most folders that one project names with [`SeparateFolder::PROPERTY`].
const MAX_FOLDERS: usize = 64;
/// The addresses that a target states for itself and its other versions.
const TARGET_ADDRESSES: [&str; 5] = [
    "publicationUrl",
    "thisVersion",
    "latestVersion",
    "previousVersion",
    "editorDraft",
];

/// A folder that something else than the build publishes, as the project
/// states it: a path below the website's root, without a slash at its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SeparateFolder(String);

impl SeparateFolder {
    /// The property that names one.
    pub(super) const PROPERTY: &str = "publishedSeparately";

    pub(super) fn try_new(value: &str) -> Result<Self> {
        let path = value.strip_suffix('/').unwrap_or(value);
        ensure!(
            path.len() <= 2048 &&
                !path.contains(['\\', '?', '#', ':']) &&
                !path.chars().any(char::is_control) &&
                path.split('/').all(|name| !matches!(name, "" | "." | "..")),
            "{value:?} must be a folder beneath the address of the website, \
             such as \"gallery/\""
        );
        Ok(Self(path.to_owned()))
    }
}

/// The addresses beneath a website that its build does not publish. Each is a
/// path below the website's root, without a slash at the end.
#[derive(Debug, Default)]
pub(super) struct Beside {
    /// Folders that something else publishes.
    // bounded: the statements of the project and the versions of one
    // publication inventory.
    folders: Vec<String>,
    /// The targets that the website contains, and the addresses that targets
    /// state for themselves. The build may publish one itself, such as a
    /// specification that the website hosts.
    // bounded: the targets of the project, each with TARGET_ADDRESSES.
    targets: Vec<String>,
}

impl Beside {
    pub(super) async fn read(plan: &Plan, catalog: &Catalog) -> Result<Self> {
        let mut beside = Self::default();
        let mut rows = plan
            .source
            .objects(&plan.project, SeparateFolder::PROPERTY)
            .await?;
        while let Some(row) = rows.next().await? {
            let property = SeparateFolder::PROPERTY;
            let Term::Literal(value) = &row["value"] else {
                bail!("ga:{property} must be a text")
            };
            ensure!(
                beside.folders.len() < MAX_FOLDERS,
                "a project names at most {MAX_FOLDERS} folders with \
                 ga:{property}"
            );
            let folder = SeparateFolder::try_new(value.value())
                .with_context(|| format!("ga:{property}"))?;
            beside.folders.push(folder.0);
        }
        for nested in catalog.targets.nested() {
            Self::add_to(&mut beside.targets, nested);
        }
        beside.add_targets(plan, &catalog.bases).await?;
        beside.add_versions(plan, &catalog.bases).await?;
        if let Some(Term::Literal(path)) = plan
            .source
            .optional(&plan.target, "documentationGraphPath")
            .await?
        {
            beside.add(path.value());
        }
        Ok(beside)
    }

    /// Add `path`, unless it is the website itself.
    fn add(&mut self, path: &str) { Self::add_to(&mut self.folders, path); }

    fn add_to(paths: &mut Vec<String>, path: &str) {
        let path = path.trim_end_matches('/');
        if !path.is_empty() {
            paths.push(path.to_owned());
        }
    }

    /// The path of `url`, if it is an address of the website.
    fn path(bases: &SiteBases, url: &str) -> Option<String> {
        let url = Url::parse(url).ok()?;
        bases.locate(&url).map(|(_, path)| path.to_owned())
    }

    /// The addresses that the targets of the project state.
    async fn add_targets(
        &mut self,
        plan: &Plan,
        bases: &SiteBases,
    ) -> Result<()> {
        let mut targets = Vec::<NamedNode>::new(); // bounded: the project's targets.
        let mut rows = plan.source.objects(&plan.project, "target").await?;
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(target) = &row["value"] {
                targets.push(target.clone());
            }
        }
        for target in targets {
            for property in TARGET_ADDRESSES {
                if let Some(Term::NamedNode(url)) =
                    plan.source.optional(&target, property).await? &&
                    let Some(path) = Self::path(bases, url.as_str())
                {
                    Self::add_to(&mut self.targets, &path);
                }
            }
        }
        Ok(())
    }

    /// The versions that the project's publication inventory lists.
    async fn add_versions(
        &mut self,
        plan: &Plan,
        bases: &SiteBases,
    ) -> Result<()> {
        let Some(job) =
            configured_job(&plan.dataset, &plan.source, &plan.project).await?
        else {
            return Ok(());
        };
        let inventory =
            Inventory::read(&plan.dataset, &plan.source, &job.subject).await?;
        for version in inventory.versions {
            if let Some(path) = Self::path(bases, &version.url) {
                self.add(&path);
            }
            if let Some(route) = &version.route {
                self.add(route.trim_start_matches('/'));
            }
        }
        Ok(())
    }

    /// Whether `path` is in a folder that something else publishes.
    pub(super) fn states(&self, path: &str) -> bool {
        self.folders.iter().any(|folder| Self::holds(folder, path))
    }

    /// Whether `path` is `folder`, or in it.
    fn holds(folder: &str, path: &str) -> bool {
        path.strip_prefix(folder)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// Whether something else publishes `path`, of which `missing` is the
    /// first part that the build does not have.
    pub(super) fn has(&self, path: &str, missing: &str) -> bool {
        // What the build lacks within a target is a mistake, unless it lacks
        // the whole target.
        let target = |target: &String| {
            let missing = missing.trim_end_matches('/');
            Self::holds(target, path) &&
                (missing == target || !Self::holds(target, missing))
        };
        self.states(path) ||
            self.targets.iter().any(target) ||
            Self::is_version(path, missing)
    }

    /// Whether `path` is in the folder of a version from `missing` on.
    pub(super) fn is_version(path: &str, missing: &str) -> bool {
        let first = missing
            .trim_end_matches('/')
            .rfind('/')
            .map_or(0, |at| at + 1);
        path[first..]
            .split('/')
            .any(|name| FolderName::new(name).is_version())
    }
}

#[cfg(test)]
mod tests {
    use super::{Beside, SeparateFolder};

    #[test]
    fn a_separate_folder_is_beneath_the_website() {
        for value in ["gallery", "gallery/", "a/b/", "with space/"] {
            assert!(SeparateFolder::try_new(value).is_ok(), "{value}");
        }
        for value in [
            "",
            "/",
            "/gallery/",
            "a//b",
            "../a/",
            "a/../b",
            "./a",
            "a?b",
            "a#b",
            "a\\b",
            "https://a.example/",
        ] {
            assert!(SeparateFolder::try_new(value).is_err(), "{value}");
        }
    }

    #[test]
    fn stated_folders_and_versions_are_not_of_the_build() {
        let mut beside = Beside::default();
        beside.add("gallery/");
        beside.add("");
        for (path, missing) in [
            ("gallery", "gallery"),
            ("gallery/red/", "gallery/"),
            ("v1.2/quay/", "v1.2/"),
            ("spec/main/", "spec/main/"),
            ("archive/2.0/quay/", "archive/"),
        ] {
            assert!(beside.has(path, missing), "{path}");
        }
        for (path, missing) in [
            ("galleries/", "galleries/"),
            ("quay/", "quay/"),
            // The version itself is in the build.
            ("v1.2/quay/", "v1.2/quay/"),
        ] {
            assert!(!beside.has(path, missing), "{path}");
        }
    }

    #[test]
    fn a_target_of_the_build_has_all_its_pages() {
        let mut beside = Beside::default();
        Beside::add_to(&mut beside.targets, "spec/quay/");
        for (path, missing) in [
            ("spec/quay/", "spec/"),
            ("spec/quay/boats/", "spec/quay/"),
            ("spec/quay", "spec/quay"),
        ] {
            assert!(beside.has(path, missing), "{path}");
        }
        for (path, missing) in [
            ("spec/quay/boats/", "spec/quay/boats/"),
            ("spec/quays/", "spec/quays/"),
        ] {
            assert!(!beside.has(path, missing), "{path}");
        }
    }
}
