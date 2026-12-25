//! HTTP API observations from explicit specifications and static framework
//! declarations.
mod axum;
mod fastapi;
mod model;
mod openapi;
mod python_identity;
mod source;
#[cfg(test)]
mod tests;
use {
    anyhow::{Context, Result},
    async_trait::async_trait,
    grapharch_collector_support::source::FileInput,
    grapharch_core::{
        Collector,
        SourceIdentity,
        dataset::identity,
        namespace::term,
        source_file::SourceFile,
        writer::ContributionStream,
    },
    oxrdf::{Literal, NamedNode},
    source::ApiSource,
    std::path::Path,
};
pub fn supported(path: &Path) -> bool {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    matches!(extension, "rs" | "py") ||
        path.file_name().is_some_and(|name| {
            matches!(
                super::data_schema::SchemaLanguage::of(Path::new(name)),
                Some(super::data_schema::SchemaLanguage::OpenApi)
            )
        })
}
pub struct ApiFile {
    input:    FileInput,
    relative: String,
}
impl ApiFile {
    /// Read `file`, which `root` holds.
    pub fn new(
        project: &NamedNode,
        root: &Path,
        file: SourceFile,
    ) -> Result<Self> {
        let relative = grapharch_core::page::source_path(root, file.path())?;
        let collector = identity("api-collector", &[project.as_str()]);
        Ok(Self {
            input: FileInput::new(project.as_str(), collector.as_str(), file)?,
            relative,
        })
    }
}
#[async_trait]
impl Collector for ApiFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> { self.input.identity() }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let (revision, source) =
            ApiSource::read(self.input.path(), &self.relative).await?;
        let Some(source) = source else {
            return Ok(revision)
        };
        let apis = source
            .apis()
            .with_context(|| format!("API source {}", self.relative))?;
        for api in apis {
            // A components-only specification is a data schema, not an HTTP
            // surface.
            if api.is_empty() {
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
            for finding in api.findings.into_all() {
                let text = Literal::new_simple_literal(finding.text());
                grapharch_core::diagnostic_graph::Observer {
                    project:   input.project.as_str(),
                    processor: input.collector.as_str(),
                    source:    input.source(),
                }
                .contribute(stream, &id, finding.issue(&id, &self.relative))
                .await?;
                if finding.omits() {
                    stream
                        .write(input.quad(&id, "apiOmission", text.clone()))
                        .await?;
                }
                stream.write(input.quad(&id, "apiDiagnostic", text)).await?;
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
