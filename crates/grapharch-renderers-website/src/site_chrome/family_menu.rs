//! The menu of the repositories beside the project's own (`ga:FamilyMenu`): a
//! list of families, each with its repositories. It opens and closes without
//! JavaScript.
use {
    anyhow::{Context, Result, ensure},
    grapharch_core::validation,
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::{NamedNode, Term},
};

const TITLE: &str = "http://purl.org/dc/terms/title";
const DESCRIPTION: &str = "http://purl.org/dc/terms/description";

/// The most parts of one part.
const MAX_PARTS: usize = 1000;

pub(crate) struct FamilyMenu {
    /// The menu as every page shows it: its links are absolute.
    html:                 String,
    /// The menu in the graph.
    pub(super) iri:       NamedNode,
    /// The name of the owner.
    pub(super) owner:     String,
    /// The families, each with the anchor of its part of the menu.
    // bounded: MAX_PARTS.
    pub(super) families: Vec<(String, String)>,
    /// Whether the repository of the website is in one of the families.
    pub(super) in_family: bool,
}

/// A repository, or a family or module with parts of its own.
struct Part {
    title:       String,
    description: Option<String>,
    order:       u32,
    /// The authority that a family is listed under.
    heading:     Option<String>,
    content:     Content,
}

enum Content {
    Repository { url: String, current: bool },
    // bounded: MAX_PARTS.
    Group(Vec<Part>),
}

impl FamilyMenu {
    pub async fn read(plan: &Plan) -> Result<Option<Self>> {
        let Some(menu) =
            plan.source.optional(&plan.project, "familyMenu").await?
        else {
            return Ok(None);
        };
        let Term::NamedNode(menu) = menu else {
            anyhow::bail!("ga:familyMenu must be an IRI")
        };
        let owner = Part::text(plan, &menu, TITLE)
            .await?
            .with_context(|| format!("{menu} requires dct:title"))?;
        // Families, their modules and the repositories of those.
        let families = Part::parts(plan, &menu, 3).await?;
        Ok(Some(Self {
            html: Self::render(&owner, &families),
            iri: menu,
            owner,
            in_family: families.iter().any(Part::holds_current),
            families: families
                .iter()
                .enumerate()
                .map(|(index, family)| {
                    (family.title.clone(), Self::anchor(index + 1))
                })
                .collect(),
        }))
    }

    fn anchor(position: usize) -> String {
        format!("repository-family-{position}")
    }

    fn render(owner: &str, families: &[Part]) -> String {
        // The reader starts at the family of the website, else at the first.
        let open = families
            .iter()
            .position(Part::holds_current)
            .unwrap_or_default();
        let mut index = 0;
        let mut items = String::new();
        for group in families.chunk_by(|a, b| a.heading == b.heading) {
            let list = group
                .iter()
                .map(|family| {
                    index += 1;
                    family.family_html(&Self::anchor(index), index == open + 1)
                })
                .collect::<String>();
            items += &match &group[0].heading {
                Some(heading) => {
                    format!(
                        "<li><p class=\"family-authority\">{}</p><ul>{list}</\
                         ul></li>",
                        esc(heading)
                    )
                },
                None => list,
            };
        }
        let label = format!("Repositories of {}", esc(owner));
        format!(
            "<details class=\"family-menu\"><summary aria-label=\"{label}\" \
             title=\"{label}\"></summary><nav class=\"family-menu-panel\" \
             aria-label=\"{label}\"><ul>{items}</ul></nav></details>"
        )
    }

    pub fn html(&self) -> &str { &self.html }
}

impl Part {
    async fn text(
        plan: &Plan,
        subject: &NamedNode,
        predicate: &str,
    ) -> Result<Option<String>> {
        match plan
            .source
            .optional_by(subject, &NamedNode::new(predicate)?)
            .await?
        {
            None => Ok(None),
            Some(Term::Literal(text)) => Ok(Some(text.value().to_owned())),
            Some(_) => anyhow::bail!("{subject} {predicate} must be text"),
        }
    }

