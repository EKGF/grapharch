//! `grapharch mcp`: a local read-only MCP projection of the documentation
//! graph of one build.

use {
    super::build_graph::BuildGraph,
    anyhow::Result,
    clap::Args,
    grapharch_core::{
        dataset::Dataset,
        namespace::{RDF_TYPE, term},
    },
    oxrdf::{NamedNode, Term},
    rmcp::{
        ErrorData,
        Json,
        ServerHandler,
        ServiceExt,
        handler::server::{router::tool::ToolRouter, wrapper::Parameters},
        model::{ServerCapabilities, ServerConfig},
        schemars::{
            JsonSchema,
            {self},
        },
        tool,
        tool_handler,
        tool_router,
        transport::stdio,
    },
    serde::{Deserialize, Serialize},
    std::{
        fmt::{
            Write as _,
            {self},
        },
        future::Future,
        pin::Pin,
    },
};

const MAX_RESULTS: usize = 32;
const MAX_VALUE_BYTES: usize = 2048;

/// The graph that an MCP client inspects.
#[derive(Args)]
pub struct McpRequest {
    #[command(flatten)]
    pub graph: BuildGraph,
}

impl McpRequest {
    /// Serve until the client disconnects.
    // Keep the RMCP initialization state out of the command dispatcher.
    pub fn serve(&self) -> Pin<Box<impl Future<Output = Result<()>> + '_>> {
        Box::pin(self.serve_graph())
    }

    async fn serve_graph(&self) -> Result<()> {
        let dataset = self.graph.open().await?;
        // The build's facts are its current contributions; the graph also
        // holds the earlier snapshots that its stages read.
        let snapshot = dataset.snapshot().await?;
        let service = SnapshotServer {
            dataset,
            snapshot,
            tool_router: SnapshotServer::tool_router(),
        }
        .serve(stdio())
        .await?;
        service.waiting().await?;
        Ok(())
    }
}

#[derive(Clone)]
struct SnapshotServer {
    dataset:     Dataset,
    snapshot:    NamedNode,
    tool_router: ToolRouter<Self>,
}

#[derive(Deserialize, JsonSchema)]
struct SubjectRequest {
    /// Exact IRI of the subject to inspect.
    iri: String,
}

#[derive(Serialize, JsonSchema)]
struct SnapshotResults<T> {
    snapshot:  String,
    results:   Vec<T>,
    truncated: bool,
}

#[derive(PartialEq, Serialize, JsonSchema)]
struct Statement {
    predicate:        String,
    /// RDF term serialization, possibly shortened for display.
    object:           String,
    object_truncated: bool,
}

#[tool_router]
impl SnapshotServer {
    #[tool(description = "List package resources recorded in this GraphArch \
                          snapshot.")]
    async fn list_packages(
        &self,
    ) -> Result<Json<SnapshotResults<String>>, ErrorData> {
        let pattern = self.pattern(&format!(
            "?package <{RDF_TYPE}> {}",
            term("CodePackage")
        ));
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT ?package WHERE {{ {pattern} }} LIMIT {}",
                MAX_RESULTS + 1,
            ))
            .await
            .map_err(query_error)?;
        let mut results = Vec::with_capacity(MAX_RESULTS);
        for _ in 0..MAX_RESULTS {
            let Some(row) = rows.next().await.map_err(query_error)? else {
                break;
            };
            let Term::NamedNode(package) = &row["package"] else {
                return Err(ErrorData::internal_error(
                    "invalid package IRI",
                    None,
                ));
            };
            if package.as_str().len() > MAX_VALUE_BYTES {
                return Err(ErrorData::internal_error(
                    "package IRI exceeds the byte limit",
                    None,
                ));
            }
            if !results.iter().any(|iri| iri == package.as_str()) {
                results.push(package.as_str().to_owned());
            }
        }
        Ok(Json(SnapshotResults {
            snapshot: self.snapshot.as_str().into(),
            results,
            truncated: rows.next().await.map_err(query_error)?.is_some(),
        }))
    }

    #[tool(description = "Read the recorded RDF statements about one exact \
                          subject IRI in this GraphArch snapshot.")]
    async fn describe_subject(
        &self,
        Parameters(request): Parameters<SubjectRequest>,
    ) -> Result<Json<SnapshotResults<Statement>>, ErrorData> {
        if request.iri.len() > MAX_VALUE_BYTES {
            return Err(ErrorData::invalid_params(
                "subject IRI exceeds the byte limit",
                None,
            ));
        }
        let subject = NamedNode::new(request.iri).map_err(|_| {
            ErrorData::invalid_params("invalid subject IRI", None)
        })?;
        let pattern = self.pattern(&format!("{subject} ?predicate ?object"));
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT ?predicate ?object WHERE {{ {pattern} }} LIMIT {}",
                MAX_RESULTS + 1,
            ))
            .await
            .map_err(query_error)?;
        let mut results = Vec::with_capacity(MAX_RESULTS);
        for _ in 0..MAX_RESULTS {
            let Some(row) = rows.next().await.map_err(query_error)? else {
                break;
            };
            let Term::NamedNode(predicate) = &row["predicate"] else {
                return Err(ErrorData::internal_error(
                    "invalid predicate IRI",
                    None,
                ));
            };
            if predicate.as_str().len() > MAX_VALUE_BYTES {
                return Err(ErrorData::internal_error(
                    "predicate IRI exceeds the byte limit",
                    None,
                ));
            }
            let (object, object_truncated) = preview(&row["object"]);
            let statement = Statement {
                predicate: predicate.as_str().to_owned(),
                object,
                object_truncated,
            };
            if !results.contains(&statement) {
                results.push(statement);
            }
        }
        Ok(Json(SnapshotResults {
            snapshot: self.snapshot.as_str().into(),
            results,
            truncated: rows.next().await.map_err(query_error)?.is_some(),
        }))
    }

    fn pattern(&self, triples: &str) -> String {
        Dataset::logical_pattern(&self.snapshot, triples, 0)
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for SnapshotServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(
                "Inspect source-backed facts from one pinned GraphArch \
                 documentation snapshot.",
            )
    }
}

fn query_error(error: anyhow::Error) -> ErrorData {
    tracing::error!(%error, "MCP snapshot query failed");
    ErrorData::internal_error("snapshot query failed", None)
}

/// Serialize RDF into a bounded UTF-8 preview.
fn preview(value: &Term) -> (String, bool) {
    struct Preview(String);
    impl fmt::Write for Preview {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            let remaining = MAX_VALUE_BYTES - self.0.len();
            if text.len() > remaining {
                self.0
                    .push_str(&text[..text.floor_char_boundary(remaining)]);
                return Err(fmt::Error);
            }
            self.0.push_str(text);
            Ok(())
        }
    }

    let mut preview = Preview(String::new());
    let truncated = write!(preview, "{value}").is_err();
    (preview.0, truncated)
}

#[cfg(test)]
mod tests {
    #[test]
    fn mcp_dispatch_keeps_server_initialization_out_of_its_future() {
        let request = super::McpRequest {
            graph: crate::app::build_graph::BuildGraph { graph: None },
        };
        let dispatch = request.serve();
        let size = std::mem::size_of_val(&dispatch);
        let pointer_size = std::mem::size_of::<usize>();
        assert!(
            size <= pointer_size,
            "MCP dispatch stores {size} bytes, expected one pointer"
        );
    }
}
