//! What the engine finds wrong, as quality issues.
use {
    super::places::Place,
    crate::{
        dataset::{Dataset, identity},
        diagnostics::{Diagnostic, Grouped, Severity, SourceLocation},
        issue_kind::IssueKind,
        quality_result::QualityResult,
        view::RevisionView,
    },
    anyhow::Result,
    grapharch_rdf_io::rdf::{TermBridge, WantedStatement},
    inference_engine::engine::{self, Finding, FindingKind},
    oxrdf::{GraphName, NamedNode, Quad, Term},
    rdf_structural_model as model,
    regex::Regex,
    std::collections::{BTreeMap, BTreeSet},
};

/// Most findings that become an issue of their own. The engine's report in
/// the graph has every one of them.
const KEPT: usize = 16_384;
/// The code of the issue that counts the other findings.
const NOT_KEPT: &str = "inference-findings-not-listed";

/// The start of the names of OWL.
const OWL: &str = "http://www.w3.org/2002/07/owl#";

/// Most letters of a value that a message repeats.
const VALUE_LETTERS: usize = 256;

/// The labels that collection gives blank nodes. No reader knows them.
fn blank_labels() -> Result<Regex> { Ok(Regex::new("_:[0-9a-zA-Z]+")?) }

/// One finding, in the terms of the dataset.
pub(super) struct Found {
    kind:                 IssueKind,
    severity:             Severity,
    message:              String,
    /// The term it is about.
    pub(super) focus:     Term,
    /// The source statement that shows it, if a source states it.
    pub(super) statement: Option<Quad>,
    /// Where a source has it.
    pub(super) place:     Option<Place>,
}

impl Found {
    fn of(finding: &Finding) -> Result<Self> {
        let severity = match finding.kind.severity() {
            engine::Severity::Information => Severity::Info,
            engine::Severity::Warning => Severity::Warning,
            engine::Severity::Violation => Severity::Error,
        };
        let statement = finding
            .statement
            .as_ref()
            .filter(|statement| statement.is_stated)
            .map(|statement| {
                TermBridge::labelled_triple(
                    &statement.triple,
                    GraphName::DefaultGraph,
                )
            })
            .transpose()?;
        Ok(Self {
            kind: IssueKind::from_iri(&NamedNode::new(finding.kind.iri())?)?,
            severity,
            message: Self::message(finding)?,
            focus: TermBridge::labelled_term(&finding.focus)?,
            statement,
            place: None,
        })
    }

    /// What the engine says, with the property and the value that it leaves
    /// to other parts of the finding.
    fn message(finding: &Finding) -> Result<String> {
        let mut parts = Vec::new(); // bounded: two.
        if let Some(path) = &finding.path {
            let path = path.to_string();
            if !finding.message.contains(&path) {
                parts.push(format!("Property: {path}."));
            }
        }
        if let Some(value) = &finding.value {
            let value = TermBridge::labelled_term(value)?.to_string();
            if !finding.message.contains(&value) {
                parts.push(format!("Value: {}.", Self::cut(&value)));
            }
        }
        let mut message = finding.message.trim_end().to_owned();
        if !parts.is_empty() {
            if !message.ends_with(['.', '!', '?']) {
                message.push('.');
            }
            message = format!("{message} {}", parts.join(" "));
        }
        Ok(blank_labels()?
            .replace_all(&message, "a blank node")
            .into_owned())
    }

    /// `value`, when it is long only its start.
    fn cut(value: &str) -> String {
        match value.char_indices().nth(VALUE_LETTERS) {
            Some((end, _)) => format!("{}…", &value[..end]),
            None => value.to_owned(),
        }
    }

    /// What the issue is about: a resource with a name, or else the text or
    /// the file it is in.
    fn reference(&self, project: &NamedNode) -> String {
        if let Term::NamedNode(focus) = &self.focus {
            return focus.as_str().to_owned();
        }
        if let Some(place) = &self.place {
            return match &place.owner {
                Some(owner) => owner.as_str().to_owned(),
                None => place.source.clone(),
            };
        }
        match &self.focus {
            Term::Literal(text) => text.value().to_owned(),
            _ => project.as_str().to_owned(),
        }
    }

