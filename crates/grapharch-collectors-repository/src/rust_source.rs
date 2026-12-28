//! Static Cargo package sources as a separate contribution, with no project
//! build, dependency installation, or macro execution.
mod files;
mod implementations;
mod left_out;
mod loose;
mod members;
mod scan_file;
mod syntax;
mod undocumented;

pub use loose::LooseRustFiles;
use {
    super::{RepositoryFacts, RepositoryRecord, git_facts::CommitSha},
    anyhow::Result,
    async_trait::async_trait,
    files::{GitEvidence, ModulePaths},
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        namespace::{RDF_TYPE, term},
        page::source_path,
        repository::package::{CodePackage, Ecosystem, RustTarget},
        rustdoc::scope::Symbols,
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
    },
    syntax::{ItemFact, ModuleContent},
    url::Url,
};

const PROCESSOR: &str = "urn:grapharch:rust-source";
const MAX_FILES: usize = 65_536;
/// Below the names one repository may have, so that the index of names has
/// room for every item collected.
const MAX_ITEMS: usize = Symbols::ENTRIES - MAX_FILES;
const MAX_DEPTH: usize = 48;

pub struct RustSource {
    project:  NamedNode,
    root:     PathBuf,
    source:   String,
    commit:   Option<CommitSha>,
    packages: Vec<CodePackage>, // bounded by Cargo workspace discovery.
}

impl RustSource {
    pub fn new(
        project: NamedNode,
        root: &Path,
        source: String,
        facts: &RepositoryFacts,
    ) -> Option<Self> {
        if facts.git.as_ref().is_some_and(|git| git.root != root) {
            return None;
        }
        let packages: Vec<_> = facts
            .manifests
            .packages()
            .iter()
            .filter(|package| package.ecosystem == Ecosystem::Cargo)
            .cloned()
            .collect(); // bounded by Cargo workspace discovery.
        (!packages.is_empty()).then(|| {
            Self {
                project,
                root: root.to_owned(),
                source,
                packages,
                commit: facts.git.as_ref().map(|git| git.head.clone()),
            }
        })
    }
}

#[async_trait]
impl Collector for RustSource {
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
            self.commit.clone(),
            stream,
        )
        .await?;
        let software = RepositoryRecord::software(&self.project);
        for package in &self.packages {
            let id = RepositoryRecord::package(&software, package);
            let directory = scan.root.join(
                Path::new(&package.manifest)
                    .parent()
                    .unwrap_or(Path::new("")),
            );
            for target in &package.rust_targets {
                scan.target(
                    &id,
                    &directory,
                    target,
                    &package.rust_dependencies,
                )
                .await?;
            }
        }
        scan.finish().await
    }
}

struct Scan<'a> {
    source:          &'a str,
    root:            PathBuf,
    project:         &'a NamedNode,
    git:             Option<GitEvidence>,
    stream:          &'a mut ContributionStream,
    hash:            Sha256,
    files:           usize,
    items:           usize,
    /// The files read, relative to the root.
    seen:            BTreeSet<String>, // bounded: MAX_FILES.
    /// Whether a limit was reached, which is reported once.
    full:            bool,
    names:           Symbols,
    implementations: Vec<implementations::Pending>, /* bounded by MAX_ITEMS
                                                     * and the shared
                                                     * metadata budget. */
    /// Names without documentation, until every type is known.
    undocumented:    Vec<undocumented::Pending>, /* bounded by the names
                                                  * admitted. */
    unlisted:        usize,
    /// The names that source comments link to.
    linked:          BTreeSet<undocumented::LinkedName>, /* bounded: Symbols::UNDOCUMENTED. */
    /// The crates of which not every name is kept.
    incomplete:      BTreeSet<String>, // bounded: crate roots.
    active_root:     Option<String>,
}

struct ModuleFile {
    file:          PathBuf,
    module:        NamedNode,
    namespace:     String,
    root:          bool,
    /// Whether only the tests of the crate have the module.
    test:          bool,
    path_override: bool,
    lineage:       Vec<PathBuf>, // bounded by MAX_DEPTH.
}

struct Frame {
    test:      bool,
    module:    NamedNode,
    namespace: String,
    paths:     ModulePaths,
    items:     std::vec::IntoIter<ItemFact>,
}

impl<'a> Scan<'a> {
    async fn open(
        root: &Path,
        project: &'a NamedNode,
        source: &'a str,
        commit: Option<CommitSha>,
        stream: &'a mut ContributionStream,
    ) -> Result<Self> {
        let root = async_fs_io::canonicalize(root).await?;
        Ok(Self {
            git: GitEvidence::open(&root, commit).await?,
            root,
            project,
            source,
            stream,
            hash: Sha256::new(),
            files: 0,
            items: 0,
            seen: BTreeSet::new(),
            full: false,
            names: Default::default(),
            implementations: Vec::new(),
            undocumented: Vec::new(),
            unlisted: 0,
            linked: BTreeSet::new(),
            incomplete: BTreeSet::new(),
            active_root: None,
        })
    }

