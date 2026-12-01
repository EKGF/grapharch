//! Static Cargo package sources as a separate contribution, with no project
//! build, dependency installation, or macro execution.
mod files;
mod members;
mod syntax;

use {
    super::{
        RepositoryFacts,
        RepositoryRecord,
        git_facts::CommitSha,
        package::{CodePackage, Ecosystem, RustTarget},
    },
    crate::publication::{
        RDF_TYPE,
        collect::{Collector, SourceIdentity, page::source_path},
        dataset::identity,
        term,
        writer::ContributionStream,
    },
    anyhow::{Result, ensure},
    async_trait::async_trait,
    files::{GitEvidence, ModulePaths},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::path::{Path, PathBuf},
    syntax::{ItemFact, ModuleContent},
};

const PROCESSOR: &str = "urn:grapharch:rust-source";
const MAX_FILES: usize = 4096;
const MAX_ITEMS: usize = 64_000;
const MAX_DEPTH: usize = 48;

pub(crate) struct RustSource {
    project:  NamedNode,
    root:     PathBuf,
    source:   String,
    commit:   Option<CommitSha>,
    packages: Vec<CodePackage>, // bounded by Cargo workspace discovery.
}

impl RustSource {
    pub(crate) fn new(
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
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let root = tokio::fs::canonicalize(&self.root).await?;
        let mut scan = Scan {
            git: GitEvidence::open(&root, self.commit.clone()).await?,
            root,
            project: &self.project,
            stream,
            hash: Sha256::new(),
            files: 0,
            items: 0,
        };
        let software = RepositoryRecord::software(&self.project);
        for package in &self.packages {
            let id = RepositoryRecord::package(&software, package);
            let directory = scan.root.join(
                Path::new(&package.manifest)
                    .parent()
                    .unwrap_or(Path::new("")),
            );
            for target in &package.rust_targets {
                scan.target(&id, &directory, target).await?;
            }
        }
        Ok(format!(
            "rust-source-v1:{}",
            hex::encode(scan.hash.finalize())
        ))
    }
}

struct Scan<'a> {
    root:    PathBuf,
    project: &'a NamedNode,
    git:     Option<GitEvidence>,
    stream:  &'a mut ContributionStream,
    hash:    Sha256,
    files:   usize,
    items:   usize,
}

struct ModuleFile {
    file:          PathBuf,
    module:        NamedNode,
    namespace:     String,
    root:          bool,
    path_override: bool,
    lineage:       Vec<PathBuf>, // bounded by MAX_DEPTH.
}

struct Frame {
    module:    NamedNode,
    namespace: String,
    paths:     ModulePaths,
    items:     std::vec::IntoIter<ItemFact>,
}

