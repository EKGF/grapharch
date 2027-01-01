//! Pinned, nonfatal review findings shared by publication formats.
mod evidence;
mod presentation;
pub use evidence::EvidenceIndex;
use {
    anyhow::{Result, ensure},
    grapharch_core::{
        diagnostics::Diagnostic,
        issue_budget::FURTHER_VALUES,
        issue_kind::IssueKind,
        quality_result::QualityResult,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
    tokio::io::{AsyncWrite, AsyncWriteExt},
};

pub async fn read(
    view: &RevisionView,
    plan: &NamedNode,
    dataset: &grapharch_core::dataset::Dataset,
) -> Result<(Vec<Diagnostic>, EvidenceIndex)> {
    let mut rows = view.objects(plan, "issue").await?;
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
        let issue = QualityResult::read(view, id).await?;
        identities.insert(id.clone(), evidence::key(&issue));
        result.push(issue);
    }
    result.sort_by(Diagnostic::reading_order);
    let evidence =
        EvidenceIndex::read(dataset, view, plan, &identities).await?;
    for issue in &result {
        ensure!(
            issue.code != "competing-source-annotations" ||
                !evidence.get(issue).is_empty() ||
                further_values(issue),
            "competing annotation diagnostic has no structured evidence"
        );
    }
    Ok((result, evidence))
}

/// Whether the publication lists only some of the values of `issue`.
fn further_values(issue: &Diagnostic) -> bool {
    issue.message.ends_with(FURTHER_VALUES)
}

/// The review warnings shown above the fragment, or nothing.
pub fn review(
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
            if further_values(issue) {
                result.push_str(&format!("> {FURTHER_VALUES}\n"));
            }
        }
        result.push('\n');
    }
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
            _ => {
                &IssueKind::for_code(&issue.code)
                    .foreign_title()
                    .unwrap_or_else(|| issue.code.clone())
            },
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
    /// Write the issues as a list; `link` gives the address of the page that
    /// an issue is about.
    async fn write_items(
        &self,
        file: &mut (impl AsyncWrite + Unpin),
        evidence: &EvidenceIndex,
        link: &impl Fn(&Diagnostic) -> Option<String>,
    ) -> Result<()> {
        file.write_all(b"<ul>").await?;
        for issue in &self.issues {
            let about = super::markup::html_escape(&issue.reference);
            let about = match link(issue) {
                Some(href) => {
                    format!(
                        "<a href=\"{}\">{about}</a>",
                        super::markup::html_escape(&href)
                    )
                },
                None => about,
            };
            file.write_all(
                format!(
                    "<li class=\"quality-issue \
                     quality-{}\"><strong>{about}</strong>",
                    issue.severity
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
                if further_values(issue) {
                    file.write_all(
                        format!("<p>{FURTHER_VALUES}</p>").as_bytes(),
                    )
                    .await?;
                }
            } else if self.detail(issue) {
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
        file.write_all(b"</ul>").await?;
        Ok(())
    }

    /// The anchor of the group. The code of a kind from another vocabulary
    /// has characters that an address cannot have.
    fn anchor(&self) -> String {
        let code = self.code.replace(
            |letter: char| !letter.is_ascii_alphanumeric() && letter != '-',
            "-",
        );
        format!("quality-{code}")
    }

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

/// The issues of one kind as a list without a heading. `link` gives the
/// address of the page that an issue is about.
pub async fn html_of_kind(
    file: &mut (impl AsyncWrite + Unpin),
    issues: &[Diagnostic],
    evidence: &EvidenceIndex,
    link: &impl Fn(&Diagnostic) -> Option<String>,
) -> Result<()> {
    for group in groups(issues) {
        if let Some(summary) = group.summary() {
            file.write_all(
                format!("<p>{}</p>", super::markup::html_escape(summary))
                    .as_bytes(),
            )
            .await?;
        }
        group.write_items(file, evidence, link).await?;
    }
    Ok(())
}

pub async fn html(
    file: &mut (impl AsyncWrite + Unpin),
    issues: &[Diagnostic],
    evidence: &EvidenceIndex,
) -> Result<()> {
    html_titled(file, issues, "Quality issues", evidence).await
}

pub async fn html_titled(
    file: &mut (impl AsyncWrite + Unpin),
    issues: &[Diagnostic],
    title: &str,
    evidence: &EvidenceIndex,
) -> Result<()> {
    html_heading(file, issues, title, evidence, 2).await
}

pub async fn html_heading(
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
        let anchor = group.anchor();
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
        group.write_items(file, evidence, &|_| None).await?;
        file.write_all(b"</section>").await?;
    }
    file.write_all(b"</section>\n").await?;
    Ok(())
}

pub async fn typst(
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
                if further_values(issue) {
                    file.write_all(
                        format!("#parbreak()#text({FURTHER_VALUES:?})")
                            .as_bytes(),
                    )
                    .await?;
                }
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
            grapharch_core::diagnostics::Diagnostic::new(
                grapharch_core::diagnostics::Severity::Info,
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
        let issue = grapharch_core::diagnostics::Diagnostic::new(
            grapharch_core::diagnostics::Severity::Info,
            "missing-source-definition",
            "Missing source definition.",
            subject.as_str(),
        )
        .in_fragment("urn:quality:fragment");
        assert_eq!(
            super::review(
                &subject,
                &oxrdf::NamedNode::new_unchecked("urn:quality:fragment"),
                &[issue],
                &super::EvidenceIndex::default()
            ),
            ""
        );
    }
}
