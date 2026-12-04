//! A specification published for an ontology the Data section documents,
//! rendered inside the website: the site header, the Data sidebar with the
//! ontology's page current, the footer, search and theme toggle, and a
//! breadcrumb back to the ontology's page. The standards-style document is
//! the specification renderer's own; its table of contents becomes the
//! page's "On this page" outline.
use {
    super::{
        artifact,
        catalog::Catalog,
        header::Header,
        page_regions::PageRegions,
        project,
        shell,
    },
    crate::publication::{
        render::{markup::html_escape as esc, model::Plan},
        term,
    },
    anyhow::{Context, Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    scraper::{ElementRef, Html, Node, Selector},
    std::collections::BTreeMap,
};

/// The deepest specification table-of-contents level the outline lists:
/// the document's sections and their subsections.
const OUTLINE_DEPTH: usize = 2;

/// The breadcrumb of a specification beneath its ontology's page.
const SPECIFICATION_CRUMB: &str = "Specification";

/// Every integrated specification of the website, by the route of its
/// document, with the Data page of its ontology.
pub(super) struct IntegratedSpecifications(BTreeMap<String, NamedNode>);

impl IntegratedSpecifications {
    pub(super) async fn read(plan: &Plan) -> Result<Self> {
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT ?page ?route WHERE {{ {} }} ORDER BY ?route",
                plan.source.pattern(
                    &format!("?page {} ?route", term("specificationRoute")),
                    0
                )
            ))
            .await?;
        // bounded: one entry per ontology page of the Data section.
        let mut found = BTreeMap::new();
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(page), Term::Literal(route)) =
                (&row["page"], &row["route"])
            else {
                bail!("ga:specificationRoute must give a page a route literal")
            };
            ensure!(
                found
                    .insert(
                        format!("{}index.html", route.value()),
                        page.clone()
                    )
                    .is_none(),
                "two Data pages claim the specification at {}",
                route.value()
            );
        }
        Ok(Self(found))
    }

    /// The ontology page of the specification document at `route`, if it
    /// is integrated.
    pub(super) fn page(&self, route: &str) -> Option<&NamedNode> {
        self.0.get(route)
    }
}

/// One retained specification document and the Data page it belongs to.
pub(super) struct IntegratedSpecification<'a> {
    pub(super) artifact: &'a NamedNode,
    pub(super) route:    &'a str,
    pub(super) page:     &'a NamedNode,
}

impl IntegratedSpecification<'_> {
    /// The specification document as a page of the website.
    pub(super) async fn render(
        &self,
        plan: &Plan,
        catalog: &Catalog,
        header: &Header,
    ) -> Result<String> {
        let bytes = artifact::read(plan, self.artifact).await?;
        let document = Document::parse(std::str::from_utf8(&bytes)?)
            .with_context(|| {
                format!("specification document {} is invalid", self.route)
            })?;
        let prefix = "../".repeat(self.route.matches('/').count());
        let owner = catalog.page(self.page)?;
        let mut breadcrumbs = String::new();
        for ancestor in catalog
            .ancestors(self.page)?
            .into_iter()
            .chain(std::iter::once(owner))
        {
            breadcrumbs.push_str(&format!(
                "<a href=\"{prefix}{}\">{}</a><span \
                 aria-hidden=\"true\">/</span>",
                esc(&ancestor.route),
                esc(&ancestor.title)
            ));
        }
        let navigation = if header.theme.repository() {
            catalog.grouped_navigation(self.page, &prefix)?
        } else {
            catalog.navigation(self.page, &prefix)?
        };
        let body = format!(
            "<div class=\"integrated-specification\"{}>{}</div>",
            document
                .color
                .as_deref()
                .map(|color| {
                    format!(" style=\"--authority-color:{}\"", esc(color))
                })
                .unwrap_or_default(),
            document.body
        );
        shell::render(plan, header, shell::Page {
            home:             false,
            report:           false,
            panels:           &[],
            presentation:     &project::Presentation::default(),
            extra_head:       "",
            title:            &document.title,
            id:               self.page.as_str(),
            navigation_owner: None,
            fragment_count:   0,
            prefix:           &prefix,
            navigation:       &navigation,
            breadcrumb_root:  None,
            breadcrumbs:      &breadcrumbs,
            trail_label:      Some(SPECIFICATION_CRUMB),
            heading:          "",
            body:             &body,
            gallery:          "",
            previous_next:    "",
            outline:          &document.outline,
            hidden:           PageRegions::default(),
            hero_background:  None,
        })
    }
}