    fn issue(
        self,
        project: &NamedNode,
        location: Option<SourceLocation>,
    ) -> Diagnostic {
        let reference = self.reference(project);
        let mut issue = Diagnostic::new(
            self.severity,
            self.kind.code(),
            self.message,
            reference,
        );
        issue.location = location;
        issue
    }
}

/// The findings of one run.
#[derive(Default)]
pub(super) struct Findings {
    // bounded: KEPT.
    pub(super) kept: Vec<Found>,
    others:          usize,
    severity:        Option<Severity>,
}

impl Findings {
    /// Whether `finding` only tells that the run does not use a statement of
    /// OWL: an import, which is not loaded, or a term outside OWL 2 RL. That
    /// is how the run works and no mistake of the source, so only the
    /// engine's report in the graph has it.
    fn is_about_unused_owl(finding: &Finding) -> bool {
        finding.kind == FindingKind::WithoutEffect &&
            matches!(
                &finding.value,
                Some(model::Term::Iri(term)) if term.as_str().starts_with(OWL)
            )
    }

    pub(super) fn keep(&mut self, finding: &Finding) -> Result<()> {
        if Self::is_about_unused_owl(finding) {
            return Ok(());
        }
        let found = Found::of(finding)?;
        if self.kept.len() < KEPT {
            self.kept.push(found);
        } else {
            self.others += 1;
            self.severity = self.severity.max(Some(found.severity));
        }
        Ok(())
    }

    /// The findings as issues of `project`, each with the file and line that
    /// it is about. One file is read once for all of its lines.
    pub(super) async fn issues(
        self,
        dataset: &Dataset,
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Vec<Diagnostic>> {
        // bounded: KEPT, over all sources.
        let mut asked: BTreeMap<&str, Vec<(usize, WantedStatement)>> =
            BTreeMap::new();
        for (index, found) in self.kept.iter().enumerate() {
            if let Some(place) = &found.place {
                let wanted = asked.entry(&place.source).or_default();
                if let Some(statement) = &place.line_of {
                    wanted.push((index, statement.clone()));
                }
            }
        }
        // bounded: one for each source with a finding.
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        // bounded: KEPT.
        let mut lines: Vec<Option<u32>> = vec![None; self.kept.len()];
        for (source, wanted) in &asked {
            let file = view.address(source).await?;
            let statements: Vec<_> = wanted
                .iter()
                .map(|(_, statement)| statement.clone())
                .collect(); // bounded: KEPT.
            // The issue is right without its line, so a file that can no
            // longer be read only costs the line.
            let found = dataset
                .lines_of(&file, &statements)
                .await
                .unwrap_or_default();
            for ((index, _), line) in wanted.iter().zip(found) {
                lines[*index] = line;
            }
            files.insert((*source).to_owned(), file);
        }
        drop(asked);
        let others = self.others;
        let severity = self.severity.unwrap_or(Severity::Info);
        // bounded: KEPT and the count of the others.
        let mut issues: Vec<_> = self
            .kept
            .into_iter()
            .zip(lines)
            .map(|(found, line)| {
                let location = found.place.as_ref().map(|place| {
                    SourceLocation { file: files[&place.source].clone(), line }
                });
                found.issue(project, location)
            })
            .collect();
        if others > 0 {
            issues.push(Diagnostic::new(
                severity,
                NOT_KEPT,
                format!(
                    "Checking the RDF sources found {} more problems that are \
                     not listed here; the SHACL report in the knowledge graph \
                     has all of them",
                    Grouped(others)
                ),
                project.as_str(),
            ));
        }
        Ok(issues)
    }
}

/// `issues` as SHACL validation results. Two that say the same are one.
// bounded: twelve facts for each of the KEPT findings.
pub(super) fn results(
    project: &NamedNode,
    issues: &[Diagnostic],
) -> Result<Vec<Quad>> {
    let mut written = BTreeSet::new(); // bounded: `issues`.
    let mut quads = Vec::new();
    for issue in issues {
        let id = issue.identity("data-finding", &[project.as_str()])?;
        if written.insert(id.clone().into_string()) {
            quads.extend(
                QualityResult::new(id, issue)
                    .quads(&GraphName::DefaultGraph)?,
            );
        }
    }
    Ok(quads)
}

/// The identity of the run at `revision`, whose report and facts it names.
pub(super) fn report_graph(revision: &NamedNode) -> NamedNode {
    identity("inference-report", &[revision.as_str()])
}
