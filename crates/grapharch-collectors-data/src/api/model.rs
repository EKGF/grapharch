//! Bounded observations, distinct from publication pages and deployments.
//! What a limit or an unresolvable declaration leaves out is a finding of
//! its API, so an incomplete reference always says that it is one.

use {
    grapharch_core::diagnostics::{Diagnostic, Severity, SourceLocation},
    oxrdf::NamedNode,
};

pub(super) const MAX_OPERATIONS: usize = 4096;
const MAX_PATH_BYTES: usize = 8192;

#[derive(Default)]
pub(super) struct Operation {
    pub method:  String,
    pub path:    String,
    pub summary: String,
    pub detail:  String,
    pub handler: String,
    pub line:    usize,
}

impl Operation {
    pub(super) fn bytes(&self) -> usize {
        self.method.len() +
            self.path.len() +
            self.summary.len() +
            self.detail.len() +
            self.handler.len()
    }
}

/// The metadata one source file may contribute.
pub(super) struct SourceBudget {
    left: usize,
}

impl SourceBudget {
    const BYTES: usize = 32 * 1024 * 1024;
    pub(super) const EXHAUSTED: &'static str =
        "this source declares more than 32 MiB of API metadata";

    pub(super) fn new() -> Self { Self { left: Self::BYTES } }

    /// Reserve `bytes`, unless they no longer fit.
    pub(super) fn take(&mut self, bytes: usize) -> bool {
        match self.left.checked_sub(bytes) {
            Some(left) => {
                self.left = left;
                true
            },
            None => false,
        }
    }
}

/// What reading an API without running it could not settle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Finding {
    /// Source evidence without an effect on the listed operations.
    Note(String),
    /// A declaration whose operations are not listed.
    Omitted(String),
    /// A limit, after which the remaining operations are not listed.
    Limit(String),
}

impl Finding {
    /// Most source text one finding repeats.
    const BYTES: usize = 2048;

    fn clipped(mut self) -> Self {
        let (Self::Note(text) | Self::Omitted(text) | Self::Limit(text)) =
            &mut self;
        if text.len() > Self::BYTES {
            text.truncate(text.floor_char_boundary(Self::BYTES));
            text.push('…');
        }
        self
    }

    pub(super) fn text(&self) -> &str {
        match self {
            Self::Note(text) | Self::Omitted(text) | Self::Limit(text) => text,
        }
    }

    /// Whether the API has operations this reference does not list.
    pub(super) fn omits(&self) -> bool { !matches!(self, Self::Note(_)) }

    /// The quality issue of this finding about the API `about`, declared in
    /// `file`.
    pub(super) fn issue(&self, about: &NamedNode, file: &str) -> Diagnostic {
        let (severity, code) = match self {
            Self::Limit(_) => (Severity::Error, "api-reference-incomplete"),
            _ => (Severity::Warning, "api-static-resolution"),
        };
        let message = match self {
            Self::Limit(limit) => {
                format!(
                    "The API reference of {file} is incomplete: {limit}. The \
                     operations read before this limit are documented."
                )
            },
            _ => self.text().to_owned(),
        };
        Diagnostic::new(severity, code, message, about.as_str())
            .at(SourceLocation::file(file))
            .suggest(
                "Use a statically resolvable declaration or provide an \
                 OpenAPI specification",
            )
    }
}

/// The findings of one API: the first [`Findings::LISTED`], then the first
/// limit and a count of the others.
#[derive(Clone, Default)]
pub(super) struct Findings {
    // bounded: LISTED clipped findings and one limit.
    listed: Vec<Finding>,
    limit:  Option<Finding>,
    more:   usize,
}

impl Findings {
    const LISTED: usize = 512;

    pub(super) fn add(&mut self, finding: Finding) {
        if matches!(finding, Finding::Limit(_)) {
            self.limit.get_or_insert(finding.clipped());
        } else if self.listed.contains(&finding) {
            // Said once.
        } else if self.listed.len() < Self::LISTED {
            self.listed.push(finding.clipped());
        } else {
            self.more += 1;
        }
    }

    pub(super) fn note(&mut self, text: impl Into<String>) {
        self.add(Finding::Note(text.into()));
    }

    pub(super) fn omitted(&mut self, text: impl Into<String>) {
        self.add(Finding::Omitted(text.into()));
    }

    pub(super) fn limit(&mut self, text: impl Into<String>) {
        self.add(Finding::Limit(text.into()));
    }

    pub(super) fn is_limited(&self) -> bool { self.limit.is_some() }

    pub(super) fn extend(&mut self, other: &Self) {
        for finding in other.listed.iter().chain(&other.limit) {
            self.add(finding.clone());
        }
        self.more += other.more;
    }

    /// Every finding, limits first.
    pub(super) fn into_all(self) -> Vec<Finding> {
        let more = (self.more > 0).then(|| {
            Finding::Omitted(format!(
                "{} further declarations could not be resolved",
                self.more
            ))
        });
        self.limit
            .into_iter()
            .chain(self.listed)
            .chain(more)
            .collect() // bounded: LISTED and two more.
    }
}

pub(super) struct Api {
    pub key:        String,
    pub name:       String,
    pub framework:  &'static str,
    pub detail:     String,
    pub operations: Vec<Operation>, /* bounded: MAX_OPERATIONS per API and
                                     * the source budget. */
    pub mounts:     Vec<(String, String)>, /* bounded: include_router calls
                                            * in a capped source. */
    pub findings:   Findings,
}

impl Api {
    pub fn new(key: &str, framework: &'static str) -> Self {
        Self {
            key: key.into(),
            name: key.into(),
            framework,
            detail: String::new(),
            operations: Vec::new(),
            findings: Findings::default(),
            mounts: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.operations.is_empty() &&
            self.mounts.is_empty() &&
            self.findings.listed.is_empty() &&
            self.findings.limit.is_none()
    }

    /// List `operation`, or record why it is not listed.
    pub fn push(
        &mut self,
        mut operation: Operation,
        budget: &mut SourceBudget,
    ) {
        if self.findings.is_limited() {
            return
        }
        operation.method.make_ascii_uppercase();
        let name = format!("{} {}", operation.method, operation.path);
        if operation.path.len() > MAX_PATH_BYTES {
            self.findings.omitted(format!(
                "The path of an operation is longer than {MAX_PATH_BYTES} \
                 bytes: {name}"
            ));
        } else if !operation.path.starts_with('/') {
            self.findings.omitted(format!(
                "The path of an operation does not start with /: {name}"
            ));
        } else if self.operations.iter().any(|op| {
            op.method == operation.method && op.path == operation.path
        }) {
            self.findings.omitted(format!(
                "Declared more than once, of which the first is listed: {name}"
            ));
        } else if self.operations.len() == MAX_OPERATIONS {
            self.findings.limit(format!(
                "This API declares more than {MAX_OPERATIONS} operations"
            ));
        } else if !budget.take(operation.bytes()) {
            self.findings.limit(SourceBudget::EXHAUSTED);
        } else {
            self.operations.push(operation);
        }
    }
}

pub(super) fn method(name: &str) -> bool {
    matches!(
        name,
        "get" |
            "put" |
            "post" |
            "delete" |
            "options" |
            "head" |
            "patch" |
            "trace"
    )
}
