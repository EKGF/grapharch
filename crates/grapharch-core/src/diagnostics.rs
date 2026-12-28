//! Machine-readable publication diagnostics: typed quality issues.
use {
    anyhow::{Result, bail},
    serde::{Deserialize, Serialize},
    std::{cmp::Ordering, fmt, str::FromStr},
};

/// Diagnostic importance, independent of the build policy. Ordered from
/// least to most severe, so a strict threshold compares directly.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Informational observation.
    Info,
    /// Content rendered with a fallback; the publication is complete.
    Warning,
    /// Content was skipped or is wrong; the publication is incomplete.
    Error,
}

impl Severity {
    /// The lowercase name used on the command line and in the KG.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// The SHACL severity a validation result states: `sh:Info`,
    /// `sh:Warning` or, for an error, `sh:Violation`.
    pub fn shacl(self) -> oxrdf::NamedNode {
        crate::namespace::shacl(match self {
            Self::Info => "Info",
            Self::Warning => "Warning",
            Self::Error => "Violation",
        })
    }

    /// The severity of a validation result that states `node`.
    pub fn from_shacl(node: &oxrdf::NamedNode) -> Result<Self> {
        for severity in [Self::Info, Self::Warning, Self::Error] {
            if *node == severity.shacl() {
                return Ok(severity);
            }
        }
        bail!("{node} is not sh:Info, sh:Warning or sh:Violation")
    }

    /// GraphArch's own term for the severity, which a project declares and a
    /// count of issues states.
    pub fn level(self) -> oxrdf::NamedNode {
        crate::namespace::term(match self {
            Self::Info => "Info",
            Self::Warning => "Warning",
            Self::Error => "Error",
        })
    }

    /// The severity whose [`Self::level`] is `node`.
    pub fn from_level(node: &oxrdf::NamedNode) -> Result<Self> {
        for severity in [Self::Info, Self::Warning, Self::Error] {
            if *node == severity.level() {
                return Ok(severity);
            }
        }
        bail!("{node} is not ga:Info, ga:Warning or ga:Error")
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Severity {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "info" => Ok(Self::Info),
            "warning" => Ok(Self::Warning),
            "error" => Ok(Self::Error),
            other => {
                bail!("severity must be info, warning or error, not {other}")
            },
        }
    }
}

/// Where in a source file an issue was observed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLocation {
    /// Source file, relative to the source root where known.
    pub file: String,
    /// One-based line, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

impl SourceLocation {
    /// A whole source file.
    pub fn file(file: impl Into<String>) -> Self {
        Self { file: file.into(), line: None }
    }

    /// One line of a source file.
    pub fn line(file: impl Into<String>, line: u32) -> Self {
        Self { file: file.into(), line: Some(line) }
    }
}

impl fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}:{line}", self.file),
            None => f.write_str(&self.file),
        }
    }
}

/// How many issues of one kind and severity a report counts without listing
/// them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnlistedIssues {
    /// The severity of these issues.
    pub severity: Severity,
    /// The code of their kind.
    pub code:     String,
    /// How many there are.
    pub count:    usize,
}

/// A number with a comma between each three digits, as `3,412`.
#[derive(Clone, Copy, Debug)]
pub struct Grouped(pub usize);

impl fmt::Display for Grouped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.0.to_string();
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                f.write_str(",")?;
            }
            write!(f, "{digit}")?;
        }
        Ok(())
    }
}

/// A typed quality issue: what went wrong, where, and how to fix it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// Importance of this diagnostic.
    pub severity:        Severity,
    /// Stable category for tools and editor integrations.
    pub code:            String,
    /// Human-readable explanation, including the fallback applied.
    pub message:         String,
    /// Native reference associated with the issue.
    pub reference:       String,
    /// Identified fragment containing the issue, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_fragment: Option<String>,
    /// Source file and line, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location:        Option<SourceLocation>,
    /// How to fix the source, when a fix is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion:      Option<String>,
    /// The issues that this one stands for, when a report has more issues
    /// than it lists.
    // bounded: the kinds an issue shortlist counts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unlisted:        Vec<UnlistedIssues>,
}

impl Diagnostic {
    /// An issue about `reference`.
    pub fn new(
        severity: Severity,
        code: impl Into<String>,
        message: impl Into<String>,
        reference: impl Into<String>,
    ) -> Self {
        Self {
            severity,
            code: code.into(),
            message: message.into(),
            reference: reference.into(),
            source_fragment: None,
            location: None,
            suggestion: None,
            unlisted: Vec::new(),
        }
    }

