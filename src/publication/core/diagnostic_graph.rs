use {
    crate::publication::core::{
        diagnostics::Diagnostic,
        namespace::{RDF_TYPE, term},
    },
    anyhow::Result,
    oxrdf::{Literal, NamedNode, Quad, Term},
};

#[derive(Clone)]
pub(crate) struct Context {
    pub graph:     NamedNode,
    pub id:        NamedNode,
    pub project:   NamedNode,
    pub about:     NamedNode,
    pub revision:  NamedNode,
    pub processor: NamedNode,
    pub source:    String,
}

pub(crate) fn quads(
    context: &Context,
    job: &str,
    errors: &[Diagnostic],
) -> Result<Vec<Quad>> {
    let graph = context.graph.clone();
    let job_id = context.id.clone();
    let contribution =
        NamedNode::new(format!("urn:grapharch:diagnostics:{job}"))?;
    let processor = context.processor.clone();
    // bounded: publication diagnostics have an explicit 1024-entry budget.
    anyhow::ensure!(
        errors.len() <= 1024,
        "publication diagnostic budget exceeded"
    );
    let mut quads = Vec::new();
    let mut put = |subject: &NamedNode, field: &str, object: Term| {
        let predicate = if field == "type" {
            NamedNode::new_unchecked(RDF_TYPE)
        } else {
            term(field)
        };
        quads.push(Quad::new(
            subject.clone(),
            predicate,
            object,
            graph.clone(),
        ));
    };
    put(
        &job_id,
        "diagnosticCount",
        Literal::from(errors.len() as i64).into(),
    );
    if !errors.is_empty() {
        put(&contribution, "type", term("Contribution").into());
        put(
            &contribution,
            "processor",
            processor.clone().into(),
        );
        put(&processor, "type", term("Processor").into());
        put(
            &contribution,
            "project",
            context.project.clone().into(),
        );
        put(
            &contribution,
            "source",
            Literal::new_simple_literal(context.source.as_str()).into(),
        );
        put(
            &contribution,
            "revision",
            Literal::new_simple_literal(job).into(),
        );
        put(
            &contribution,
            "stage",
            Literal::new_simple_literal("diagnose").into(),
        );
    }
    for (index, error) in errors.iter().enumerate() {
        let id =
            NamedNode::new(format!("urn:grapharch:diagnostic:{job}:{index}"))?;
        let fragment = NamedNode::new(format!(
            "urn:grapharch:diagnostic-fragment:{job}:{index}"
        ))?;
        put(&job_id, "diagnostic", id.clone().into());
        put(&id, "type", term("Diagnostic").into());
        put(
            &id,
            "severity",
            Literal::new_simple_literal(
                format!("{:?}", error.severity).to_lowercase(),
            )
            .into(),
        );
        put(
            &id,
            "code",
            Literal::new_simple_literal(&error.code).into(),
        );
        put(
            &id,
            "message",
            Literal::new_simple_literal(&error.message).into(),
        );
        put(
            &id,
            "unresolvedReference",
            Literal::new_simple_literal(&error.reference).into(),
        );
        put(&id, "about", context.about.clone().into());
        put(
            &id,
            "inputRevision",
            context.revision.clone().into(),
        );
        put(&id, "fragment", fragment.clone().into());
        if let Some(source) = &error.source_fragment {
            put(
                &id,
                "sourceFragment",
                NamedNode::new(source)?.into(),
            );
        }
        if let Some(location) = &error.location {
            put(
                &id,
                "sourceFile",
                Literal::new_simple_literal(&location.file).into(),
            );
            if let Some(line) = location.line {
                put(
                    &id,
                    "sourceLine",
                    Literal::new_typed_literal(
                        line.to_string(),
                        NamedNode::new_unchecked(
                            "http://www.w3.org/2001/XMLSchema#positiveInteger",
                        ),
                    )
                    .into(),
                );
            }
        }
        if let Some(suggestion) = &error.suggestion {
            put(
                &id,
                "suggestedFix",
                Literal::new_simple_literal(suggestion).into(),
            );
        }
        put(&fragment, "type", term("Fragment").into());
        put(&fragment, "subject", id.into());
        put(
            &fragment,
            "format",
            Literal::new_simple_literal("text/markdown").into(),
        );
        put(
            &fragment,
            "body",
            Literal::new_simple_literal(error.markdown()).into(),
        );
        put(
            &fragment,
            "contribution",
            contribution.clone().into(),
        );
    }
    Ok(quads)
}

/// Who observed an issue while producing a contribution, so the issue is
/// retained with the source revision and reaches every publication's
/// quality-issues report.
pub(crate) struct Observer<'a> {
    pub project:   &'a str,
    pub processor: &'a str,
    pub source:    &'a str,
}

impl Observer<'_> {
    /// Write `issue`, about `about`, into the contribution being produced.
    pub(crate) async fn contribute(
        &self,
        stream: &mut crate::publication::core::writer::ContributionStream,
        about: &NamedNode,
        issue: Diagnostic,
    ) -> Result<()> {
        let job =
            crate::publication::core::dataset::identity("quality-issue", &[
                self.processor,
                about.as_str(),
                &issue.code,
                &issue.message,
            ])
            .into_string();
        let context = Context {
            graph:     NamedNode::new_unchecked("urn:grapharch:quality"),
            id:        NamedNode::new(&job)?,
            project:   NamedNode::new(self.project)?,
            about:     about.clone(),
            revision:  crate::publication::core::dataset::identity(
                "observed-source",
                &[self.project, self.processor, self.source],
            ),
            processor: NamedNode::new(self.processor)?,
            source:    self.source.into(),
        };
        for quad in quads(&context, &job, &[issue])?
            .into_iter()
            .filter(|quad| quad.predicate != term("diagnosticCount"))
        {
            stream.write(quad).await?;
        }
        Ok(())
    }
}
