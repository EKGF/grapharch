//! The one way GraphArch states a quality issue in RDF: a SHACL validation
//! result, and the validation report of a publication that lists them.
//!
//! A result says how serious the issue is (`sh:resultSeverity`), what kind
//! it is (`sh:sourceConstraintComponent`, see [`crate::issue_kind`]), what
//! it is about (`sh:focusNode`) and what is wrong (`sh:resultMessage`).
//! Where SHACL has no term, GraphArch adds its own: the source file and line,
//! the suggested fix, the source fragment, the subject and revision it was
//! observed in, and the fragment that renders it.
use {
    crate::{
        diagnostics::{Diagnostic, Severity, SourceLocation, UnlistedIssues},
        issue_budget::NOT_LISTED,
        issue_kind::IssueKind,
        namespace::{RDF_TYPE, dqv, prov, shacl, term},
        view::RevisionView,
    },
    anyhow::Result,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

const POSITIVE_INTEGER: &str =
    "http://www.w3.org/2001/XMLSchema#positiveInteger";
const BOOLEAN: &str = "http://www.w3.org/2001/XMLSchema#boolean";

/// Leads from a summary to the count of the issues of one kind.
const UNLISTED: &str = "unlistedIssues";

/// One issue as a SHACL validation result.
pub struct QualityResult<'a> {
    id:       NamedNode,
    issue:    &'a Diagnostic,
    about:    Option<NamedNode>,
    revision: Option<NamedNode>,
    fragment: Option<NamedNode>,
}

impl<'a> QualityResult<'a> {
    /// `issue` as the result `id`.
    pub fn new(id: NamedNode, issue: &'a Diagnostic) -> Self {
        Self {
            id,
            issue,
            about: None,
            revision: None,
            fragment: None,
        }
    }

    /// The subject of the contribution in which the issue was observed.
    pub fn about(mut self, about: NamedNode) -> Self {
        self.about = Some(about);
        self
    }

    /// The input revision the issue was observed against.
    pub fn revision(mut self, revision: NamedNode) -> Self {
        self.revision = Some(revision);
        self
    }

    /// The documentation fragment that renders the issue.
    pub fn fragment(mut self, fragment: NamedNode) -> Self {
        self.fragment = Some(fragment);
        self
    }

    /// The IRI of the result.
    pub fn id(&self) -> &NamedNode { &self.id }

    /// The focus node of an issue about `reference`: the IRI when the
    /// reference is one, otherwise the reference as text.
    pub fn focus(reference: &str) -> Term {
        match NamedNode::new(reference) {
            Ok(iri) => iri.into(),
            Err(_) => Literal::new_simple_literal(reference).into(),
        }
    }

    /// The reference a focus node stands for; the inverse of
    /// [`Self::focus`].
    pub fn reference(focus: &Term) -> Result<String> {
        match focus {
            Term::NamedNode(iri) => Ok(iri.as_str().to_owned()),
            Term::Literal(text) => Ok(text.value().to_owned()),
            _ => anyhow::bail!("an issue's focus node must be an IRI or text"),
        }
    }

    /// What the result states, as predicate and object.
    pub fn facts(&self) -> Result<Vec<(NamedNode, Term)>> {
        let issue = self.issue;
        let text = |value: &str| Term::from(Literal::new_simple_literal(value));
        // bounded: one result's at most twelve facts.
        let mut facts = vec![
            (
                NamedNode::new_unchecked(RDF_TYPE),
                shacl("ValidationResult").into(),
            ),
            (
                shacl("resultSeverity"),
                issue.severity.shacl().into(),
            ),
            (
                shacl("sourceConstraintComponent"),
                IssueKind::for_code(&issue.code).iri().clone().into(),
            ),
            (shacl("resultMessage"), text(&issue.message)),
            (shacl("focusNode"), Self::focus(&issue.reference)),
        ];
        for (name, node) in [
            ("about", &self.about),
            ("inputRevision", &self.revision),
            ("fragment", &self.fragment),
        ] {
            if let Some(node) = node {
                facts.push((term(name), node.clone().into()));
            }
        }
        if let Some(source) = &issue.source_fragment {
            facts.push((
                term("sourceFragment"),
                NamedNode::new(source)?.into(),
            ));
        }
        if let Some(location) = &issue.location {
            facts.push((term("sourceFile"), text(&location.file)));
            if let Some(line) = location.line {
                facts.push((
                    term("sourceLine"),
                    Literal::new_typed_literal(
                        line.to_string(),
                        NamedNode::new_unchecked(POSITIVE_INTEGER),
                    )
                    .into(),
                ));
            }
        }
        if let Some(fix) = &issue.suggestion {
            facts.push((term("suggestedFix"), text(fix)));
        }
        Ok(facts)
    }