    /// The fragment that contains the issue.
    pub fn in_fragment(mut self, fragment: impl Into<String>) -> Self {
        self.source_fragment = Some(fragment.into());
        self
    }

    /// The source file and line of the issue.
    pub fn at(mut self, location: SourceLocation) -> Self {
        self.location = Some(location);
        self
    }

    /// The order in which a reader meets issues: the most severe first, then
    /// by kind, and those of one kind by the place they are at. A reference
    /// only orders what is at the same place: it is often an identifier that
    /// GraphArch made up.
    pub fn reading_order(&self, other: &Self) -> Ordering {
        other
            .severity
            .cmp(&self.severity)
            .then_with(|| self.code.cmp(&other.code))
            .then_with(|| self.place().cmp(&other.place()))
            .then_with(|| self.message.cmp(&other.message))
            .then_with(|| self.reference.cmp(&other.reference))
    }

    fn place(&self) -> Option<(&str, Option<u32>)> {
        self.location
            .as_ref()
            .map(|location| (location.file.as_str(), location.line))
    }

    /// How to fix the source.
    pub fn suggest(mut self, fix: impl Into<String>) -> Self {
        self.suggestion = Some(fix.into());
        self
    }

    /// The issues this one stands for.
    pub fn standing_for(mut self, unlisted: Vec<UnlistedIssues>) -> Self {
        self.unlisted = unlisted;
        self
    }

    /// Whether this issue only counts others.
    pub fn is_summary(&self) -> bool { !self.unlisted.is_empty() }

    /// The place, the message and the suggestion, without the kind.
    pub fn detail(&self) -> String {
        let place = match &self.location {
            Some(location) => format!("{location}: "),
            None if self.reference.is_empty() => String::new(),
            None => format!("[{}] ", self.reference),
        };
        let suggestion = self
            .suggestion
            .as_ref()
            .map_or_else(String::new, |fix| format!(" ({fix})"));
        format!("{place}{}{suggestion}", self.message)
    }

    /// The identifier of kind `kind` for this issue, as `scope` observed it.
    /// All that the issue says counts: issues that differ, if only in their
    /// place, have different identifiers, and the same issue has one.
    pub fn identity(
        &self,
        kind: &str,
        scope: &[&str],
    ) -> Result<oxrdf::NamedNode> {
        let content = serde_json::to_string(self)?;
        Ok(crate::dataset::identity(
            kind,
            &[scope, &[content.as_str()]].concat(),
        ))
    }

    /// The error a fail-fast build stops with.
    pub fn failure(&self) -> anyhow::Error { anyhow::anyhow!("{self}") }

    /// A documentation fragment usable by HTML, PDF, and diagnostic renderers.
    pub fn markdown(&self) -> String {
        let literal = |value: &str| {
            value
                .lines()
                .map(|line| format!("    {line}\n"))
                .collect::<String>()
        };
        let mut markdown = format!(
            "Diagnostic \
             ({:?})\n\nCode:\n\n{}\nMessage:\n\n{}\nReference:\n\n{}",
            self.severity,
            literal(&self.code),
            literal(&self.message),
            literal(&self.reference)
        );
        if let Some(location) = &self.location {
            markdown.push_str(&format!(
                "\nLocation:\n\n{}",
                literal(&location.to_string())
            ));
        }
        if let Some(suggestion) = &self.suggestion {
            markdown.push_str(&format!(
                "\nSuggested fix:\n\n{}",
                literal(suggestion)
            ));
        }
        markdown
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {}: {}",
            self.severity,
            self.code,
            self.detail()
        )
    }
}

/// The source and pinned input against which a stage diagnostic was observed.
pub struct SourceContext<'a> {
    pub project:        &'a str,
    pub processor:      &'a str,
    pub source:         &'a str,
    pub stage:          &'a str,
    pub input_revision: Option<&'a oxrdf::NamedNode>,
}

