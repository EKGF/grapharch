//! The issues of a website by kind.
use {
    grapharch_core::{
        diagnostics::{Diagnostic, Severity},
        issue_kind::{IssueKind, KindDefinition},
    },
    oxrdf::NamedNode,
};

/// One kind of issue with a page of its own.
pub(super) struct Kind {
    pub(super) code:       String,
    pub(super) iri:        NamedNode,
    pub(super) definition: KindDefinition,
    /// The severity of its worst issue.
    pub(super) severity:   Severity,
    /// The name of its page, without `.html`.
    pub(super) slug:       String,
    // bounded: the publication's quality issue budget.
    pub(super) issues:     Vec<Diagnostic>,
}

impl Kind {
    /// The kinds of `issues`, the most severe first, then by title.
    pub(super) fn all(issues: &[Diagnostic]) -> Vec<Self> {
        let mut kinds: Vec<Self> = Vec::new(); // bounded: `issues`.
        for issue in issues {
            if let Some(kind) =
                kinds.iter_mut().find(|kind| kind.code == issue.code)
            {
                kind.severity = kind.severity.max(issue.severity);
                kind.issues.push(issue.clone());
                continue;
            }
            let kind = IssueKind::for_code(&issue.code);
            kinds.push(Self {
                code:       issue.code.clone(),
                iri:        kind.iri().clone(),
                definition: kind.definition(),
                severity:   issue.severity,
                slug:       String::new(),
                issues:     vec![issue.clone()],
            });
        }
        kinds.sort_by(|a, b| {
            b.severity
                .cmp(&a.severity)
                .then_with(|| a.definition.title.cmp(&b.definition.title))
                .then_with(|| a.code.cmp(&b.code))
        });
        for index in 0..kinds.len() {
            let base = format!(
                "quality-issues-of-{}",
                grapharch_core::page::slug(&kinds[index].code)
                    .trim_matches('-')
            );
            let mut slug = base.clone();
            let mut number = 1;
            while kinds[..index].iter().any(|kind| kind.slug == slug) {
                number += 1;
                slug = format!("{base}-{number}");
            }
            kinds[index].slug = slug;
        }
        kinds
    }
}
