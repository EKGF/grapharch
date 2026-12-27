use {
    super::job_subject::JobSubject,
    crate::PublishOutcome,
    anyhow::Result,
    grapharch_core::{
        diagnostics::{Diagnostic, Severity},
        namespace::{RDF_TYPE, term},
        source_file::SourceRoot,
    },
    oxrdf::{Literal, NamedNode, Quad, Term},
    std::path::Path,
};

const GRAPH: &str = "urn:grapharch:publications";
const IDENTIFIER: &str = "http://purl.org/dc/terms/identifier";

/// Record that `job` begins. Its name is random, so that jobs never write
/// into each other's records; an exported graph names it `published`.
pub async fn begin(
    plan: &JobSubject,
    job: &str,
    published: &str,
    policy: grapharch_core::build_policy::BuildPolicy,
) -> Result<()> {
    let id = NamedNode::new(format!("urn:grapharch:publication:{job}"))?;
    // bounded: fixed publication provenance, without copying source assertions.
    let fields: [(NamedNode, Term); 11] = [
        (
            NamedNode::new_unchecked(IDENTIFIER),
            Literal::new_simple_literal(published).into(),
        ),
        (
            NamedNode::new_unchecked(RDF_TYPE),
            term("PublicationJob").into(),
        ),
        (
            term("executionPolicy"),
            Literal::new_simple_literal(policy.to_string()).into(),
        ),
        (term("project"), plan.project.clone().into()),
        (term("target"), plan.target.clone().into()),
        (
            term("inputRevision"),
            plan.revision.clone().into(),
        ),
        (term("plan"), plan.handle.id.clone().into()),
        (
            term("planSnapshot"),
            plan.handle.snapshot.clone().into(),
        ),
        (
            term("artifactDirectory"),
            Literal::new_simple_literal(plan.directory()).into(),
        ),
        (term("renderer"), plan.renderer.iri().into()),
        (
            term("status"),
            Literal::new_simple_literal("rendering").into(),
        ),
    ];
    plan.dataset
        .run(move |store| {
            store.transaction::<_, std::io::Error>(|mut transaction| {
                for (predicate, object) in &fields {
                    transaction.insert(
                        Quad::new(
                            id.clone(),
                            predicate.clone(),
                            object.clone(),
                            NamedNode::new_unchecked(GRAPH),
                        )
                        .as_ref(),
                    )?;
                }
                Ok(())
            })?;
            Ok(())
        })
        .await
}

/// Record the outcome of a job that publishes beneath `root` and return it,
/// keeping the render error when recording fails too.
pub async fn conclude(
    plan: &JobSubject,
    root: &Path,
    job: &str,
    result: Result<PublishOutcome>,
) -> Result<PublishOutcome> {
    if let Err(error) = finish(plan, root, job, &result).await {
        let context = match &result {
            Ok(PublishOutcome::Published(_)) => {
                "artifacts were promoted, but publication recording failed"
                    .to_owned()
            },
            Ok(PublishOutcome::Superseded) => {
                "superseded publication recording failed".to_owned()
            },
            Err(render_error) => {
                format!(
                    "render failed ({render_error}); publication recording \
                     also failed"
                )
            },
        };
        return Err(error.context(context));
    }
    result
}

