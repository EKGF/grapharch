//! The first page of the Quality chapter.
use {
    super::kinds::Kind,
    crate::chapter_issues::ChapterIssues,
    grapharch_core::{
        dataset::reasoning::DataCheck,
        diagnostics::{Diagnostic, Grouped, Severity},
    },
    grapharch_render_engine::markup::{html_escape as esc, structural_heading},
};

const SEVERITIES: [(Severity, &str, &str); 3] = [
    (Severity::Error, "error", "errors"),
    (Severity::Warning, "warning", "warnings"),
    (Severity::Info, "note", "notes"),
];

/// Kinds of issue that say that the data was not checked.
const NOT_CHECKED: [&str; 2] =
    ["inference-failed", "inference-out-of-resources"];

pub(super) struct Overview<'a> {
    pub(super) check:    Option<&'a DataCheck>,
    pub(super) issues:   &'a [Diagnostic],
    pub(super) kinds:    &'a [Kind],
    pub(super) chapters: &'a ChapterIssues,
}

fn count(number: usize, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        Grouped(number),
        if number == 1 { one } else { many }
    )
}

impl Overview<'_> {
    pub(super) fn html(&self) -> String {
        let mut html = structural_heading(1, "Quality", "quality");
        html.push_str(&self.summary());
        html.push_str(&structural_heading(
            2,
            "Data checks",
            "data-checks",
        ));
        html.push_str(&self.data_checks());
        if !self.issues.is_empty() {
            html.push_str(&structural_heading(2, "By kind", "by-kind"));
            html.push_str(&self.by_kind());
            html.push_str(&structural_heading(2, "By chapter", "by-chapter"));
            html.push_str(&self.by_chapter());
        }
        format!("<section class=\"quality-overview\">{html}</section>")
    }

    fn summary(&self) -> String {
        if self.issues.is_empty() {
            return "<p>No issues were found.</p>".into();
        }
        let counts: Vec<_> = SEVERITIES
            .iter()
            .filter_map(|(severity, one, many)| {
                let number = self
                    .issues
                    .iter()
                    .filter(|issue| issue.severity == *severity)
                    .count();
                (number > 0).then(|| {
                    format!(
                        "<li class=\"quality-{severity}\">{}</li>",
                        count(number, one, many)
                    )
                })
            })
            .collect(); // bounded: three.
        format!(
            "<ul class=\"quality-counts\">{}</ul>",
            counts.concat()
        )
    }

    fn data_checks(&self) -> String {
        if self
            .issues
            .iter()
            .any(|issue| NOT_CHECKED.contains(&issue.code.as_str()))
        {
            return "<p>The RDF data was <strong>not checked</strong>: the \
                    check did not finish. The issues below say why.</p>"
                .into();
        }
        let Some(check) = self.check else {
            return "<p>No RDF data was checked: there is none, or the project \
                    turns the check off.</p>"
                .into();
        };
        let number = |value: u64| {
            Grouped(usize::try_from(value).unwrap_or(usize::MAX)).to_string()
        };
        format!(
            "<p>All RDF data was checked together, with every rule of OWL 2 \
             RL and the SHACL shapes in the sources.</p><table><tbody><tr><th \
             scope=\"row\">RDF sources</th><td>{}</td></tr><tr><th \
             scope=\"row\">Stated facts</th><td>{}</td></tr><tr><th \
             scope=\"row\">Derived facts</th><td>{}</td></tr><tr><th \
             scope=\"row\">Checked with</th><td>inference-engine \
             {}</td></tr></tbody></table>",
            number(check.sources),
            number(check.stated),
            number(check.derived),
            esc(&check.engine)
        )
    }

    fn by_kind(&self) -> String {
        let rows: String = self
            .kinds
            .iter()
            .map(|kind| {
                format!(
                    "<tr class=\"quality-{0}\"><td><a \
                     href=\"./{1}.html\">{2}</a></td><td>{0}</td><td>{3}</\
                     td></tr>",
                    kind.severity,
                    esc(&kind.slug),
                    esc(&kind.definition.title),
                    Grouped(kind.issues.len())
                )
            })
            .collect();
        format!(
            "<table><thead><tr><th scope=\"col\">Kind</th><th \
             scope=\"col\">Severity</th><th \
             scope=\"col\">Issues</th></tr></thead><tbody>{rows}</tbody></\
             table>"
        )
    }

    fn by_chapter(&self) -> String {
        let rows: String = self
            .chapters
            .counts()
            .map(|(label, slug, number)| {
                format!(
                    "<tr><td><a href=\"./{}.html\">{}</a></td><td>{}</td></tr>",
                    esc(slug),
                    esc(label),
                    Grouped(number)
                )
            })
            .collect();
        format!(
            "<table><thead><tr><th scope=\"col\">Chapter</th><th \
             scope=\"col\">Issues</th></tr></thead><tbody>{rows}</tbody></\
             table><p><a href=\"./quality-issues.html\">All issues on one \
             page</a></p>"
        )
    }
}