/// What the website takes from a rendered specification document.
struct Document {
    title:   String,
    /// The publishing authority's colour, from the document body.
    color:   Option<String>,
    /// The document without its own navigation, search and footer.
    body:    String,
    /// The table of contents as a page outline aside.
    outline: String,
}

impl Document {
    fn parse(html: &str) -> Result<Self> {
        let document = Html::parse_document(html);
        let select = |selector: &str| Selector::parse(selector).unwrap();
        let title = document
            .select(&select("head > title"))
            .next()
            .map(|title| title.text().collect::<String>())
            .filter(|title| !title.trim().is_empty())
            .ok_or_else(|| anyhow::anyhow!("the document has no title"))?;
        let color = document
            .select(&select("body"))
            .next()
            .and_then(|body| body.value().attr("style"))
            .and_then(|style| {
                style
                    .split(';')
                    .find_map(|rule| {
                        rule.trim().strip_prefix("--authority-color:")
                    })
                    .map(|color| color.trim().to_owned())
            });
        let main = document
            .select(&select("main#document"))
            .next()
            .ok_or_else(|| anyhow::anyhow!("the document has no main"))?;
        let mut body = String::new();
        for child in main.children() {
            match child.value() {
                Node::Text(text) => body.push_str(&esc(text)),
                Node::Element(element) => {
                    let own_chrome = matches!(
                        (element.name(), element.id()),
                        ("footer" | "script", _) |
                            ("nav", Some("toc")) |
                            ("dialog", Some("spec-search"))
                    );
                    if !own_chrome {
                        body.push_str(&ElementRef::wrap(child).unwrap().html());
                    }
                },
                _ => {},
            }
        }
        let outline = match main.select(&select("nav#toc > ol")).next() {
            Some(list) => Self::outline(list),
            None => String::new(),
        };
        Ok(Self { title, color, body, outline })
    }

    /// The outline aside of the table of contents, to `OUTLINE_DEPTH`.
    fn outline(list: ElementRef<'_>) -> String {
        let mut links = String::new();
        Self::entries(list, 1, &mut links);
        if links.is_empty() {
            return links;
        }
        format!(
            "<aside class=\"page-outline\"><nav aria-label=\"On this \
             page\"><strong>On this page</strong>{links}</nav></aside>"
        )
    }

    /// An outline label whose text is an IRI, as for a term without a
    /// prefix, shortened to its local name; the title keeps the IRI.
    fn short(label: &str) -> String {
        let (number, text) = match label.split_once(' ') {
            Some((number, text))
                if number.trim_end_matches('.').split('.').all(|part| {
                    !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())
                }) =>
            {
                (Some(number), text)
            },
            _ => (None, label),
        };
        if !(text.starts_with("https://") || text.starts_with("http://")) {
            return label.to_owned();
        }
        let local = text
            .trim_end_matches(['/', '#'])
            .rsplit(['/', '#'])
            .next()
            .filter(|local| !local.is_empty())
            .unwrap_or(text);
        match number {
            Some(number) => format!("{number} {local}"),
            None => local.to_owned(),
        }
    }

    fn entries(list: ElementRef<'_>, depth: usize, links: &mut String) {
        for item in list.children().filter_map(ElementRef::wrap) {
            if item.value().name() != "li" {
                continue;
            }
            for child in item.children().filter_map(ElementRef::wrap) {
                match child.value().name() {
                    "a" => {
                        let Some(href) = child.value().attr("href") else {
                            continue;
                        };
                        let label = child
                            .text()
                            .collect::<String>()
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        links.push_str(&format!(
                            "<a class=\"depth-{}\" href=\"{}\" \
                             title=\"{}\">{}</a>",
                            depth + 1,
                            esc(href),
                            esc(&label),
                            esc(&Self::short(&label))
                        ));
                    },
                    "ol" if depth < OUTLINE_DEPTH => {
                        Self::entries(child, depth + 1, links);
                    },
                    _ => {},
                }
            }
        }
    }
}
