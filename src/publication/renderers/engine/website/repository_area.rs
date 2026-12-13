//! Canonical repository reports consume only retained, selected source content.
use {
    super::{
        catalog::Catalog,
        header::Header,
        markdown,
        project,
        shell,
        software::Software,
    },
    crate::publication::{
        core::{namespace::term, repository::topic::Topic},
        renderers::engine::{
            content::Entries,
            markup::html_escape as esc,
            model::Plan,
        },
    },
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
    std::{collections::BTreeMap, path::Path},
};

mod authored;
mod overview;
mod people;

pub(super) struct Area {
    // bounded: at most 17 conventional documents, each source <=256 KiB.
    resources: BTreeMap<String, Topic>,
    // bounded: four canonical topics, each at most 1 MiB.
    bodies:    BTreeMap<Topic, String>,
}
impl Area {
    pub(super) async fn read(
        plan: &Plan,
        catalog: &mut Catalog,
        software: &Software,
    ) -> Result<Self> {
        let mut resources = BTreeMap::new();
        for license in &software.licenses {
            resources.insert(license.url.clone(), Topic::Licensing);
        }
        if let Some(guide) = &software.contributing {
            resources.insert(guide.url.clone(), Topic::Contributing);
        }
        ensure!(
            resources.len() <= 17,
            "repository documents exceed budget"
        );
        let mut area = Self { resources, bodies: BTreeMap::new() };
        authored::read(&mut area, plan, catalog).await?;
        for page in catalog.pages.values_mut() {
            if area.resources.contains_key(&page.route) {
                page.hidden = true;
                page.noindex = true;
            }
        }
        let mut entries = Entries::new(plan).await?;
        let mut current = None;
        // bounded: concatenate one selected source page, at most 1 MiB.
        let mut body = String::new();
        while let Some(entry) = entries.next(plan).await? {
            let owner = catalog.owner(&entry.fragment)?;
            if current.as_ref().is_some_and(|previous| previous != &owner) {
                area.retain_page(catalog, current.as_ref().unwrap(), &body)?;
                body.clear();
            }
            current = Some(owner.clone());
            if area.resources.contains_key(&catalog.page(&owner)?.route) {
                ensure!(
                    body.len() + entry.body.len() <= 1024 * 1024,
                    "repository source page exceeds 1 MiB content budget"
                );
                body.push_str(&entry.body);
            }
        }
        if let Some(owner) = current {
            area.retain_page(catalog, &owner, &body)?;
        }
        people::add(
            plan,
            &mut area,
            software.forge().map(|(_, url)| url),
        )
        .await?;
        if let Some(home) =
            catalog.pages.values().find(|page| page.route.is_empty())
        {
            let view = &plan.source;
            let query = format!(
                "SELECT ?topic ?body WHERE {{ {} {} {} }}",
                view.pattern(
                    &format!("{} {} ?part", home.id, term("repositorySection")),
                    0
                ),
                view.pattern(
                    &format!("?part {} ?topic", term("repositoryTopic")),
                    1
                ),
                view.pattern(&format!("?part {} ?body", term("body")), 2)
            );
            let mut rows = plan.dataset.select(query).await?;
            let mut count = 0;
            while let Some(row) = rows.next().await? {
                count += 1;
                ensure!(
                    count <= 64,
                    "README repository sections exceed budget"
                );
                let (Term::NamedNode(topic), Term::Literal(body)) =
                    (&row["topic"], &row["body"])
                else {
                    anyhow::bail!(
                        "repository section must have an IRI topic and \
                         literal body"
                    )
                };
                let topic = Topic::ALL
                    .into_iter()
                    .find(|candidate| term(candidate.term()) == *topic)
                    .ok_or_else(|| {
                        anyhow::anyhow!("unsupported repository topic {topic}")
                    })?;
                let mut page = home.clone();
                page.route = topic.route();
                let html = markdown::render(
                    strip_title(body.value()),
                    &page,
                    catalog,
                    false,
                )?
                .html;
                area.append(topic, &html)?;
            }
        }
        ensure!(
            !catalog.pages.values().any(|page| page.route == Self::ROUTE),
            "authored route collides with the repository overview: {}",
            Self::ROUTE
        );
        for topic in Topic::ALL {
            ensure!(
                !catalog
                    .pages
                    .values()
                    .any(|page| page.route == topic.route()),
                "authored route collides with canonical repository page: {}",
                topic.route()
            );
        }
        Ok(area)
    }

    fn retain_page(
        &mut self,
        catalog: &Catalog,
        owner: &NamedNode,
        source: &str,
    ) -> Result<()> {
        let page = catalog.page(owner)?;
        let Some(topic) = self.resources.get(&page.route).copied() else {
            return Ok(())
        };
        let mut canonical = page.clone();
        canonical.route = topic.route();
        let body =
            markdown::render(strip_title(source), &canonical, catalog, false)?
                .html;
        let heading = if topic == Topic::Licensing {
            format!("<h2>{}</h2>", esc(&page.source))
        } else if let Some(anchor) = authored::biography(&page.route, topic) {
            format!(
                "<h2 id=\"{}\">{}</h2>",
                esc(anchor),
                esc(&page.title)
            )
        } else {
            String::new()
        };
        if topic == Topic::Authors && heading.is_empty() {
            let existing = self.bodies.remove(&topic).unwrap_or_default();
            self.append(topic, &format!("{body}{existing}"))
        } else {
            self.append(topic, &format!("{heading}{body}"))
        }
    }

