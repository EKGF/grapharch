//! Rust files that no Cargo package holds, such as a script beside a README.
use {
    super::*,
    crate::manifest::Manifests,
    grapharch_core::source_walk::LooseCode,
    std::collections::HashMap,
};

/// The Rust files of a project that no Cargo package holds. Each is
/// documented as a crate of its own, with the modules it declares, unless
/// [`LooseCode`] leaves it out.
pub struct LooseRustFiles {
    project:  NamedNode,
    root:     PathBuf,
    source:   String,
    /// Relative to `root`, those that can declare the others first.
    files:    Vec<String>, // bounded: the discovery source budget.
    left_out: usize,
}

impl LooseRustFiles {
    /// Those among the discovered `files` beneath `root`.
    pub async fn among(
        project: &NamedNode,
        root: &Path,
        files: &[PathBuf],
        rule: &LooseCode,
    ) -> Result<Self> {
        let mut packages = HashMap::new(); // bounded: the directories of `files`.
        let mut loose = Vec::new(); // bounded: `files`.
        let mut left_out = 0;
        for file in files {
            if file.extension().is_some_and(|extension| extension == "rs") &&
                !Self::in_package(root, file, &mut packages).await
            {
                let relative = source_path(root, file)?;
                if rule.shows(Path::new(&relative)) {
                    loose.push(relative);
                } else {
                    left_out += 1;
                }
            }
        }
        loose.sort_by_cached_key(|file| {
            let name = file.rsplit('/').next();
            (
                !matches!(name, Some("main.rs" | "lib.rs")),
                file.matches('/').count(),
                file.clone(),
            )
        });
        Ok(Self {
            project: project.clone(),
            root: root.to_owned(),
            source: format!("{}#loose-rust-files", project.as_str()),
            files: loose,
            left_out,
        })
    }

    /// Whether none of them has a page.
    pub fn is_empty(&self) -> bool { self.files.is_empty() }

    /// How many of them have no page.
    pub fn left_out(&self) -> usize { self.left_out }

    /// Whether a directory from that of `file` up to `root` is a Cargo
    /// package. `packages` keeps what each directory is.
    async fn in_package(
        root: &Path,
        file: &Path,
        packages: &mut HashMap<PathBuf, bool>,
    ) -> bool {
        for directory in file
            .ancestors()
            .skip(1)
            .take_while(|directory| directory.starts_with(root))
        {
            let package = match packages.get(directory) {
                Some(package) => *package,
                None => {
                    // A manifest that cannot be read is still that of a
                    // package; one of a workspace alone is not.
                    let package = Manifests::read_one(directory, "Cargo.toml")
                        .await
                        .map_or(true, |package| package.is_some());
                    packages.insert(directory.to_owned(), package);
                    package
                },
            };
            if package {
                return true
            }
        }
        false
    }
}

#[async_trait]
impl Collector for LooseRustFiles {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: PROCESSOR,
            source:    &self.source,
            describes: Described::Project,
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let mut scan = Scan::open(
            &self.root,
            &self.project,
            &self.source,
            None,
            stream,
        )
        .await?;
        for file in &self.files {
            // Another file declares it as a module.
            if scan.seen.contains(file) {
                continue
            }
            let name = Path::new(file)
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            let target = RustTarget {
                declared: name.clone(),
                name,
                kind: "module",
                paths: vec![file.clone()],
            };
            let root = scan.root.clone();
            scan.target(&self.project, &root, &target, &BTreeMap::new())
                .await?;
        }
        scan.finish().await
    }
}