    /// How many issues of each kind the result stands for, each count a
    /// resource of its own.
    fn unlisted(&self, graph: &GraphName) -> Result<Vec<Quad>> {
        let mut quads = Vec::new(); // bounded: the kinds a shortlist counts.
        for (index, kind) in self.issue.unlisted.iter().enumerate() {
            let count = NamedNode::new(format!(
                "{}:unlisted:{index}",
                self.id.as_str()
            ))?;
            let mut put = |subject: &NamedNode, predicate, object: Term| {
                quads.push(Quad::new(
                    subject.clone(),
                    predicate,
                    object,
                    graph.clone(),
                ));
            };
            put(self.id(), term(UNLISTED), count.clone().into());
            put(
                &count,
                NamedNode::new_unchecked(RDF_TYPE),
                term("IssueCount").into(),
            );
            put(
                &count,
                term("issueLevel"),
                kind.severity.level().into(),
            );
            put(
                &count,
                term("issueCode"),
                Literal::new_simple_literal(&kind.code).into(),
            );
            put(
                &count,
                term("issueCount"),
                Literal::from(i64::try_from(kind.count)?).into(),
            );
        }
        Ok(quads)
    }

    /// The counts that [`Self::unlisted`] states for the result `id`, by
    /// severity and kind.
    async fn read_unlisted(
        view: &RevisionView,
        id: &NamedNode,
    ) -> Result<Vec<UnlistedIssues>> {
        let mut unlisted = Vec::new(); // bounded: the kinds a shortlist counts.
        let mut rows = view.objects(id, UNLISTED).await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(count) = &row["value"] else {
                anyhow::bail!("a count of issues must be an IRI")
            };
            unlisted.push(UnlistedIssues {
                severity: Severity::from_level(
                    &view.node(count, "issueLevel").await?,
                )?,
                code:     view.text(count, "issueCode").await?,
                count:    view.text(count, "issueCount").await?.parse()?,
            });
        }
        unlisted.sort_by(|a, b| {
            b.severity
                .cmp(&a.severity)
                .then_with(|| a.code.cmp(&b.code))
        });
        Ok(unlisted)
    }

    /// The issue a result states with `severity`, `kind`, `message` and
    /// `focus`, the four terms every result has.
    pub fn issue(
        severity: &Term,
        kind: &Term,
        message: &Term,
        focus: &Term,
    ) -> Result<Diagnostic> {
        let (Term::NamedNode(severity), Term::NamedNode(kind)) =
            (severity, kind)
        else {
            anyhow::bail!("an issue's severity and kind must be IRIs")
        };
        let Term::Literal(message) = message else {
            anyhow::bail!("an issue's message must be text")
        };
        Ok(Diagnostic::new(
            Severity::from_shacl(severity)?,
            IssueKind::from_iri(kind)?.code(),
            message.value(),
            Self::reference(focus)?,
        ))
    }

    /// The issue that the result `id` in `view` states.
    pub async fn read(
        view: &RevisionView,
        id: &NamedNode,
    ) -> Result<Diagnostic> {
        let mut terms = Vec::with_capacity(4); // bounded: four terms.
        for name in [
            "resultSeverity",
            "sourceConstraintComponent",
            "resultMessage",
            "focusNode",
        ] {
            let Some(value) = view.optional_by(id, &shacl(name)).await? else {
                anyhow::bail!("quality result {id} has no sh:{name}")
            };
            terms.push(value);
        }
        let mut issue =
            Self::issue(&terms[0], &terms[1], &terms[2], &terms[3])?;
        issue.source_fragment =
            match view.optional(id, "sourceFragment").await? {
                Some(Term::NamedNode(fragment)) => Some(fragment.into_string()),
                None => None,
                _ => anyhow::bail!("quality source fragment must be an IRI"),
            };
        let file = Self::text(view.optional(id, "sourceFile").await?, "file")?;
        let line = Self::text(view.optional(id, "sourceLine").await?, "line")?;
        issue.location = match (file, line) {
            (Some(file), Some(line)) => {
                Some(SourceLocation::line(file, line.parse()?))
            },
            (Some(file), None) => Some(SourceLocation::file(file)),
            (None, _) => None,
        };
        issue.suggestion =
            Self::text(view.optional(id, "suggestedFix").await?, "fix")?;
        if issue.code == NOT_LISTED {
            issue.unlisted = Self::read_unlisted(view, id).await?;
        }
        Ok(issue)
    }

    fn text(term: Option<Term>, name: &str) -> Result<Option<String>> {
        match term {
            None => Ok(None),
            Some(Term::Literal(value)) => Ok(Some(value.value().to_owned())),
            Some(_) => anyhow::bail!("quality {name} must be text"),
        }
    }

    /// `issue` as result `id` about `about`, in the default graph of a
    /// contribution, with the link from `about` to the result.
    pub fn contributed(
        about: &NamedNode,
        id: NamedNode,
        issue: &'a Diagnostic,
    ) -> Result<Vec<Quad>> {
        let graph = GraphName::DefaultGraph;
        // bounded: one result's at most twelve facts and its link.
        let mut quads = vec![Quad::new(
            about.clone(),
            term("issue"),
            id.clone(),
            graph.clone(),
        )];
        quads.extend(Self::new(id, issue).about(about.clone()).quads(&graph)?);
        Ok(quads)
    }

    /// The result's facts in `graph`.
    pub fn quads(&self, graph: &GraphName) -> Result<Vec<Quad>> {
        // bounded: one result's facts and counts.
        let mut quads: Vec<_> = self
            .facts()?
            .into_iter()
            .map(|(predicate, object)| {
                Quad::new(self.id.clone(), predicate, object, graph.clone())
            })
            .collect();
        quads.extend(self.unlisted(graph)?);
        Ok(quads)
    }
}

