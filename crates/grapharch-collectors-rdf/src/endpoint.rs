//! One explicit CONSTRUCT/DESCRIBE request becomes one isolated RDF
//! contribution.
use {
    crate::logins::{EndpointLogins, Login, is_this_computer},
    anyhow::{Result, ensure},
    async_trait::async_trait,
    futures::StreamExt,
    grapharch_collector_support::{
        blank_nodes::BlankNodes,
        content_terms::ContentTerms,
    },
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        SourceRole,
        diagnostic_graph::Observer,
        network::NetworkError,
        sparql::{HttpPolicy, endpoint, http_error, status},
        writer::ContributionStream,
    },
    grapharch_rdf_io::rdf::{ContentType, ReadBounds},
    oxrdf::{GraphName, NamedNode},
    reqwest::{StatusCode, header::AUTHORIZATION},
    serde::Deserialize,
    sha2::{Digest, Sha256},
    std::{io::SeekFrom, sync::Arc},
    tokio::io::{AsyncWriteExt, BufWriter},
};
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SparqlSourceConfig {
    pub endpoint:         String,
    pub query:            String,
    #[serde(default)]
    pub default_graphs:   Vec<String>,
    #[serde(default)]
    pub named_graphs:     Vec<String>,
    #[serde(default)]
    pub source_graph:     Option<String>,
    #[serde(default = "default_limit")]
    pub max_source_bytes: u64,
    #[serde(default)]
    pub http:             HttpPolicy,
}
impl SparqlSourceConfig {
    /// `query` to `endpoint`, without authentication and within the default
    /// limits.
    pub fn public(endpoint: String, query: String) -> Self {
        Self {
            endpoint,
            query,
            default_graphs: Vec::new(),
            named_graphs: Vec::new(),
            source_graph: None,
            max_source_bytes: default_limit(),
            http: HttpPolicy::default(),
        }
    }
}
fn default_limit() -> u64 { 8 * 1024 * 1024 }
pub struct SparqlEndpointSource {
    project:   NamedNode,
    collector: NamedNode,
    config:    SparqlSourceConfig,
    role:      SourceRole,
    logins:    Option<Arc<EndpointLogins>>,
}
impl SparqlEndpointSource {
    pub fn new(
        project: &str,
        collector: &str,
        config: SparqlSourceConfig,
    ) -> Result<Self> {
        endpoint(&config.endpoint)?;
        ensure!(
            !config.query.is_empty() && config.query.len() <= 64 * 1024,
            "SPARQL source query must be between 1 and 65536 bytes"
        );
        let query =
            spargebra::SparqlParser::new().parse_query(&config.query)?;
        ensure!(
            matches!(
                query,
                spargebra::Query::Construct { .. } |
                    spargebra::Query::Describe { .. }
            ),
            "SPARQL source requires a CONSTRUCT or DESCRIBE query; query \
             files are documented separately"
        );
        ensure!(
            (1..=128 * 1024 * 1024).contains(&config.max_source_bytes),
            "SPARQL source byte limit must be between 1 and 128 MiB"
        );
        ensure!(
            config.default_graphs.len() + config.named_graphs.len() <= 256,
            "SPARQL source has too many dataset graph parameters"
        );
        for graph in config
            .default_graphs
            .iter()
            .chain(&config.named_graphs)
            .chain(config.source_graph.iter())
        {
            NamedNode::new(graph)?;
        }
        config.http.headers()?;
        Ok(Self {
            project: NamedNode::new(project)?,
            collector: NamedNode::new(collector)?,
            config,
            role: SourceRole::Definition,
            logins: None,
        })
    }

    /// Documented content: an endpoint that does not answer is reported and
    /// left out.
    pub fn as_content(mut self) -> Self {
        self.role = SourceRole::Content;
        self
    }

    /// Send the login that `logins` has for this endpoint.
    pub fn with_logins(mut self, logins: Arc<EndpointLogins>) -> Self {
        self.logins = Some(logins);
        self
    }

