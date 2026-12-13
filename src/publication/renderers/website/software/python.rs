//! Python package and declaration views over the pinned documentation graph.
use {
    crate::publication::{
        core::{namespace::term, view::RevisionView},
        renderers::engine::markup::html_escape as esc,
    },
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
};

#[derive(Default)]
pub(super) struct PackageMetadata {
    requires_python: Option<String>,
    dependencies:    Vec<String>, // bounded: 256 requirements per package.
    scripts:         Vec<(String, String)>, /* bounded: 128 entry points per
                                   * package. */
}

impl PackageMetadata {
    pub(super) async fn read(
        view: &RevisionView,
        package: &NamedNode,
    ) -> Result<Self> {
        let requires_python =
            match view.optional(package, "requiresPython").await? {
                Some(value) => Some(text(&value)?.to_owned()),
                None => None,
            };
        let mut result = Self { requires_python, ..Self::default() };
        let mut rows = view.objects(package, "pythonDependency").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                result.dependencies.len() < 256,
                "Python dependency budget exceeded"
            );
            result.dependencies.push(text(&row["value"])?.to_owned());
        }
        result.dependencies.sort_unstable();
        let scripts = view.pattern(
            &format!("{package} {} ?script", term("pythonScript")),
            0,
        );
        let values = view.pattern(
            &format!(
                "?script {} ?name ; {} ?target",
                term("scriptName"),
                term("scriptTarget")
            ),
            1,
        );
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?name ?target WHERE {{ {scripts} {values} }} \
                 ORDER BY ?name"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                result.scripts.len() < 128,
                "Python script budget exceeded"
            );
            result.scripts.push((
                text(&row["name"])?.to_owned(),
                text(&row["target"])?.to_owned(),
            ));
        }
        Ok(result)
    }

    pub(super) fn render(&self, html: &mut String) {
        if let Some(requirement) = &self.requires_python {
            html.push_str(&format!(
                "<p>Python requirement <code>{}</code></p>",
                esc(requirement)
            ));
        }
        if !self.dependencies.is_empty() {
            html.push_str("<h3>Runtime dependencies</h3><ul>");
            for dependency in &self.dependencies {
                html.push_str(&format!(
                    "<li><code>{}</code></li>",
                    esc(dependency)
                ));
            }
            html.push_str("</ul>");
        }
        if !self.scripts.is_empty() {
            html.push_str("<h3>CLI commands</h3><dl>");
            for (name, target) in &self.scripts {
                html.push_str(&format!(
                    "<dt><code>{}</code></dt><dd><code>{}</code></dd>",
                    esc(name),
                    esc(target)
                ));
            }
            html.push_str("</dl>");
        }
    }
}

fn text(value: &Term) -> Result<&str> {
    match value {
        Term::Literal(value) => Ok(value.value()),
        _ => anyhow::bail!("Python reference metadata must be literal"),
    }
}