/// The SHACL validation report of one publication: the results it lists,
/// the run that made it, and the documented revision it is about. It is in
/// a named graph of its own, which the revision names as its quality
/// metadata.
pub struct QualityReport<'a> {
    /// The named graph of the report.
    pub graph:    &'a NamedNode,
    /// The report.
    pub report:   &'a NamedNode,
    /// The run that generated the report.
    pub run:      &'a NamedNode,
    /// The documented revision.
    pub revision: &'a NamedNode,
    /// The results the report lists.
    pub results:  &'a [NamedNode],
}

impl QualityReport<'_> {
    /// The report's statements, without those of its results.
    pub fn quads(&self) -> Vec<Quad> {
        let graph = GraphName::from(self.graph.clone());
        let quad = |subject: &NamedNode, predicate: NamedNode, object: Term| {
            Quad::new(subject.clone(), predicate, object, graph.clone())
        };
        let conforms = Literal::new_typed_literal(
            self.results.is_empty().to_string(),
            NamedNode::new_unchecked(BOOLEAN),
        );
        let report = self.report;
        // bounded: one report's results are within the 1024 issue budget.
        let mut quads = vec![
            quad(
                report,
                NamedNode::new_unchecked(RDF_TYPE),
                shacl("ValidationReport").into(),
            ),
            quad(report, shacl("conforms"), conforms.into()),
            quad(
                report,
                prov("wasGeneratedBy"),
                self.run.clone().into(),
            ),
            quad(
                self.graph,
                NamedNode::new_unchecked(RDF_TYPE),
                dqv("QualityMetadata").into(),
            ),
            quad(
                self.revision,
                dqv("hasQualityMetadata"),
                self.graph.clone().into(),
            ),
        ];
        for result in self.results {
            quads.push(quad(
                report,
                shacl("result"),
                result.clone().into(),
            ));
        }
        quads
    }
}

#[cfg(test)]
mod tests;
