use {
    crate::{
        diagnostics::Diagnostic,
        namespace::{RDF_TYPE, term},
        quality_result::{QualityReport, QualityResult},
    },
    anyhow::Result,
    oxrdf::{Literal, NamedNode, Quad, Term},
};

#[derive(Clone)]
pub struct Context {
    pub graph:     NamedNode,
    pub id:        NamedNode,
    pub project:   NamedNode,
    pub about:     NamedNode,
    pub revision:  NamedNode,
    pub processor: NamedNode,
    pub source:    String,
}

/// The IRI of result `index` of `job`.
pub fn result_id(job: &str, index: usize) -> Result<NamedNode> {
    Ok(NamedNode::new(format!(
        "urn:grapharch:quality-result:{job}:{index}"
    ))?)
}

/// The SHACL validation report of the publication `context.id`, which
/// generated it: the report and its results in a named graph of their own,
/// which the revision names as its quality metadata, and the number of
/// issues on the publication.
pub fn report(
    context: &Context,
    job: &str,
    issues: &[Diagnostic],
) -> Result<Vec<Quad>> {
    let graph = NamedNode::new(format!("urn:grapharch:quality:{job}"))?;
    let report = NamedNode::new(format!("urn:grapharch:quality-report:{job}"))?;
    let own = Context { graph: graph.clone(), ..context.clone() };
    let mut quads = quads(&own, job, issues)?;
    // The publication keeps its count and its links to its issues; the
    // results themselves are the report's.
    for quad in &mut quads {
        if quad.subject == context.id.clone().into() {
            quad.graph_name = context.graph.clone().into();
        }
    }
    let results = (0..issues.len())
        .map(|index| result_id(job, index))
        .collect::<Result<Vec<_>>>()?; // bounded: 1024-entry budget.
    quads.extend(
        QualityReport {
            graph:    &graph,
            report:   &report,
            run:      &context.id,
            revision: &context.revision,
            results:  &results,
        }
        .quads(),
    );
    Ok(quads)
}

pub fn quads(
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
        "issueCount",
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
    // bounded: the facts of at most 1024 results.
    let mut facts = Vec::new();
    for (index, error) in errors.iter().enumerate() {
        let id = result_id(job, index)?;
        let fragment = NamedNode::new(format!(
            "urn:grapharch:diagnostic-fragment:{job}:{index}"
        ))?;
        put(&job_id, "issue", id.clone().into());
        let result = QualityResult::new(id.clone(), error)
            .about(context.about.clone())
            .revision(context.revision.clone())
            .fragment(fragment.clone());
        facts.extend(result.quads(&graph.clone().into())?);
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
    quads.extend(facts);
    Ok(quads)
}

/// Who observed an issue while producing a contribution, so the issue is
/// retained with the source revision and reaches every publication's
/// quality-issues report.
pub struct Observer<'a> {
    pub project:   &'a str,
    pub processor: &'a str,
    pub source:    &'a str,
}

impl Observer<'_> {
    /// Write `issue`, about `about`, into the contribution being produced.
    pub async fn contribute(
        &self,
        stream: &mut crate::writer::ContributionStream,
        about: &NamedNode,
        issue: Diagnostic,
    ) -> Result<()> {
        for quad in self.quads(about, issue)? {
            stream.write(quad).await?;
        }
        Ok(())
    }

    /// What is stated of `issue`, about `about`.
    fn quads(&self, about: &NamedNode, issue: Diagnostic) -> Result<Vec<Quad>> {
        // The project and the source are facts of the observation too, which
        // has one of each.
        let job = issue
            .identity("quality-issue", &[
                self.project,
                self.processor,
                self.source,
                about.as_str(),
            ])?
            .into_string();
        let context = Context {
            graph:     NamedNode::new_unchecked("urn:grapharch:quality"),
            id:        NamedNode::new(&job)?,
            project:   NamedNode::new(self.project)?,
            about:     about.clone(),
            revision:  crate::dataset::identity("observed-source", &[
                self.project,
                self.processor,
                self.source,
            ]),
            processor: NamedNode::new(self.processor)?,
            source:    self.source.into(),
        };
        Ok(quads(&context, &job, &[issue])?
            .into_iter()
            .filter(|quad| quad.predicate != term("issueCount"))
            .collect()) // bounded: the facts of one issue.
    }
}

#[cfg(test)]
mod tests;