impl Scan<'_> {
    async fn target(
        &mut self,
        package: &NamedNode,
        directory: &Path,
        target: &RustTarget,
    ) -> Result<()> {
        let mut source = None;
        for path in &target.paths {
            if let Some(file) =
                files::candidate(&self.root, directory.join(path)).await?
            {
                ensure!(
                    source.is_none(),
                    "Cargo target {} has multiple source files",
                    target.name
                );
                source = Some(file);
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
        self.put(package, "rustModule", module.clone()).await?;
        self.put_type(&module, "RustModule").await?;
        self.put(&module, "rustQualifiedName", text(&target.name))
            .await?;
        self.put(&module, "rustKind", text(target.kind)).await?;
        self.put(&module, "sourceLine", Literal::from(1u32)).await?;
        let mut pending = vec![ModuleFile {
            file,
            module,
            namespace: target.name.clone(),
            root: true,
            path_override: false,
            lineage: Vec::new(),
        }]; // bounded by MAX_ITEMS and the module depth limit.
        while let Some(file) = pending.pop() {
            self.file(file, &mut pending).await?;
        }
        Ok(())
    }

    async fn file(
        &mut self,
        mut input: ModuleFile,
        pending: &mut Vec<ModuleFile>,
    ) -> Result<()> {
        ensure!(
            self.files < MAX_FILES,
            "Rust source exceeds {MAX_FILES} file observations"
        );
        self.files += 1;
        ensure!(
            input.lineage.len() < MAX_DEPTH,
            "Rust source exceeds module depth {MAX_DEPTH}"
        );
        ensure!(
            !input.lineage.contains(&input.file),
            "Rust module source cycle through {}",
            input.file.display()
        );
        input.lineage.push(input.file.clone());

        let paths =
            ModulePaths::file(&input.file, input.root || input.path_override)?;
        let relative = source_path(&self.root, &input.file)?;
        let observed =
            files::observe(&input.file, &relative, self.git.clone()).await?;
        self.hash.update(relative.as_bytes());
        self.hash.update(observed.digest.as_bytes());
        self.hash.update(input.module.as_str().as_bytes());
        let file = identity("rust-source-file", &[
            self.project.as_str(),
            &relative,
            &observed.digest,
        ]);
        let syntax = observed.syntax;

        self.put_type(&file, "RustSourceFile").await?;
        self.put(&file, "sourcePath", text(&relative)).await?;
        self.put(&file, "contentDigest", text(&observed.digest))
            .await?;
        if let Some(commit) = observed.commit {
            self.hash.update(commit.as_str().as_bytes());
            self.put(&file, "rustSourceCommit", text(commit.as_str()))
                .await?;
        }
        self.put(&input.module, "rustModuleBody", file.clone())
            .await?;
        if input.root {
            self.put(&input.module, "rustSourceFile", file.clone())
                .await?;
        }
        if !syntax.doc.is_empty() {
            self.put(&file, "rustDocComment", text(syntax.doc)).await?;
        }

        let mut frames = vec![Frame {
            module: input.module,
            namespace: input.namespace,
            paths,
            items: syntax.items.into_iter(),
        }]; // bounded by syntax's inline module depth.
        while let Some(frame) = frames.last_mut() {
            let Some(mut item) = frame.items.next() else {
                frames.pop();
                continue;
            };
            ensure!(
                self.items < MAX_ITEMS,
                "Rust source exceeds {MAX_ITEMS} item observations"
            );
            self.items += 1;
            let namespace = format!("{}::{}", frame.namespace, item.name);
            let declared = identity("rust-declaration", &[
                frame.module.as_str(),
                &namespace,
                item.kind,
                file.as_str(),
                &item.line.to_string(),
                &item.column.to_string(),
            ]);
            if item.kind == "import" {
                self.import(&frame.module, &declared, &item).await?;
                continue;
            }
            let module = item.module.take();
            self.item(
                &frame.module,
                &declared,
                &file,
                &namespace,
                &item,
                module.is_some(),
            )
            .await?;
            self.members(&declared, &file, &namespace, &item).await?;

            match module {
                None => {},
                Some(ModuleContent::Inline { path, items }) => {
                    let paths = frame.paths.inline(&item.name, path.as_deref());
                    frames.push(Frame {
                        module: declared,
                        namespace,
                        paths,
                        items: items.into_iter(),
                    });
                },
                Some(ModuleContent::External(path)) => {
                    if let Some(file) = frame
                        .paths
                        .external(&self.root, &item.name, path.as_deref())
                        .await?
                    {
                        ensure!(
                            self.files + pending.len() < MAX_FILES,
                            "Rust source exceeds {MAX_FILES} file observations"
                        );
                        pending.push(ModuleFile {
                            file,
                            module: declared,
                            namespace,
                            root: false,
                            path_override: path.is_some(),
                            lineage: input.lineage.clone(),
                        });
                    } else {
                        self.put(
                            &declared,
                            "rustModuleStatus",
                            text("source unavailable"),
                        )
                        .await?;
                    }
                },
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
            self.put(declared, "rustDocComment", text(&item.doc))
                .await?;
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