    fn append(&mut self, topic: Topic, body: &str) -> Result<()> {
        let output = self.bodies.entry(topic).or_default();
        ensure!(
            output.len() + body.len() <= 1024 * 1024,
            "repository topic exceeds 1 MiB content budget"
        );
        output.push_str(body);
        Ok(())
    }

    /// Whether the page is the repository overview or one of its topics.
    pub(super) fn contains(plan: &Plan, id: &str) -> bool {
        Self::topic(plan, id).is_some() ||
            Self::overview_id(plan).as_str() == id ||
            Self::is_quality_report(plan, id)
    }

    /// Whether the page is the quality-issues report, which belongs to the
    /// Repository chapter.
    pub(super) fn is_quality_report(plan: &Plan, id: &str) -> bool {
        crate::publication::core::dataset::identity("website-report", &[
            plan.target.as_str(),
            "quality-issues",
        ])
        .as_str() ==
            id
    }

    pub(super) fn navigation(
        &self,
        plan: &Plan,
        id: &str,
        prefix: &str,
    ) -> String {
        let topic = Self::topic(plan, id);
        let mut items = String::new();
        for item in self.topics() {
            items.push_str(
                &super::sidebar_tree::SidebarLink {
                    id:      Self::id(plan, item).as_str(),
                    route:   &item.route(),
                    label:   item.title(),
                    current: Some(item) == topic,
                    hint:    None,
                }
                .leaf(prefix),
            );
        }
        format!(
            "<nav aria-label=\"Repository\">{}</nav>",
            super::sidebar_tree::list(&items)
        )
    }

    fn topic(plan: &Plan, id: &str) -> Option<Topic> {
        Topic::ALL
            .into_iter()
            .find(|topic| Self::id(plan, *topic).as_str() == id)
    }

    fn id(plan: &Plan, topic: Topic) -> NamedNode {
        crate::publication::core::dataset::identity("repository-report", &[
            plan.target.as_str(),
            topic.slug(),
        ])
    }

    pub(super) fn alias(&self, route: &str, prefix: &str) -> Option<String> {
        self.resources.get(route).map(|topic| {
            format!("{prefix}{}", authored::destination(route, *topic))
        })
    }

    pub(super) fn topics(&self) -> impl Iterator<Item = Topic> + '_ {
        Topic::ALL.into_iter().filter(|topic| {
            !matches!(
                topic,
                Topic::Authors | Topic::Contributors | Topic::History
            ) || self.bodies.contains_key(topic)
        })
    }

    pub(super) fn body(
        &self,
        topic: Topic,
        software: &Software,
    ) -> Result<String> {
        let facts = if topic == Topic::Contributing &&
            self.bodies.contains_key(&topic)
        {
            String::new()
        } else {
            software.topic_body(topic)?
        };
        Ok(format!(
            "{facts}{}",
            self.bodies.get(&topic).map(String::as_str).unwrap_or("")
        ))
    }

    pub(super) async fn write(
        &self,
        plan: &Plan,
        catalog: &Catalog,
        header: &Header,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        let software = header
            .software
            .as_ref()
            .expect("repository area requires software metadata");
        self.write_overview(plan, catalog, header, software, stage, files)
            .await?;
        for topic in self.topics() {
            let id = Self::id(plan, topic);
            let prefix = "../../";
            let navigation = catalog.report_navigation(&id, prefix);
            let body = self.body(topic, software)?;
            let route = topic.route();
            let metadata = header
                .metadata
                .route_head(
                    &header.title,
                    topic.title(),
                    &route,
                    Some(&self.summary(topic, software)),
                    stage,
                    files,
                )
                .await?;
            let html = shell::render(plan, header, shell::Page {
                report: true,
                home: false,
                hero_background: None,
                panels: &[],
                presentation: &project::Presentation::default(),
                extra_head: &metadata,
                title: topic.title(),
                id: id.as_str(),
                navigation_owner: None,
                fragment_count: 0,
                prefix,
                navigation: &navigation,
                breadcrumb_root: None,
                breadcrumbs: "",
                trail_label: None,
                heading: &format!("<h1>{}</h1>", esc(topic.title())),
                body: &body,
                gallery: "",
                previous_next: "",
                outline: "",
                hidden: Default::default(),
            })?;
            let route = format!("{route}index.html");
            let output = stage.join(&route);
            async_fs_io::ensure_dir(output.parent().ok_or_else(|| {
                anyhow::anyhow!("repository page has no parent")
            })?)
            .await?;
            async_fs_io::write_bytes(output, (html).as_ref()).await?;
            files.push(route);
        }
        Ok(())
    }
}
fn strip_title(body: &str) -> &str {
    let mut title = false;
    for (event, range) in pulldown_cmark::Parser::new(body).into_offset_iter() {
        match event {
            pulldown_cmark::Event::Start(pulldown_cmark::Tag::Heading {
                ..
            }) if body[..range.start].trim().is_empty() => title = true,
            pulldown_cmark::Event::End(pulldown_cmark::TagEnd::Heading(_))
                if title =>
            {
                return &body[range.end..]
            },
            _ => {},
        }
    }
    body
}
