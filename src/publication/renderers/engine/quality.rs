//! Pinned, nonfatal review findings shared by publication formats.
mod evidence;
mod presentation;
pub(in crate::publication::renderers) use evidence::EvidenceIndex;
use {
    crate::publication::core::{
        diagnostics::{Diagnostic, Severity, SourceLocation},
        view::RevisionView,
    },
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
    tokio::io::{AsyncWrite, AsyncWriteExt},
};

pub(in crate::publication::renderers) async fn read(
    view: &RevisionView,
    plan: &NamedNode,
    dataset: &crate::publication::core::dataset::Dataset,
) -> Result<(Vec<Diagnostic>, EvidenceIndex)> {
    let mut rows = view.objects(plan, "diagnostic").await?;
    let mut identities = BTreeMap::new(); // bounded: 1024 diagnostic identities.
    let mut result = Vec::new(); // bounded: 1024 pinned review findings.
    while let Some(row) = rows.next().await? {
        ensure!(
            result.len() < 1024,
            "quality issue budget exceeded"
        );
        let Term::NamedNode(id) = &row["value"] else {
            anyhow::bail!("quality diagnostic must be an IRI")
        };
        let severity: Severity = view.text(id, "severity").await?.parse()?;
        let source_fragment = match view.optional(id, "sourceFragment").await? {
            Some(Term::NamedNode(fragment)) => Some(fragment.into_string()),
            None => None,
            _ => anyhow::bail!("quality source fragment must be an IRI"),
        };
        let mut issue = Diagnostic::new(
            severity,
            view.text(id, "code").await?,
            view.text(id, "message").await?,
            view.text(id, "unresolvedReference").await?,
        );
        issue.source_fragment = source_fragment;
        let literal = |term: Option<Term>, name: &str| {
            match term {
                None => Ok(None),
                Some(Term::Literal(value)) => {
                    Ok(Some(value.value().to_owned()))
                },
                Some(_) => {
                    Err(anyhow::anyhow!(
                        "quality {name} must be a literal"
                    ))
                },
            }
        };
        let file = literal(view.optional(id, "sourceFile").await?, "file")?;
        let line = literal(view.optional(id, "sourceLine").await?, "line")?;
        issue.location = match (file, line) {
            (Some(file), Some(line)) => {
                Some(SourceLocation::line(file, line.parse()?))
            },
            (Some(file), None) => Some(SourceLocation::file(file)),
            (None, _) => None,
        };
        issue.suggestion =
            literal(view.optional(id, "suggestedFix").await?, "fix")?;
        identities.insert(id.clone(), evidence::key(&issue));
        result.push(issue);
    }
    result.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then(a.reference.cmp(&b.reference))
            .then(a.message.cmp(&b.message))
    });
    let evidence =
        EvidenceIndex::read(dataset, view, plan, &identities).await?;
    for issue in &result {
        ensure!(
            issue.code != "competing-source-annotations" ||
                !evidence.get(issue).is_empty(),
            "competing annotation diagnostic has no structured evidence"
        );
    }
    Ok((result, evidence))
}

pub(in crate::publication::renderers) fn inline(
    body: &str,
    subject: &NamedNode,
    fragment: &NamedNode,
    issues: &[Diagnostic],
    evidence: &EvidenceIndex,
) -> String {
    let mut result = String::new();
    for issue in issues.iter().filter(|issue| {
        issue.reference == subject.as_str() &&
            !(matches!(
                issue.code.as_str(),
                "missing-source-label" | "missing-source-definition"
            ) && issue.source_fragment.as_deref() ==
                Some(fragment.as_str()))
    }) {
        result.push_str("> [!WARNING]\n> Source quality review\n>\n");
        let entries = evidence.get(issue);
        if entries.is_empty() {
            for line in issue.message.lines() {
                result.push_str("> ");
                result.push_str(&super::markup::html_escape(line));
                result.push('\n');
            }
        } else {
            result.push_str(&presentation::markdown(entries));
        }
        result.push('\n');
    }
    result.push_str(body);
    result
}

