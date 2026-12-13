//! Per-code severities a project declares, so the issues of an upstream
//! vocabulary need not trip a strict build:
//!
//! A project, or the profile of its publication (a site overlay is one),
//! declares them:
//!
//! ```turtle
//! <urn:overlay> a ga:SiteOverlay ; ga:issueSeverity [
//!     ga:issueCode "missing-source-definition" ; ga:issueLevel ga:Info ] .
//! ```
use {
    super::{diagnostics::Severity, view::RevisionView},
    crate::publication::core::namespace::term,
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// Declared severities by issue code.
const OVERRIDE_BUDGET: usize = 256;

/// The severities a project declares for issue codes.
#[derive(Clone, Debug, Default)]
pub(crate) struct SeverityOverrides(
    // bounded: OVERRIDE_BUDGET codes.
    BTreeMap<String, Severity>,
);

impl SeverityOverrides {
    /// The overrides the publication's project and profile declare in
    /// `view`; the profile's take precedence.
    pub(crate) async fn read(
        view: &RevisionView,
        project: &NamedNode,
        profile: &NamedNode,
    ) -> Result<Self> {
        let mut overrides = BTreeMap::new();
        for owner in [project, profile] {
            Self::read_owner(view, owner, &mut overrides).await?;
        }
        Ok(Self(overrides))
    }

    async fn read_owner(
        view: &RevisionView,
        owner: &NamedNode,
        overrides: &mut BTreeMap<String, Severity>,
    ) -> Result<()> {
        let mut entries = view.objects(owner, "issueSeverity").await?;
        while let Some(row) = entries.next().await? {
            ensure!(
                overrides.len() < OVERRIDE_BUDGET,
                "a project declares more than {OVERRIDE_BUDGET} issue \
                 severities"
            );
            // Collection names blank nodes, so every entry is an IRI.
            let Term::NamedNode(entry) = &row["value"] else {
                bail!("ga:issueSeverity must be a resource")
            };
            let code = view.text(entry, "issueCode").await?;
            let severity = match view.optional(entry, "issueLevel").await? {
                Some(Term::NamedNode(node)) => Self::individual(&node)?,
                _ => {
                    bail!(
                        "ga:issueSeverity for {code} must set ga:issueLevel \
                         to ga:Info, ga:Warning or ga:Error"
                    )
                },
            };
            overrides.insert(code, severity);
        }
        Ok(())
    }

    fn individual(node: &NamedNode) -> Result<Severity> {
        for severity in [Severity::Info, Severity::Warning, Severity::Error] {
            if *node == term(Self::term(severity)) {
                return Ok(severity)
            }
        }
        bail!("{node} is not ga:Info, ga:Warning or ga:Error")
    }

    const fn term(severity: Severity) -> &'static str {
        match severity {
            Severity::Info => "Info",
            Severity::Warning => "Warning",
            Severity::Error => "Error",
        }
    }

    /// `issue` with its code's declared severity.
    pub(crate) fn apply(
        &self,
        mut issue: crate::publication::core::diagnostics::Diagnostic,
    ) -> crate::publication::core::diagnostics::Diagnostic {
        issue.severity = self.severity(&issue.code, issue.severity);
        issue
    }

    /// The severity of an issue of `code` that was found as `found`.
    pub(crate) fn severity(&self, code: &str, found: Severity) -> Severity {
        self.0.get(code).copied().unwrap_or(found)
    }
}