pub async fn record(
    dataset: &super::dataset::Dataset,
    source_context: &SourceContext<'_>,
    diagnostic: Diagnostic,
) -> anyhow::Result<()> {
    use {
        super::{
            dataset::identity,
            diagnostic_graph::{Context, quads},
        },
        crate::namespace::{RDF_TYPE, term},
        oxrdf::{Literal, NamedNode, Quad, Term},
    };
    let &SourceContext { project, processor, source, stage, input_revision } =
        source_context;
    let graph = NamedNode::new_unchecked("urn:grapharch:diagnostics");
    let revision = match input_revision {
        Some(revision) => (*revision).clone(),
        None => dataset.snapshot_for(project).await?,
    };
    // The same issue of the same content always has the same name.
    let id = identity("operation", &[
        project,
        processor,
        source,
        stage,
        revision.as_str(),
        &format!("{diagnostic:?}"),
    ]);
    let job = id
        .as_str()
        .rsplit(':')
        .next()
        .unwrap_or_default()
        .to_owned();
    let context = Context {
        graph: graph.clone(),
        id,
        project: NamedNode::new(project)?,
        processor: NamedNode::new(processor)?,
        source: source.into(),
        about: identity("source-artifact", &[project, processor, source]),
        revision,
    };
    let status = if matches!(diagnostic.severity, Severity::Error) {
        "failed"
    } else {
        "completed-with-diagnostics"
    };
    let mut data = quads(&context, &job, &[diagnostic])?;
    let fields: [(NamedNode, Term); 6] = [
        (
            NamedNode::new_unchecked(RDF_TYPE),
            term("Operation").into(),
        ),
        (term("project"), context.project.clone().into()),
        (
            term("source"),
            Literal::new_simple_literal(source).into(),
        ),
        (
            term("processor"),
            context.processor.clone().into(),
        ),
        (
            term("stage"),
            Literal::new_simple_literal(stage).into(),
        ),
        (
            term("status"),
            Literal::new_simple_literal(status).into(),
        ),
    ];
    for (predicate, object) in fields {
        data.push(Quad::new(
            context.id.clone(),
            predicate,
            object,
            graph.clone(),
        ));
    }
    dataset
        .run(move |store| {
            store.transaction::<_, std::io::Error>(|mut transaction| {
                for quad in &data {
                    transaction.insert(quad.as_ref())?;
                }
                Ok(())
            })?;
            Ok(())
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issues_of_one_kind_are_in_the_order_of_their_places() {
        let issue = |severity, reference: &str, file: &str, line| {
            Diagnostic::new(severity, "code", "message", reference)
                .at(SourceLocation::line(file, line))
        };
        // The references are in another order.
        let mut issues = [
            issue(Severity::Info, "urn:grapharch:a", "a.md", 1),
            issue(Severity::Warning, "urn:grapharch:b", "b.md", 10),
            issue(Severity::Warning, "urn:grapharch:c", "b.md", 9),
            issue(Severity::Warning, "urn:grapharch:d", "a.md", 20),
        ];
        issues.sort_by(Diagnostic::reading_order);
        assert_eq!(
            issues.map(|issue| issue.location.unwrap().to_string()),
            ["a.md:20", "b.md:9", "b.md:10", "a.md:1"]
        );
    }

    #[test]
    fn issues_that_differ_have_different_identifiers() {
        let issue =
            Diagnostic::new(Severity::Warning, "code", "message", "reference")
                .at(SourceLocation::line("a.py", 2))
                .suggest("Rename it");
        let differing = [
            issue.clone(),
            Diagnostic { severity: Severity::Error, ..issue.clone() },
            Diagnostic { code: "other".into(), ..issue.clone() },
            Diagnostic { message: "other".into(), ..issue.clone() },
            Diagnostic { reference: "other".into(), ..issue.clone() },
            issue.clone().in_fragment("urn:example:fragment"),
            issue.clone().at(SourceLocation::line("a.py", 3)),
            issue.clone().at(SourceLocation::file("a.py")),
            issue.clone().suggest("Remove it"),
            issue.clone().standing_for(vec![UnlistedIssues {
                severity: Severity::Info,
                code:     "code".into(),
                count:    2,
            }]),
        ];
        let identify =
            |issue: &Diagnostic| issue.identity("issue", &["scope"]).unwrap();
        let identifiers: std::collections::BTreeSet<_> =
            differing.iter().map(identify).collect();
        assert_eq!(identifiers.len(), differing.len());
        assert_eq!(identify(&issue), identify(&issue.clone()));
    }

    #[test]
    fn diagnostic_fragments_preserve_untrusted_messages_as_literal_text() {
        let diagnostic = Diagnostic::new(
            Severity::Error,
            "parse-failed",
            "<script>unsafe()</script>\n```\n# injected heading",
            "`<source>`",
        );
        let markdown = diagnostic.markdown();
        assert!(markdown.contains("    <script>unsafe()</script>"));
        assert!(markdown.contains("    # injected heading"));
        assert!(markdown.contains("    `<source>`"));
    }
}