struct Group<'a> {
    code:   String,
    title:  String,
    issues: Vec<&'a Diagnostic>,
}

fn groups(issues: &[Diagnostic]) -> Vec<Group<'_>> {
    // bounded: at most 1024 findings, grouped as references without cloning
    // bodies.
    let mut groups = BTreeMap::<&str, Group<'_>>::new();
    for issue in issues {
        let title = match issue.code.as_str() {
            "competing-source-annotations" => "Competing source annotations",
            "missing-source-definition" => "No description found",
            "missing-source-label" => "No label found",
            "skos-hierarchy-cycle" => "Concept hierarchy cycles",
            "skos-hierarchy-depth" => "Concept hierarchy display depth",
            _ => &issue.code,
        };
        groups
            .entry(&issue.code)
            .or_insert_with(|| {
                Group {
                    code:   issue.code.clone(),
                    title:  title.into(),
                    issues: Vec::new(),
                }
            })
            .issues
            .push(issue);
    }
    groups.into_values().collect()
}

impl Group<'_> {
    fn summary(&self) -> Option<&str> {
        let first = self.issues.first()?;
        (self.issues.len() > 1 &&
            first.message != self.title &&
            self.issues
                .iter()
                .all(|issue| issue.message == first.message))
        .then_some(first.message.as_str())
    }

    fn detail(&self, issue: &Diagnostic) -> bool {
        issue.message != self.title && self.summary().is_none()
    }
}

pub(in crate::publication::renderers) async fn html(
    file: &mut (impl AsyncWrite + Unpin),
    issues: &[Diagnostic],
    evidence: &EvidenceIndex,
) -> Result<()> {
    html_titled(file, issues, "Quality issues", evidence).await
}

pub(in crate::publication::renderers) async fn html_titled(
    file: &mut (impl AsyncWrite + Unpin),
    issues: &[Diagnostic],
    title: &str,
    evidence: &EvidenceIndex,
) -> Result<()> {
    html_heading(file, issues, title, evidence, 2).await
}

pub(in crate::publication::renderers) async fn html_heading(
    file: &mut (impl AsyncWrite + Unpin),
    issues: &[Diagnostic],
    title: &str,
    evidence: &EvidenceIndex,
    level: usize,
) -> Result<()> {
    if issues.is_empty() {
        return Ok(())
    }
    file.write_all(
        format!(
            "<section id=\"quality-issues\">{}<p>Each issue names what was \
             found, where, the fallback the publication used, and how to fix \
             the source. Review findings preserve competing source \
             statements; they are not automatically RDF errors.</p>",
            super::markup::structural_heading(level, title, "quality-issues")
        )
        .as_bytes(),
    )
    .await?;
    for group in groups(issues) {
        let anchor = format!("quality-{}", group.code);
        file.write_all(
            format!(
                "<section class=\"quality-issue-group\" id=\"{}\">{}",
                super::markup::html_escape(&anchor),
                super::markup::structural_heading(
                    level + 1,
                    &group.title,
                    &anchor
                )
            )
            .as_bytes(),
        )
        .await?;
        if let Some(summary) = group.summary() {
            file.write_all(
                format!("<p>{}</p>", super::markup::html_escape(summary))
                    .as_bytes(),
            )
            .await?;
        }
        file.write_all(b"<ul>").await?;
        for issue in &group.issues {
            file.write_all(
                format!(
                    "<li class=\"quality-issue \
                     quality-{}\"><strong>{}</strong>",
                    issue.severity,
                    super::markup::html_escape(&issue.reference)
                )
                .as_bytes(),
            )
            .await?;
            if let Some(location) = &issue.location {
                file.write_all(
                    format!(
                        " <code class=\"quality-location\">{}</code>",
                        super::markup::html_escape(&location.to_string())
                    )
                    .as_bytes(),
                )
                .await?;
            }
            let entries = evidence.get(issue);
            if !entries.is_empty() {
                file.write_all(presentation::html(entries).as_bytes())
                    .await?;
            } else if group.detail(issue) {
                file.write_all(
                    format!(
                        "<p>{}</p>",
                        super::markup::html_escape(&issue.message)
                    )
                    .as_bytes(),
                )
                .await?;
            }
            if let Some(fix) = &issue.suggestion {
                file.write_all(
                    format!(
                        "<p class=\"quality-fix\">Suggested fix: {}</p>",
                        super::markup::html_escape(fix)
                    )
                    .as_bytes(),
                )
                .await?;
            }
            file.write_all(b"</li>").await?;
        }
        file.write_all(b"</ul></section>").await?;
    }
    file.write_all(b"</section>\n").await?;
    Ok(())
}

