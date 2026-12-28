//! Observe one Rust file and its lexical module frames.
use super::*;
impl Scan<'_> {
    pub(super) async fn file(
        &mut self,
        mut input: ModuleFile,
        pending: &mut Vec<ModuleFile>,
    ) -> Result<()> {
        let relative = source_path(&self.root, &input.file)?;
        if self.files == MAX_FILES {
            return self.stop(&relative, format!("{MAX_FILES} files")).await
        }
        self.files += 1;
        self.seen.insert(relative.clone());
        let nesting = if input.lineage.len() >= MAX_DEPTH {
            Err(anyhow::anyhow!(
                "its module is nested more than {MAX_DEPTH} files deep"
            ))
        } else if input.lineage.contains(&input.file) {
            Err(anyhow::anyhow!("its modules include one another"))
        } else {
            Ok(())
        };
        input.lineage.push(input.file.clone());

        let paths =
            ModulePaths::file(&input.file, input.root || input.path_override)?;
        let observed = match nesting {
            Ok(()) => {
                files::observe(&input.file, &relative, self.git.clone()).await
            },
            Err(error) => Err(error),
        };
        let observed = match observed {
            Ok(observed) => observed,
            Err(error) => {
                self.left_out(&input.module, &relative, &error).await?;
                return self
                    .put(
                        &input.module,
                        "rustModuleStatus",
                        text("source unavailable"),
                    )
                    .await;
            },
        };
        self.hash.update(relative.as_bytes());
        self.hash.update(observed.digest.as_bytes());
        self.hash.update(input.module.as_str().as_bytes());
        let identified = self.stream.file(&input.file.clone().into()).await?;
        let file = NamedNode::from(identified.iri);
        let syntax = observed.syntax;

        self.put_type(&file, "SourceFile").await?;
        self.put_type(&file, "RustSourceFile").await?;
        self.put(&file, "filePath", text(identified.path)).await?;
        self.put(&file, "sourcePath", text(&relative)).await?;
        let version =
            identity("file-version", &[file.as_str(), &observed.digest]);
        self.put(&file, "fileVersion", version.clone()).await?;
        self.put_type(&version, "SourceFileVersion").await?;
        self.put(&version, "contentDigest", text(&observed.digest))
            .await?;
        if let Some(commit) = observed.commit {
            self.hash.update(commit.as_str().as_bytes());
            self.put(
                &version,
                "rustSourceCommit",
                text(commit.as_str()),
            )
            .await?;
        }
        self.put(&input.module, "rustModuleBody", file.clone())
            .await?;
        if input.root {
            self.put(&input.module, "rustSourceFile", file.clone())
                .await?;
        }
        if !syntax.doc.is_empty() {
            self.link(&syntax.doc);
            self.put(&file, "rustDocComment", text(syntax.doc)).await?;
        }

        for include in &syntax.includes {
            let path = input.file.with_file_name("").join(include);
            // The compiler rejects a file that cannot be read.
            if let Ok(Some(path)) = files::candidate(&self.root, path).await {
                let path = source_path(&self.root, &path)?;
                self.put(&file, "rustDocInclude", text(path)).await?;
            }
        }

        if !input.test {
            self.defer_undocumented(
                &input.module,
                &input.namespace,
                syntax.undocumented,
            )
            .await?;
        }
        let mut frames = vec![Frame {
            test: input.test,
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
            if !self.admits(&relative, &item).await? {
                return Ok(())
            }
            if item.kind == "implementation" {
                self.defer_implementation(
                    &file,
                    &relative,
                    &frame.namespace,
                    item,
                )?;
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
            if let Some(path) = &item.alias_of {
                self.names.alias(&root, &namespace, path)?;
            }
            self.names.symbol(
                root.clone(),
                namespace.clone(),
                item.kind.into(),
                declared.as_str().into(),
            )?;
            let module = item.module.take();
            let test = frame.test || item.is_test();
            self.item(
                &frame.module,
                &declared,
                &file,
                &namespace,
                &item,
                module.is_some(),
            )
            .await?;
            if module.is_some() && item.doc_outside {
                self.put(&declared, "rustDocScope", text(&frame.namespace))
                    .await?;
            }
            self.members(
                &root,
                &declared,
                &file,
                &namespace,
                &item,
                &frame.namespace,
            )
            .await?;

            match module {
                None => {},
                Some(ModuleContent::Inline { path, items, undocumented }) => {
                    let paths = frame.paths.inline(&item.name, path.as_deref());
                    if !test {
                        self.defer_undocumented(
                            &declared,
                            &namespace,
                            undocumented,
                        )
                        .await?;
                    }
                    frames.push(Frame {
                        test,
                        module: declared,
                        namespace,
                        paths,
                        items: items.into_iter(),
                    });
                },
                Some(ModuleContent::External(path)) => {
                    let found = frame
                        .paths
                        .external(&self.root, &item.name, path.as_deref())
                        .await;
                    match found {
                        Ok(Some(file)) => {
                            pending.push(ModuleFile {
                                file,
                                module: declared,
                                namespace,
                                root: false,
                                test,
                                path_override: path.is_some(),
                                lineage: input.lineage.clone(),
                            });
                            continue
                        },
                        Ok(None) => {},
                        Err(error) => {
                            self.left_out(
                                &declared,
                                &format!(
                                    "{relative}: the source of module {}",
                                    item.name
                                ),
                                &error,
                            )
                            .await?;
                        },
                    }
                    self.put(
                        &declared,
                        "rustModuleStatus",
                        text("source unavailable"),
                    )
                    .await?;
                },
            }
        }
        Ok(())
    }
}
