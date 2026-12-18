//! What the title page of a website's companion PDF says about the documented
//! software, read from the pinned graph: the shared project description as
//! the subtitle, and its version and last-modified date.
use {
    anyhow::{Result, bail},
    grapharch_core::rfc3339::Rfc3339,
    grapharch_render_engine::{markup::quote, model::Plan},
    oxrdf::{NamedNode, Term},
};

const DOAP: &str = "http://usefulinc.com/ns/doap#";
const SCHEMA: &str = "https://schema.org/";

fn predicate(namespace: &str, local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{namespace}{local}"))
}

/// The software facts a companion PDF's title page shows.
#[derive(Default)]
pub struct SoftwareCover {
    description: Option<String>,
    version:     Option<String>,
    modified:    Option<jiff::civil::Date>,
}

impl SoftwareCover {
    /// The facts of the project's software, for a website plan; none for
    /// other publications or a project without repository facts.
    pub async fn read(plan: &Plan) -> Result<Self> {
        if plan.renderer != grapharch_core::definitions::Renderer::Website {
            return Ok(Self::default());
        }
        let view = &plan.source;
        let Some(software) =
            view.optional(&plan.project, "softwareProject").await?
        else {
            return Ok(Self {
                description:
                    grapharch_render_engine::project_description::ProjectDescription::read(plan)
                        .await?
                        .map(|description| description.as_str().to_owned()),
                ..Self::default()
            });
        };
        let Term::NamedNode(software) = software else {
            bail!("softwareProject must be an IRI")
        };
        let literal =
            |term: Option<Term>, what: &str| -> Result<Option<String>> {
                match term {
                    None => Ok(None),
                    Some(Term::Literal(value)) => {
                        Ok(Some(value.value().to_owned()))
                    },
                    Some(_) => bail!("software {what} must be a literal"),
                }
            };
        let description =
            grapharch_render_engine::project_description::ProjectDescription::read(plan)
                .await?
                .map(|description| description.as_str().to_owned());
        let mut version = literal(
            view.optional_by(&software, &predicate(SCHEMA, "softwareVersion"))
                .await?,
            "version",
        )?;
        let mut modified = None;
        if let Some(Term::NamedNode(repository)) = view
            .optional_by(&software, &predicate(DOAP, "repository"))
            .await?
        {
            if version.is_none() {
                version = literal(
                    view.optional(&repository, "latestTag").await?,
                    "latest tag",
                )?;
            }
            if let Some(date) = literal(
                view.optional_by(
                    &repository,
                    &predicate(SCHEMA, "dateModified"),
                )
                .await?,
                "modification date",
            )? {
                modified = Some(
                    jiff::ZonedDateTime::parse_rfc3339(&date)
                        .map_err(|error| {
                            anyhow::anyhow!(
                                "repository dateModified {date:?}: {error}"
                            )
                        })?
                        .date(),
                );
            }
        }
        Ok(Self { description, version, modified })
    }

    /// The subtitle markup, when the software has a description.
    pub fn subtitle(&self) -> Option<String> {
        self.description
            .as_ref()
            .map(|description| format!("#text({})", quote(description)))
    }

    /// Small release lines: the version unless the target declares one, and
    /// the date of the documented commit.
    pub fn release(&self, declared_version: bool) -> String {
        let mut lines = Vec::new(); // bounded: two lines.
        if !declared_version && let Some(version) = &self.version {
            lines.push(format!("Version {version}"));
        }
        if let Some(modified) = self.modified {
            lines.push(format!(
                "Last modified {}",
                modified.strftime("%-d %B %Y")
            ));
        }
        lines
            .into_iter()
            .map(|line| {
                format!(
                    "#block(above: 5pt)[#text(size: 8pt, fill: \
                     ga-muted)[#text({})]]\n",
                    quote(&line)
                )
            })
            .collect()
    }
}
