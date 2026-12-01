//! Observe one Rust file and its lexical module frames.
use super::*;
impl Scan<'_> {
    pub(super) async fn file(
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
            if item.kind == "implementation" {
                self.defer_implementation(&file, &frame.namespace, item)?;
                continue;
            }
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
                let root = self
                    .active_root
                    .as_ref()
                    .ok_or_else(|| {
                        anyhow::anyhow!("Rust import has no crate target")
                    })?
                    .clone();
                self.names.import(
                    root,
                    frame.namespace.clone(),
                    item.name.clone(),
                    item.signature.clone(),
                )?;
                self.import(&frame.module, &declared, &item).await?;
                continue;
            }
            let root = self
                .active_root
                .as_ref()
                .ok_or_else(|| {
                    anyhow::anyhow!("Rust declaration has no crate target")
                })?
                .clone();
            self.names.symbol(
                root,
                namespace.clone(),
                item.kind.into(),
                declared.as_str().into(),
            )?;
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
            self.members(
                &declared,
                &file,
                &namespace,
                &item,
                &frame.namespace,
            )
            .await?;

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
}