pub(in crate::publication::renderers) async fn typst(
    file: &mut (impl AsyncWrite + Unpin),
    issues: &[Diagnostic],
    preceding_appendices: u32,
    evidence: &EvidenceIndex,
) -> Result<()> {
    if issues.is_empty() {
        return Ok(())
    }
    file.write_all(
        format!(
            "#pagebreak()\n#[\n#set heading(numbering: \
             \"A.1\")\n#counter(heading).update({preceding_appendices})\n#\
             heading(level: 1)[Quality issues]\n"
        )
        .as_bytes(),
    )
    .await?;
    for group in groups(issues) {
        file.write_all(
            format!(
                "#heading(level: 2, numbering: none)[#text({})]\n",
                super::markup::quote(&group.title)
            )
            .as_bytes(),
        )
        .await?;
        if let Some(summary) = group.summary() {
            file.write_all(
                format!("#text({})\n", super::markup::quote(summary))
                    .as_bytes(),
            )
            .await?;
        }
        for issue in &group.issues {
            file.write_all(
                format!(
                    "#list([{}",
                    super::typst_breaks::Breakable::identifier(
                        &issue.reference
                    )
                    .text()
                )
                .as_bytes(),
            )
            .await?;
            let entries = evidence.get(issue);
            if !entries.is_empty() {
                file.write_all(presentation::typst(entries).as_bytes())
                    .await?;
            } else if group.detail(issue) {
                file.write_all(
                    format!(
                        "#linebreak()#text({})",
                        super::markup::quote(&issue.message)
                    )
                    .as_bytes(),
                )
                .await?;
            }
            file.write_all(b"])\n").await?;
        }
    }
    file.write_all(b"]\n").await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn missing_annotation_groups_explain_the_finding_once()
    -> anyhow::Result<()> {
        let message = "No English or language-neutral description found in \
                       the collected sources.";
        let issues = ["urn:subject:one", "urn:subject:two"].map(|reference| {
            crate::publication::core::diagnostics::Diagnostic::new(
                crate::publication::core::diagnostics::Severity::Info,
                "missing-source-definition",
                message,
                reference,
            )
        });
        let mut html = Vec::new();
        super::html(
            &mut html,
            &issues,
            &super::EvidenceIndex::default(),
        )
        .await?;
        let html = String::from_utf8(html)?;
        assert_eq!(
            html.matches(message).count(),
            1,
            "shared explanation belongs above the resource list"
        );
        for reference in ["urn:subject:one", "urn:subject:two"] {
            assert!(html.contains(reference));
        }
        let mut typst = Vec::new();
        super::typst(
            &mut typst,
            &issues,
            0,
            &super::EvidenceIndex::default(),
        )
        .await?;
        assert_eq!(
            String::from_utf8(typst)?.matches(message).count(),
            1
        );
        Ok(())
    }

    #[test]
    fn source_documentor_callouts_are_not_repeated_by_rendering() {
        let subject = oxrdf::NamedNode::new_unchecked("urn:quality:subject");
        let body = "> [!WARNING]\n> Missing source definition.\n";
        let issue = crate::publication::core::diagnostics::Diagnostic::new(
            crate::publication::core::diagnostics::Severity::Info,
            "missing-source-definition",
            "Missing source definition.",
            subject.as_str(),
        )
        .in_fragment("urn:quality:fragment");
        assert_eq!(
            super::inline(
                body,
                &subject,
                &oxrdf::NamedNode::new_unchecked("urn:quality:fragment"),
                &[issue],
                &super::EvidenceIndex::default()
            ),
            body
        );
    }
}