    /// The parts of `parent` in their order, at most `depth` levels of them.
    async fn parts(
        plan: &Plan,
        parent: &NamedNode,
        depth: usize,
    ) -> Result<Vec<Self>> {
        ensure!(depth > 0, "{parent} is too deep in a family menu");
        let mut nodes = Vec::new(); // bounded: MAX_PARTS.
        let mut rows = plan.source.objects(parent, "menuPart").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                nodes.len() < MAX_PARTS,
                "{parent} has more than {MAX_PARTS} parts"
            );
            let Term::NamedNode(node) = &row["value"] else {
                anyhow::bail!("ga:menuPart must be an IRI")
            };
            nodes.push(node.clone());
        }
        let mut parts = Vec::with_capacity(nodes.len()); // bounded: `nodes`.
        for node in &nodes {
            parts.push(Box::pin(Self::read(plan, node, depth)).await?);
        }
        parts.sort_by_key(|part| part.order);
        Ok(parts)
    }

    async fn read(plan: &Plan, node: &NamedNode, depth: usize) -> Result<Self> {
        let order = plan
            .source
            .optional(node, "order")
            .await?
            .with_context(|| format!("{node} requires ga:order"))?;
        let content = match plan.source.optional(node, "url").await? {
            Some(Term::Literal(url)) => {
                let current = matches!(
                    plan.source.optional(node, "currentEntry").await?,
                    Some(Term::Literal(value)) if value.value() == "true"
                );
                ensure!(
                    ["https://", "http://"]
                        .iter()
                        .any(|scheme| url.value().starts_with(scheme)),
                    "{node} ga:url must be a web address"
                );
                Content::Repository { url: url.value().to_owned(), current }
            },
            Some(_) => anyhow::bail!("{node} ga:url must be a literal"),
            None => Content::Group(Self::parts(plan, node, depth - 1).await?),
        };
        Ok(Self {
            title: Self::text(plan, node, TITLE)
                .await?
                .with_context(|| format!("{node} requires dct:title"))?,
            description: Self::text(plan, node, DESCRIPTION).await?,
            heading: match plan.source.optional(node, "menuHeading").await? {
                None => None,
                Some(Term::Literal(text)) => Some(text.value().to_owned()),
                Some(_) => anyhow::bail!("{node} ga:menuHeading must be text"),
            },
            order: validation::unsigned(&order, "family menu order")?,
            content,
        })
    }

    fn holds_current(&self) -> bool {
        match &self.content {
            Content::Repository { current, .. } => *current,
            Content::Group(parts) => parts.iter().any(Self::holds_current),
        }
    }

    /// One family. The families share a name, so that a browser closes one
    /// when another opens.
    fn family_html(&self, anchor: &str, open: bool) -> String {
        let Content::Group(parts) = &self.content else {
            return self.entry_html();
        };
        format!(
            "<li><details id=\"{anchor}\" \
             name=\"family-menu\"{open}><summary{current}>{title}</\
             summary><div \
             class=\"family-repositories\">{description}{parts}</div></\
             details></li>",
            open = if open { " open" } else { "" },
            current = if self.holds_current() {
                " aria-current=\"true\""
            } else {
                ""
            },
            title = esc(&self.title),
            description = self
                .description
                .as_deref()
                .map(|text| {
                    format!(
                        "<p class=\"family-description\">{}</p>",
                        esc(text)
                    )
                })
                .unwrap_or_default(),
            parts = Self::list_html(parts),
        )
    }

    /// The repositories in one list, then each module with its own.
    fn list_html(parts: &[Self]) -> String {
        let entries = parts
            .iter()
            .filter(|part| matches!(part.content, Content::Repository { .. }))
            .map(Self::entry_html)
            .collect::<String>();
        let entries = if entries.is_empty() {
            entries
        } else {
            format!("<ul>{entries}</ul>")
        };
        let modules = parts
            .iter()
            .filter_map(|part| {
                match &part.content {
                    Content::Group(parts) => {
                        Some(format!(
                            "<p class=\"family-module\">{}</p>{}",
                            esc(&part.title),
                            Self::list_html(parts)
                        ))
                    },
                    Content::Repository { .. } => None,
                }
            })
            .collect::<String>();
        entries + &modules
    }

    fn entry_html(&self) -> String {
        let Content::Repository { url, current } = &self.content else {
            return String::new();
        };
        format!(
            "<li><a href=\"{}\"{}><span \
             class=\"family-repository-title\">{}</span>{}</a></li>",
            esc(url),
            if *current {
                " aria-current=\"true\""
            } else {
                ""
            },
            esc(&self.title),
            self.description
                .as_deref()
                .map(|text| {
                    format!(
                        "<span class=\"family-repository-description\">{}</\
                         span>",
                        esc(text)
                    )
                })
                .unwrap_or_default()
        )
    }
}
