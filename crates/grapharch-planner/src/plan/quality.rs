//! Review competing source annotations without imposing RDF cardinalities,
//! and choose the quality issues the plan lists: the most severe of all
//! producers, by the severity the project declares for their code.
mod mdx;
use {
    super::part_order::UndecidedOrder,
    anyhow::Result,
    grapharch_core::{
        TERM_ANNOTATIONS,
        dataset::{CONTROL, Dataset, identity},
        diagnostic_graph::{
            Context,
            {self},
        },
        diagnostics::{Diagnostic, Severity, SourceLocation},
        issue_budget::{FURTHER_VALUES, IssueShortlist, Kinded},
        issue_kind::IssueKind,
        issue_severity::SeverityOverrides,
        namespace::{shacl, term},
        quality_result::QualityResult,
        view::RevisionView,
        writer::ContributionStream,
    },
    oxrdf::{NamedNode, Quad, Term},
};

const COMPETING: &str = "competing-source-annotations";
/// The issue of a text of which a publication shows one.
const STATED_TWICE: &str = "text-stated-twice";
/// Most values one competing-annotation issue lists.
const VALUES: usize = 128;
/// Most text of one competing-annotation issue.
const MESSAGE_BYTES: usize = 255 * 1024;
/// Most text of the values all issues list, within the 16 MiB a report
/// reads.
const EVIDENCE_BYTES: usize = 12 * 1024 * 1024;

/// The values of one annotation that compete in one language.
struct Competing {
    subject:   NamedNode,
    predicate: Term,
    language:  Term,
    datatype:  Term,
}

/// An issue the plan may list. What it takes to describe a competing
/// annotation is read only when it is listed.
enum Finding {
    Competing(Competing),
    /// Another issue, the subject it is about and the identity of its job.
    Known {
        issue:  Box<Diagnostic>,
        about:  NamedNode,
        source: String,
        job:    String,
    },
}

impl Kinded for Finding {
    fn kind(&self) -> &str {
        match self {
            Self::Competing(_) => COMPETING,
            Self::Known { issue, .. } => &issue.code,
        }
    }
}

/// Everything that determines the quality issues of one plan.
pub(super) struct QualityReview<'a> {
    pub(super) dataset:    &'a Dataset,
    pub(super) view:       &'a RevisionView,
    pub(super) revision:   &'a NamedNode,
    pub(super) project:    &'a NamedNode,
    pub(super) plan:       &'a NamedNode,
    /// The snapshot and plan of the selection, when only its issues count.
    pub(super) selected:   Option<(&'a NamedNode, &'a NamedNode)>,
    /// The severities the project and the profile declare.
    pub(super) severities: &'a SeverityOverrides,
    /// The components whose parts GraphArch had to put in an order.
    pub(super) undecided:  &'a [UndecidedOrder],
}