    /// Write what needs every crate to be known, and return the revision.
    async fn finish(mut self) -> Result<String> {
        self.implementations().await?;
        self.undocumented().await?;
        Ok(format!(
            "rust-source-v2:{}",
            hex::encode(self.hash.finalize())
        ))
    }
}

impl Scan<'_> {
    async fn target(
        &mut self,
        package: &NamedNode,
        directory: &Path,
        target: &RustTarget,
        dependencies: &BTreeMap<String, Option<Url>>,
    ) -> Result<()> {
        if self.full {
            return Ok(())
        }
        let mut source = None;
        for path in &target.paths {
            let path = directory.join(path);
            let name = path.display().to_string();
            match files::candidate(&self.root, path).await {
                Ok(Some(_)) if source.is_some() => {
                    self.left_out(
                        package,
                        &name,
                        &anyhow::anyhow!(
                            "Cargo target {} has multiple source files, of \
                             which the first is documented",
                            target.name
                        ),
                    )
                    .await?;
                },
                Ok(found) => source = source.or(found),
                Err(error) => {
                    self.left_out(package, &name, &error).await?;
                },
            }
        }
        let Some(file) = source else { return Ok(()) };
        let path = source_path(&self.root, &file)?;
        let module = identity("rust-target", &[
            package.as_str(),
            target.kind,
            &target.name,
            &path,
        ]);
        self.names.root(
            module.to_string(),
            target.name.clone(),
            target.kind.into(),
        )?;
        self.names.symbol(
            module.to_string(),
            target.name.clone(),
            target.kind.into(),
            module.as_str().into(),
        )?;
        self.active_root = Some(module.to_string());
        self.put(package, "rustModule", module.clone()).await?;
        self.put_type(&module, "RustModule").await?;
        self.put(&module, "rustQualifiedName", text(&target.name))
            .await?;
        self.put(&module, "rustKind", text(target.kind)).await?;
        for (name, documentation) in dependencies {
            self.put(&module, "rustDependency", text(name)).await?;
            if let Some(url) = documentation {
                let documented = identity("rust-documented-dependency", &[
                    module.as_str(),
                    name,
                ]);
                self.put_type(&documented, "RustDependency").await?;
                self.put(
                    &module,
                    "rustDocumentedDependency",
                    documented.clone(),
                )
                .await?;
                self.put(&documented, "rustDependencyName", text(name))
                    .await?;
                self.put(
                    &documented,
                    "rustDependencyDocumentation",
                    NamedNode::new(url.as_str())?,
                )
                .await?;
            }
        }
        self.put(&module, "sourceLine", Literal::from(1u32)).await?;
        let mut pending = vec![ModuleFile {
            file,
            module,
            namespace: target.name.clone(),
            root: true,
            test: false,
            path_override: false,
            lineage: Vec::new(),
        }]; // bounded by MAX_ITEMS and the module depth limit.
        while let Some(file) = pending.pop() {
            self.file(file, &mut pending).await?;
            if self.full {
                break
            }
        }
        Ok(())
    }

    async fn item(
        &mut self,
        owner: &NamedNode,
        declared: &NamedNode,
        file: &NamedNode,
        namespace: &str,
        item: &ItemFact,
        module: bool,
    ) -> Result<()> {
        let (relation, class) = if module {
            ("rustModule", "RustModule")
        } else {
            ("rustDeclaration", "RustDeclaration")
        };
        self.put(owner, relation, declared.clone()).await?;
        self.put_type(declared, class).await?;
        self.put(declared, "rustSourceFile", file.clone()).await?;
        self.put(declared, "sourceLine", Literal::from(item.line))
            .await?;
        self.put(
            declared,
            "sourceColumn",
            Literal::from(item.column),
        )
        .await?;
        self.put(declared, "rustQualifiedName", text(namespace))
            .await?;
        self.put(declared, "rustKind", text(item.kind)).await?;
        self.put(declared, "rustVisibility", text(&item.visibility))
            .await?;
        self.put(declared, "rustSignature", text(&item.signature))
            .await?;
        if !item.doc.is_empty() {
            self.link(&item.doc);
            self.put(declared, "rustDocComment", text(&item.doc))
                .await?;
        }
        if let Some(path) = &item.alias_of {
            self.put(declared, "rustAliasOf", text(path)).await?;
        }
        for condition in &item.conditions {
            self.put(declared, "rustCondition", text(condition)).await?;
        }
        Ok(())
    }

    async fn put(
        &mut self,
        subject: &NamedNode,
        predicate: &str,
        object: impl Into<Term>,
    ) -> Result<()> {
        self.stream
            .write(Quad::new(
                subject.clone(),
                term(predicate),
                object,
                GraphName::DefaultGraph,
            ))
            .await
    }

    async fn put_type(
        &mut self,
        subject: &NamedNode,
        class: &str,
    ) -> Result<()> {
        self.stream
            .write(Quad::new(
                subject.clone(),
                NamedNode::new_unchecked(RDF_TYPE),
                term(class),
                GraphName::DefaultGraph,
            ))
            .await
    }
}

fn text(value: impl Into<String>) -> Literal {
    Literal::new_simple_literal(value)
}
