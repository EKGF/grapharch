//! HTTP API observations from explicit specifications and static framework
//! declarations.
mod axum;
mod fastapi;
mod model;
mod openapi;
mod python_identity;
#[cfg(test)]
mod tests;
use {
    crate::publication::{
        collectors::support::source::FileInput,
        core::{
            Collector,
            SourceIdentity,
            dataset::identity,
            namespace::term,
            writer::ContributionStream,
        },
    },
    anyhow::{Context, Result},
    async_trait::async_trait,
    oxrdf::{Literal, NamedNode},
    sha2::{Digest, Sha256},
    std::path::{Path, PathBuf},
    tokio::io::AsyncReadExt,
};
pub(crate) fn supported(path: &Path) -> bool {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    matches!(extension, "rs" | "py") ||
        path.file_name().is_some_and(|name| {
            matches!(
                super::data_schema::SchemaLanguage::of(Path::new(name)),
                Some(super::data_schema::SchemaLanguage::OpenApi)
            )
        })
}
pub(crate) struct ApiFile {
    input:    FileInput,
    relative: String,
}
impl ApiFile {
    pub(crate) fn new(
        project: &NamedNode,
        root: &Path,
        path: &Path,
    ) -> Result<Self> {
        let relative = crate::publication::core::page::source_path(root, path)?;
        let collector = identity("api-collector", &[project.as_str()]);
        Ok(Self {
            input: FileInput::new(
                project.as_str(),
                collector.as_str(),
                PathBuf::from(path),
            )?,
            relative,
        })
    }
}
#[async_trait]
impl Collector for ApiFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> { self.input.identity() }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let file = async_fs_io::AsyncFile::open(&self.input.path).await?;
        let mut bytes = Vec::new(); // bounded: one MiB plus the overflow sentinel.
        file.take(1024 * 1024 + 1).read_to_end(&mut bytes).await?;
        anyhow::ensure!(
            bytes.len() <= 1024 * 1024,
            "API source {} exceeds one MiB",
            self.relative
        );
        let revision =
            format!("api-v1:{}", hex::encode(Sha256::digest(&bytes)));
        let source =
            String::from_utf8(bytes).context("API source is not UTF-8")?;
        let apis = match self.input.path.extension().and_then(|e| e.to_str()) {
            Some("rs") => axum::parse(&source),
            Some("py") => fastapi::parse(&source),
            _ => openapi::parse(&source),
        }
        .with_context(|| format!("API source {}", self.relative))?;
        for api in apis {
            // A components-only specification is a data schema, not an HTTP
            // surface.
            if api.operations.is_empty() &&
                api.mounts.is_empty() &&
                api.diagnostics.is_empty()
            {
                continue
            }
            let id = identity("api", &[
                self.input.project.as_str(),
                &self.relative,
                &api.key,
            ]);
            let input = &self.input;
            stream
                .push(vec![
                    input.quad(&input.project, "api", id.clone()),
                    input.quad(&id, "type", term("Api")),
                ])
                .await?;
            for (key, value) in [
                ("apiKey", api.key.clone()),
                ("apiTitle", api.name),
                ("apiFramework", api.framework.into()),
                ("sourcePath", self.relative.clone()),
                ("apiContract", api.detail),
            ] {
                stream
                    .write(input.quad(
                        &id,
                        key,
                        Literal::new_simple_literal(value),
                    ))
                    .await?;
            }
            if api.framework == "FastAPI" {
                let symbol = python_identity::symbol(&self.relative, &api.key)?;
                stream
                    .write(input.quad(
                        &id,
                        "apiSymbol",
                        Literal::new_simple_literal(symbol),
                    ))
                    .await?;
                for (target, prefix) in api.mounts {
                    let target =
                        python_identity::symbol(&self.relative, &target)?;
                    let mount =
                        identity("api-mount", &[id.as_str(), &target, &prefix]);
                    stream
                        .push(vec![
                            input.quad(&id, "apiMount", mount.clone()),
                            input.quad(&mount, "type", term("ApiMount")),
                            input.quad(
                                &mount,
                                "apiMountSymbol",
                                Literal::new_simple_literal(target),
                            ),
                            input.quad(
                                &mount,
                                "apiMountPrefix",
                                Literal::new_simple_literal(prefix),
                            ),
                        ])
                        .await?;
                }
            }
            for diagnostic in api.diagnostics {
                crate::publication::core::diagnostic_graph::Observer {
                    project:   input.project.as_str(),
                    processor: input.collector.as_str(),
                    source:    input.source()?,
                }
                .contribute(
                    stream,
                    &id,
                    crate::publication::core::diagnostics::Diagnostic::new(
                        crate::publication::core::diagnostics::Severity::Warning,
                        "api-static-resolution",
                        diagnostic.clone(),
                        id.as_str(),
                    )
                    .at(
                        crate::publication::core::diagnostics::SourceLocation::file(
                            &self.relative,
                        ),
                    )
                    .suggest(
                        "Use a statically resolvable declaration or provide \
                         an OpenAPI specification",
                    ),
                )
                .await?;
                stream
                    .write(input.quad(
                        &id,
                        "apiDiagnostic",
                        Literal::new_simple_literal(diagnostic),
                    ))
                    .await?;
            }
            for op in api.operations {
                let line = op.line;
                let operation = identity("api-operation", &[
                    id.as_str(),
                    &op.method,
                    &op.path,
                ]);
                stream
                    .push(vec![
                        input.quad(&id, "apiOperation", operation.clone()),
                        input.quad(&operation, "type", term("ApiOperation")),
                    ])
                    .await?;
                if line > 0 {
                    stream
                        .write(input.quad(
                            &operation,
                            "sourceLine",
                            Literal::from(line as u64),
                        ))
                        .await?;
                }
                for (key, value) in [
                    ("httpMethod", op.method),
                    ("httpPath", op.path),
                    ("apiSummary", op.summary),
                    ("apiContract", op.detail),
                    ("apiHandler", op.handler),
                ] {
                    stream
                        .write(input.quad(
                            &operation,
                            key,
                            Literal::new_simple_literal(value),
                        ))
                        .await?;
                }
            }
        }
        Ok(revision)
    }
}