impl QualityReview<'_> {
    /// Write the issues the plan lists, and a summary of the others.
    pub(super) async fn append(
        &self,
        stream: &mut ContributionStream,
    ) -> Result<()> {
        let mut shortlist = IssueShortlist::default();
        self.offer_source_issues(&mut shortlist).await?;
        self.offer_competing(&mut shortlist).await?;
        self.offer_markdown_issues(&mut shortlist).await?;
        self.offer_mdx_components(&mut shortlist).await?;
        self.offer_undecided_orders(&mut shortlist);
        let (findings, summary) = shortlist.finish(self.project.as_str());
        let mut evidence = EVIDENCE_BYTES;
        for finding in findings {
            match finding {
                Finding::Competing(competing) => {
                    self.write_competing(&competing, &mut evidence, stream)
                        .await?;
                },
                Finding::Known { issue, about, source, job } => {
                    self.write(&job, *issue, about, source, stream).await?;
                },
            }
        }
        if let Some(summary) = summary {
            let job = identity("quality-issues-not-listed", &[
                self.revision.as_str(),
                self.plan.as_str(),
            ])
            .into_string();
            self.write(
                &job,
                self.severities.apply(summary),
                self.project.clone(),
                self.project.as_str().into(),
                stream,
            )
            .await?;
        }
        Ok(())
    }

    /// Write one issue of the plan.
    async fn write(
        &self,
        job: &str,
        issue: Diagnostic,
        about: NamedNode,
        source: String,
        stream: &mut ContributionStream,
    ) -> Result<()> {
        let context = Context {
            graph: self.plan.clone(),
            id: self.plan.clone(),
            project: self.project.clone(),
            about,
            revision: self.revision.clone(),
            processor: NamedNode::new_unchecked(
                "urn:grapharch:quality-inspector",
            ),
            source,
        };
        for quad in diagnostic_graph::quads(&context, job, &[issue])?
            .into_iter()
            .filter(|quad| {
                quad.predicate != term("issueCount") ||
                    quad.subject != self.plan.clone().into()
            })
        {
            stream.write(quad).await?;
        }
        Ok(())
    }

    async fn offer_competing(
        &self,
        shortlist: &mut IssueShortlist<Finding>,
    ) -> Result<()> {
        let pattern = self.view.pattern("?subject ?predicate ?value", 0);
        let selection =
            selection_pattern(self.dataset, self.selected, "?subject");
        let fields = TERM_ANNOTATIONS.map(|iri| format!("<{iri}>")).join(" ");
        let source = format!(
            "GRAPH <{CONTROL}> {{ {} ?_attempt0 {} \"collect\" }}",
            Dataset::logical_attempt(0),
            term("stage")
        );
        // A text of which one is shown is already reported, with the lines of
        // its places.
        let beside = format!(
            "{} FILTER(!{} || NOT EXISTS {{ {} }})",
            RevisionView::beside_page("?subject", 0),
            self.view.is_shown_once(92),
            self.view.pattern(
                &format!(
                    "?_known {} {} ; {} ?subject",
                    shacl("sourceConstraintComponent"),
                    IssueKind::for_code(STATED_TWICE).iri(),
                    shacl("focusNode")
                ),
                91
            )
        );
        let mut groups = self
            .dataset
            .select(format!(
                "SELECT ?subject ?predicate ?language ?datatype WHERE {{ \
                 {pattern} {source} {selection} {beside} VALUES ?predicate {{ \
                 {fields} }} FILTER(isIRI(?subject) && isLiteral(?value)) \
                 BIND(LCASE(LANG(?value)) AS ?language) BIND(DATATYPE(?value) \
                 AS ?datatype) }} GROUP BY ?subject ?predicate ?language \
                 ?datatype HAVING(COUNT(DISTINCT ?value) > 1) ORDER BY \
                 ?subject ?predicate ?language"
            ))
            .await?;
        let severity = self.severities.severity(COMPETING, Severity::Info);
        while let Some(row) = groups.next().await? {
            let Term::NamedNode(subject) = &row["subject"] else {
                anyhow::bail!("quality subject must be an IRI")
            };
            shortlist.offer(
                severity,
                Finding::Competing(Competing {
                    subject:   subject.clone(),
                    predicate: row["predicate"].clone(),
                    language:  row["language"].clone(),
                    datatype:  row["datatype"].clone(),
                }),
            );
        }
        Ok(())
    }

    /// Write the issue of `competing` and, within `evidence` bytes, the
    /// values that compete.
    async fn write_competing(
        &self,
        competing: &Competing,
        evidence: &mut usize,
        stream: &mut ContributionStream,
    ) -> Result<()> {
        let Competing { subject, predicate, language, datatype } = competing;
        let values = self
            .view
            .pattern(&format!("{subject} {predicate} ?value"), 0);
        let location = self.view.pattern(
            "?artifact <http://www.w3.org/ns/prov#atLocation> ?location",
            1,
        );
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT DISTINCT ?value ?origin ?location WHERE {{ {values} \
                 GRAPH <{CONTROL}> {{ {} ?_attempt0 {} \"collect\" ; {} \
                 ?origin }} {} FILTER(isLiteral(?value) && \
                 LCASE(LANG(?value)) = {language} && DATATYPE(?value) = \
                 {datatype}) BIND(COALESCE(IRI(STR(?origin)), \
                 <urn:grapharch:no-artifact>) AS ?artifact) OPTIONAL {{ \
                 {location} }} }} ORDER BY ?value ?origin ?location LIMIT {}",
                Dataset::logical_attempt(0),
                term("stage"),
                term("source"),
                RevisionView::beside_page(&subject.to_string(), 0),
                VALUES + 1
            ))
            .await?;
        let mut message = format!(
            "Competing source annotations for {subject} {predicate} \
             ({language}). All values are retained for review; multiple \
             values are not automatically an RDF error."
        );
        let mut provenance = Vec::new(); // bounded: VALUES per issue.
        while let Some(row) = rows.next().await? {
            let origin = row.get("location").unwrap_or(&row["origin"]).clone();
            let listed = format!("\n{} — source: {origin}", row["value"]);
            let bytes = listed.len() + predicate.to_string().len();
            if provenance.len() == VALUES ||
                message.len() + listed.len() > MESSAGE_BYTES ||
                bytes > *evidence
            {
                message.push('\n');
                message.push_str(FURTHER_VALUES);
                break;
            }
            *evidence -= bytes;
            message.push_str(&listed);
            provenance.push((row["value"].clone(), origin));
        }
        let job = identity("quality-issue", &[
            self.revision.as_str(),
            subject.as_str(),
            &predicate.to_string(),
            &language.to_string(),
        ])
        .into_string();
        let issue = self.severities.apply(Diagnostic::new(
            Severity::Info,
            COMPETING,
            message,
            subject.as_str(),
        ));
        self.write(
            &job,
            issue,
            subject.clone(),
            subject.as_str().into(),
            stream,
        )
        .await?;
        let id = diagnostic_graph::result_id(&job, 0)?;
        for (value, origin) in provenance {
            self.write_evidence(&id, competing, value, origin, stream)
                .await?;
        }
        Ok(())
    }

    /// Record that the issue `id` derives from the statement of `value`.
    async fn write_evidence(
        &self,
        id: &NamedNode,
        competing: &Competing,
        value: Term,
        origin: Term,
        stream: &mut ContributionStream,
    ) -> Result<()> {
        let Competing { subject, predicate, .. } = competing;
        let statement = identity("quality-statement", &[
            self.revision.as_str(),
            subject.as_str(),
            &predicate.to_string(),
            &value.to_string(),
            &origin.to_string(),
        ]);
        for (field, object) in [
            (
                "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
                Term::NamedNode(NamedNode::new_unchecked(
                    "http://www.w3.org/1999/02/22-rdf-syntax-ns#Statement",
                )),
            ),
            (
                "http://www.w3.org/1999/02/22-rdf-syntax-ns#subject",
                Term::NamedNode(subject.clone()),
            ),
            (
                "http://www.w3.org/1999/02/22-rdf-syntax-ns#predicate",
                predicate.clone(),
            ),
            (
                "http://www.w3.org/1999/02/22-rdf-syntax-ns#object",
                value,
            ),
            ("http://purl.org/dc/terms/source", origin.clone()),
        ] {
            stream
                .write(Quad::new(
                    statement.clone(),
                    NamedNode::new_unchecked(field),
                    object,
                    self.plan.clone(),
                ))
                .await?;
        }
        for (field, object) in [
            (
                "http://www.w3.org/ns/prov#wasDerivedFrom",
                Term::from(statement),
            ),
            ("http://purl.org/dc/terms/source", origin),
        ] {
            stream
                .write(Quad::new(
                    id.clone(),
                    NamedNode::new_unchecked(field),
                    object,
                    self.plan.clone(),
                ))
                .await?;
        }
        Ok(())
    }

    /// Offer the issues of Markdown that the outline-based outputs cannot
    /// represent as authored: skipped heading levels and raw HTML. Rendering
    /// applies the fallbacks.
    async fn offer_markdown_issues(
        &self,
        shortlist: &mut IssueShortlist<Finding>,
    ) -> Result<()> {
        let fragments = self.view.pattern(
            &format!(
                "?fragment {} \"text/markdown\" ; {} ?body ; {} ?subject",
                term("format"),
                term("body"),
                term("subject")
            ),
            0,
        );
        let path = self.view.pattern(
            &format!("?fragment {} ?path", term("sourcePath")),
            1,
        );
        let selection =
            selection_pattern(self.dataset, self.selected, "?subject");
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT DISTINCT ?fragment ?subject ?body ?path WHERE {{ \
                 {fragments} {selection} OPTIONAL {{ {path} }} \
                 FILTER(isIRI(?subject) && (CONTAINS(?body, \"#\") || \
                 CONTAINS(?body, \"<\"))) }}"
            ))
            .await?;
        // Each fragment is inspected as it streams; issue identities derive
        // from the fragment, so the order the store returns them in does not
        // matter.
        while let Some(row) = rows.next().await? {
            let (
                Term::NamedNode(fragment),
                Term::NamedNode(subject),
                Term::Literal(body),
            ) = (&row["fragment"], &row["subject"], &row["body"])
            else {
                anyhow::bail!(
                    "Markdown fragment, subject and body must be typed"
                )
            };
            let location = match row.get("path") {
                Some(Term::Literal(path)) => {
                    Some(SourceLocation::file(path.value()))
                },
                _ => None,
            };
            for (index, issue) in
                grapharch_core::markdown_outline::MarkdownFindings::inspect(
                    body.value(),
                    subject.as_str(),
                )?
                .into_issues()
                .into_iter()
                .enumerate()
            {
                let mut issue = self.severities.apply(issue);
                issue.source_fragment = Some(fragment.as_str().into());
                issue.location = location.clone();
                let job = identity("markdown-quality-issue", &[
                    self.revision.as_str(),
                    fragment.as_str(),
                    &issue.code,
                    &index.to_string(),
                ])
                .into_string();
                shortlist.offer(issue.severity, Finding::Known {
                    issue: Box::new(issue),
                    about: subject.clone(),
                    source: fragment.as_str().into(),
                    job,
                });
            }
        }
        Ok(())
    }

    /// Offer an issue for each component whose parts have no decided order.
    fn offer_undecided_orders(&self, shortlist: &mut IssueShortlist<Finding>) {
        for undecided in self.undecided {
            let issue = self
                .severities
                .apply(undecided.issue(self.project.as_str()));
            let job = identity("undecided-order-issue", &[
                self.revision.as_str(),
                self.plan.as_str(),
                undecided.component().as_str(),
            ])
            .into_string();
            shortlist.offer(issue.severity, Finding::Known {
                issue: Box::new(issue),
                about: self.project.clone(),
                source: self.project.as_str().into(),
                job,
            });
        }
    }

    /// Offer the issues that collection and documentation recorded.
    async fn offer_source_issues(
        &self,
        shortlist: &mut IssueShortlist<Finding>,
    ) -> Result<()> {
        let view =
            RevisionView::new(self.dataset.clone(), self.revision.clone());
        let findings = view.pattern(
            &format!(
                "?issue a {} ; {} ?severity ; {} ?kind ; {} ?message ; {} \
                 ?focus",
                shacl("ValidationResult"),
                shacl("resultSeverity"),
                shacl("sourceConstraintComponent"),
                shacl("resultMessage"),
                shacl("focusNode")
            ),
            0,
        );
        // A documented source can state validation results of its own. They
        // are data; only GraphArch names its results like this.
        let optional = |field: &str, variable: &str, index: u16| {
            format!(
                "OPTIONAL {{ {} }}",
                view.pattern(
                    &format!("?issue {} ?{variable}", term(field)),
                    index
                )
            )
        };
        let fragment = optional("sourceFragment", "fragment", 1);
        let file = optional("sourceFile", "file", 2);
        let line = optional("sourceLine", "line", 3);
        let fix = optional("suggestedFix", "fix", 4);
        let selection =
            selection_pattern(self.dataset, self.selected, "?selectedSubject");
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT DISTINCT ?severity ?kind ?message ?focus ?fragment \
                 ?file ?line ?fix WHERE {{ {findings} \
                 FILTER(STRSTARTS(STR(?issue), \"urn:grapharch:\")) \
                 BIND(IRI(STR(?focus)) AS ?selectedSubject) {selection} \
                 {fragment} {file} {line} {fix} }} ORDER BY STR(?focus) ?kind \
                 ?message"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let optional_text = |name: &str| -> Result<Option<String>> {
                match row.get(name) {
                    None => Ok(None),
                    Some(Term::Literal(v)) => Ok(Some(v.value().into())),
                    Some(_) => {
                        anyhow::bail!("diagnostic {name} must be a literal")
                    },
                }
            };
            let mut issue = self.severities.apply(QualityResult::issue(
                &row["severity"],
                &row["kind"],
                &row["message"],
                &row["focus"],
            )?);
            let reference = issue.reference.clone();
            issue.source_fragment = match row.get("fragment") {
                Some(Term::NamedNode(v)) => Some(v.as_str().into()),
                None => None,
                _ => anyhow::bail!("source fragment must be an IRI"),
            };
            issue.location =
                match (optional_text("file")?, optional_text("line")?) {
                    (Some(file), Some(line)) => {
                        Some(SourceLocation::line(file, line.parse()?))
                    },
                    (Some(file), None) => Some(SourceLocation::file(file)),
                    (None, _) => None,
                };
            issue.suggestion = optional_text("fix")?;
            // One source may have the same issue in several places.
            let job = issue
                .identity("retained-quality-issue", &[self
                    .revision
                    .as_str()])?
                .into_string();
            shortlist.offer(issue.severity, Finding::Known {
                issue: Box::new(issue),
                about: NamedNode::new(&reference)
                    .unwrap_or_else(|_| self.project.clone()),
                source: reference,
                job,
            });
        }
        Ok(())
    }
}

fn selection_pattern(
    dataset: &Dataset,
    selected: Option<(&NamedNode, &NamedNode)>,
    subject: &str,
) -> String {
    match selected {
        Some((snapshot, scope)) => {
            let view = RevisionView::new(dataset.clone(), snapshot.clone());
            format!(
                "FILTER EXISTS {{ {} }}",
                view.pattern(
                    &format!("{scope} {} {subject}", term("member")),
                    90
                )
            )
        },
        None => String::new(),
    }
}