async fn finish(
    plan: &JobSubject,
    root: &Path,
    job: &str,
    result: &Result<PublishOutcome>,
) -> Result<()> {
    let id = NamedNode::new(format!("urn:grapharch:publication:{job}"))?;
    let status = Literal::new_simple_literal(match result {
        Ok(PublishOutcome::Published(publication))
            if publication
                .manifest
                .diagnostics
                .iter()
                .any(|d| matches!(d.severity, Severity::Error)) =>
        {
            "published-with-errors"
        },
        Ok(PublishOutcome::Published(publication))
            if !publication.manifest.diagnostics.is_empty() =>
        {
            "published-with-warnings"
        },
        Ok(PublishOutcome::Published(_)) => "published",
        Ok(PublishOutcome::Superseded) => "superseded",
        Err(_) => "failed",
    });
    let diagnostics = match result {
        Ok(PublishOutcome::Published(publication)) => {
            // Rendering adds its own issues to those the plan lists.
            grapharch_core::issue_budget::IssueShortlist::fit(
                publication.manifest.diagnostics.clone(),
                plan.target.as_str(),
            )
        },
        Err(error) => {
            vec![Diagnostic::new(
                Severity::Error,
                "publication-failed",
                SourceRoot::at(
                    &async_fs_io::canonicalize(root)
                        .await
                        .unwrap_or_else(|_| root.to_owned()),
                )
                .relative(&format!("{error:#}")),
                "",
            )]
        },
        _ => Vec::new(),
    };
    let mut quads = super::diagnostic_graph::quads(plan, job, &diagnostics)?;
    if let Ok(PublishOutcome::Published(publication)) = result {
        for (index, book) in publication.manifest.books.iter().enumerate() {
            let operation = NamedNode::new(format!(
                "urn:grapharch:book-publication:{job}:{index}"
            ))?;
            let fields: [(NamedNode, Term); 9] = [
                (
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("BookPublication").into(),
                ),
                (
                    NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/isPartOf",
                    ),
                    id.clone().into(),
                ),
                (
                    NamedNode::new_unchecked(
                        "http://www.w3.org/ns/prov#wasDerivedFrom",
                    ),
                    NamedNode::new(&book.plan)?.into(),
                ),
                (
                    NamedNode::new_unchecked(
                        "http://purl.org/dc/terms/subject",
                    ),
                    NamedNode::new(&book.subject)?.into(),
                ),
                (
                    term("inputRevision"),
                    plan.revision.clone().into(),
                ),
                (
                    term("status"),
                    Literal::new_simple_literal(
                        if book.status == "ready" {
                            "published"
                        } else {
                            "published-with-errors"
                        },
                    )
                    .into(),
                ),
                (term("reused"), Literal::from(book.reused).into()),
                (term("project"), plan.project.clone().into()),
                (
                    NamedNode::new_unchecked(IDENTIFIER),
                    Literal::new_simple_literal(&book.digest).into(),
                ),
            ];
            for (predicate, object) in fields {
                quads.push(Quad::new(
                    operation.clone(),
                    predicate,
                    object,
                    NamedNode::new_unchecked(GRAPH),
                ));
            }
            for (kind, route, digest) in [
                ("html", Some(book.html.as_str()), None),
                (
                    "pdf",
                    book.pdf.as_deref(),
                    book.pdf_digest.as_deref(),
                ),
            ] {
                if let Some(route) = route {
                    let artifact = NamedNode::new(format!(
                        "urn:grapharch:book-artifact:{job}:{index}:{kind}"
                    ))?;
                    let artifact_facts: [(NamedNode, NamedNode, Term); 3] = [
                        (
                            operation.clone(),
                            NamedNode::new_unchecked(
                                "http://www.w3.org/ns/prov#generated",
                            ),
                            artifact.clone().into(),
                        ),
                        (
                            artifact.clone(),
                            NamedNode::new_unchecked(RDF_TYPE),
                            NamedNode::new_unchecked(
                                "http://www.w3.org/ns/prov#Entity",
                            )
                            .into(),
                        ),
                        (
                            artifact.clone(),
                            NamedNode::new_unchecked(
                                "http://www.w3.org/ns/prov#atLocation",
                            ),
                            Literal::new_simple_literal(plan.located(route))
                                .into(),
                        ),
                    ];
                    for (s, p, o) in artifact_facts {
                        quads.push(Quad::new(
                            s,
                            p,
                            o,
                            NamedNode::new_unchecked(GRAPH),
                        ));
                    }
                    if let Some(digest) = digest {
                        quads.push(Quad::new(
                            artifact,
                            NamedNode::new_unchecked(IDENTIFIER),
                            Literal::new_simple_literal(format!(
                                "sha256:{digest}"
                            )),
                            NamedNode::new_unchecked(GRAPH),
                        ));
                    }
                }
            }
        }
    }
    plan.dataset
        .run(move |store| {
            let update = format!(
                "DELETE {{ GRAPH <{GRAPH}> {{ {id} {} ?old }} }} INSERT {{ \
                 GRAPH <{GRAPH}> {{ {id} {} {status} }} }} WHERE {{ GRAPH \
                 <{GRAPH}> {{ {id} {} ?old }} }}",
                term("status"),
                term("status"),
                term("status")
            );
            store.transaction::<_, std::io::Error>(|mut transaction| {
                transaction
                    .update(update.as_str())
                    .map_err(std::io::Error::other)?;
                for quad in &quads {
                    transaction.insert(quad.as_ref())?;
                }
                Ok(())
            })?;
            Ok(())
        })
        .await
}