    /// Refuse an answer that is not the result of the query.
    fn judge(
        &self,
        endpoint: &url::Url,
        login: Option<&Login>,
        answer: StatusCode,
    ) -> Result<()> {
        ensure!(
            !answer.is_redirection(),
            "{endpoint} answers with a redirect (HTTP {answer}), which is not \
             followed; name the address that it redirects to"
        );
        if let Some(logins) = &self.logins &&
            matches!(
                answer,
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            )
        {
            anyhow::bail!(
                "{} (HTTP {answer})",
                logins.refusal(endpoint, login)
            )
        }
        Ok(status(answer)?)
    }
}
#[async_trait]
impl Collector for SparqlEndpointSource {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: self.collector.as_str(),
            source:    &self.config.endpoint,
            describes: Described::Address,
        })
    }

    fn role(&self) -> SourceRole { self.role }

    fn states_rdf(&self) -> bool { true }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let endpoint = endpoint(&self.config.endpoint)?;
        let login = match &self.logins {
            Some(logins) => logins.of(&endpoint)?,
            None => None,
        };
        let client = if login.is_some() && is_this_computer(&endpoint) {
            self.config.http.without_proxy()?
        } else {
            self.config.http.asynchronous()?
        };
        let byte_limit = self
            .config
            .max_source_bytes
            .min(self.config.http.max_response_bytes);
        let mut params = Vec::new();
        for graph in &self.config.default_graphs {
            params.push(("default-graph-uri", graph));
        }
        for graph in &self.config.named_graphs {
            params.push(("named-graph-uri", graph));
        }
        let mut request = client
            .post(&self.config.endpoint)
            .query(&params)
            .header("Content-Type", "application/sparql-query")
            .header(
                "Accept",
                "application/n-quads, application/n-triples;q=0.9, \
                 text/turtle;q=0.8, application/rdf+xml;q=0.7",
            )
            .body(self.config.query.clone());
        if let Some(login) = login {
            request = request.header(AUTHORIZATION, login.authorization());
        }
        let response = match output.network().send(request).await {
            Err(NetworkError::Transport(error)) => {
                return Err(http_error(error).into());
            },
            answered => answered?,
        };
        self.judge(&endpoint, login, response.status())?;
        ensure!(
            response
                .content_length()
                .is_none_or(|size| size <= byte_limit),
            "SPARQL source exceeds configured byte limit"
        );
        let content_type = response
            .headers()
            .get("Content-Type")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "SPARQL source response requires an RDF Content-Type"
                )
            })?;
        let format = ContentType::parse(content_type)?.ok_or_else(|| {
            anyhow::anyhow!(
                "SPARQL source response is not a supported RDF serialization"
            )
        })?;
        ensure!(
            response
                .headers()
                .get("Content-Encoding")
                .is_none_or(|v| v == "identity"),
            "SPARQL source uses unsupported content encoding"
        );
        // A bounded on-disk spool permits revision-scoped, deterministic blank
        // nodes without buffering a graph or trusting an optional server ETag.
        let file =
            async_fs_io::AsyncFile::anonymous(std::env::temp_dir()).await?;
        let mut writer = BufWriter::new(file);
        let mut hash = Sha256::new();
        hash.update(format!(
            "{}\n{}\n{:?}\n{:?}\n{:?}\n{format}",
            self.config.endpoint,
            self.config.query,
            self.config.default_graphs,
            self.config.named_graphs,
            self.config.source_graph
        ));
        let mut bytes = 0u64;
        let mut body = response.bytes_stream();
        let doubt = match (&self.logins, login) {
            (Some(logins), None) => logins.doubt(&endpoint),
            _ => None,
        };
        if let Some(doubt) = &doubt {
            hash.update(&doubt.message);
        }
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(http_error)?;
            bytes += chunk.len() as u64;
            ensure!(
                bytes <= byte_limit,
                "SPARQL source exceeds configured byte limit"
            );
            hash.update(&chunk);
            writer.write_all(&chunk).await?;
        }
        writer.flush().await?;
        let mut file = writer.into_inner();
        file.seek(SeekFrom::Start(0)).await?;
        let revision = format!(
            "sparql-source-v1:{}",
            hex::encode(hash.finalize())
        );
        let mut blanks = BlankNodes::new(
            self.project.as_str(),
            self.collector.as_str(),
            &self.config.endpoint,
            &revision,
        );
        let mut parser = format.reader(
            tokio::io::BufReader::new(file),
            &self.config.endpoint,
            ReadBounds::for_document(
                std::num::NonZeroUsize::new(
                    usize::try_from(byte_limit).unwrap_or(usize::MAX),
                )
                .ok_or_else(|| {
                    anyhow::anyhow!("SPARQL source byte limit must be positive")
                })?,
            ),
        )?;
        let observer = || {
            Observer {
                project:   self.project.as_str(),
                processor: self.collector.as_str(),
                source:    &self.config.endpoint,
            }
        };
        if let Some(doubt) = doubt {
            observer().contribute(output, &self.project, doubt).await?;
        }
        let mut terms = ContentTerms::new(observer(), self.role);
        while let Some(mut quad) = parser.next_quad().await? {
            if !terms.accepts(output, &quad).await? {
                continue;
            }
            if quad.graph_name == GraphName::DefaultGraph &&
                let Some(graph) = &self.config.source_graph
            {
                quad.graph_name = NamedNode::new(graph)?.into();
            }
            output.write(blanks.normalize(quad)).await?;
        }
        terms.finish(output).await?;
        Ok(revision)
    }
}
