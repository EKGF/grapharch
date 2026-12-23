mod claimed_files;
mod decisions;
mod footer;
mod metadata;
mod navigation_labels;
mod page_summary;
mod references;
mod repository_sections;
pub(super) mod revisions;
mod sidebar_groups;
mod source_aliases;
use {
    anyhow::{Result, ensure},
    grapharch_core::markdown::heading_ids::{HeadingIds, HeadingRule},
    grapharch_render_engine::{
        markup::html_escape as esc,
        model::{Plan, node, title},
    },
    oxrdf::{NamedNode, Term, vocab::xsd},
    std::{
        collections::{BTreeMap, HashMap, HashSet},
        time::Instant,
    },
};

#[derive(Clone)]
pub(super) struct Page {
    pub id:               NamedNode,
    pub title:            String,
    /// The sidebar label: the title, qualified when another page shares it.
    pub navigation_label: String,
    pub source:           String,
    pub route:            String,
    pub asset:            bool,
    pub binary:           bool,
    pub hidden:           bool,
    pub noindex:          bool,
    pub order:            u32,
    pub parent:           Option<NamedNode>,
    pub parent_title:     Option<String>,
    pub headings:         HashSet<String>,
    /// The size of the page's own Markdown.
    pub bytes:            usize,
}
pub struct Catalog {
    pub(super) rustdoc:            super::rustdoc::Index,
    pub(super) chapters:           std::sync::Arc<super::chapters::Chapters>,
    /// The rails that pages show.
    pub(super) rails:              super::page_rail::Rails,
    /// How many of `pages` are assets.
    assets:                        usize,
    pub(super) abbreviations:
        std::sync::Arc<grapharch_render_engine::abbreviations::Abbreviations>,
    pub(super) conformance: grapharch_render_engine::normative::Conformance,
    pub(super) pages:              BTreeMap<String, Page>,
    // bounded: one owner per selected fragment, at most PUBLICATION_ENTRIES.
    owners:                        HashMap<NamedNode, NamedNode>,
    pub(super) fragment_anchors:   HashMap<String, String>,
    pub(super) sources:            HashMap<String, String>,
    pub(super) subjects:           HashMap<String, (String, String)>,
    pub(super) routes:             HashMap<String, String>,
    pub(super) tab_links: HashMap<String, Vec<super::tab_routes::Link>>,
    pub(super) repository_routes:  HashMap<String, String>,
    pub(super) relocated_sections: HashMap<(String, String), String>,
    pub(super) references:
        HashMap<(String, String), (String, String, Option<String>)>,
    pub(super) presentations:      HashSet<(String, String)>,
    pub(super) projections: HashMap<String, super::interactive_svg::Projection>,
    /// Entry files of the project's targets, for links by target IRI.
    pub(super) targets:            grapharch_core::target_links::TargetLinks,
    /// The website's own public locations, for links into the website.
    pub(super) bases:              super::site_base::SiteBases,
    /// Where links to uncollected repository files point, when declared.
    pub(super) source_links: Option<grapharch_core::source_link::SourceLinks>,
    /// Registered sibling websites that repository links lead to.
    pub(super) siblings:           super::site_registry::SiteRegistry,
    /// Whether broken references fail the build.
    /// Issues found while deciding and rendering this website.
    pub(super) issues:             grapharch_core::build_policy::IssueLedger,
    /// Every decided reference, published as RDF.
    pub(super) recorder:           grapharch_core::reference::ReferenceRecorder,
    /// Whether each recorded relative reference names a repository file.
    pub(super) repository_files:   HashMap<(String, String), bool>,
    /// The decision for each recorded reference, made before rendering.
    pub(super) decisions:          decisions::Decisions,
    /// The newest Git change date of each page source, when collected.
    pub(super) last_updated:       HashMap<String, revisions::PageDates>,
    pub(super) heading_rule:       HeadingRule,
    /// The remote image allowlist and delivery of the target's profile.
    pub(super) remote_images: grapharch_core::remote_image::RemoteImagePolicy,
}
impl Catalog {
    async fn index_page(
        &mut self,
        plan: &Plan,
        id: &NamedNode,
        first: NamedNode,
        last: NamedNode,
        body: &str,
    ) -> Result<()> {
        let page = self.pages.get_mut(id.as_str()).expect("selected page");
        page.bytes = body.len();
        if page.asset {
            return Ok(());
        }
        page.headings = super::markdown::headings(
            body,
            self.heading_rule,
            &mut HeadingIds::default(),
        )
        .into_iter()
        .map(|heading| heading.anchor)
        .collect();
        retain_anchors(&mut page.headings, body)?;
        let contextual = grapharch_render_engine::content_blocks::enclosing(
            plan, &first, &last, body,
        )
        .await?;
        let tabs = super::tab_routes::links(&contextual)?;
        if !tabs.is_empty() {
            self.tab_links.insert(page.route.clone(), tabs);
        }
        Ok(())
    }

    pub async fn read(plan: &Plan) -> Result<Self> {
        let started = Instant::now();
        let mut catalog = Self {
            heading_rule:       if super::site_chrome::mkdocs_heading_anchors(
                plan,
            )
            .await?
            {
                HeadingRule::Collapsed
            } else {
                HeadingRule::Github
            },
            rustdoc:            Default::default(),
            chapters:           Default::default(),
            rails:              Default::default(),
            assets:             0,
            abbreviations:      plan.abbreviations.clone(),
            conformance:        plan.conformance,
            pages:              BTreeMap::new(),
            owners:             HashMap::new(),
            fragment_anchors:   HashMap::new(),
            sources:            HashMap::new(),
            subjects:           HashMap::new(),
            routes:             HashMap::new(),
            tab_links:          HashMap::new(),
            references:         HashMap::new(),
            relocated_sections: HashMap::new(),
            repository_routes:  HashMap::new(),
            presentations:      HashSet::new(),
            projections:        HashMap::new(),
            targets:            plan.targets.clone(),
            bases:              super::site_base::SiteBases::read(plan).await?,
            source_links:       grapharch_core::source_link::SourceLinks::read(
                &plan.source,
                &plan.project,
            )
            .await?,
            siblings:           super::site_registry::SiteRegistry::read(plan)
                .await?,
            issues:             grapharch_core::build_policy::IssueLedger::new(
                plan.policy,
                plan.issue_severities.clone(),
            ),
            recorder:           Default::default(),
            repository_files:   HashMap::new(),
            decisions:          HashMap::new(),
            last_updated:       HashMap::new(),
            remote_images:
                grapharch_core::remote_image::RemoteImagePolicy::read(
                    &plan.source,
                    &plan.profile,
                )
                .await?,
        };
        let mut rows = plan.entries().await?;
        let mut current: Option<NamedNode> = None;
        let mut page_body = String::new();
        let mut first = None;
        let mut last = None;
        let mut bytes = 0;
        let mut heading_ids = HeadingIds::default();
        while let Some(row) = rows.next().await? {
            let fragment = node(&row["fragment"])?;
            let metadata = metadata::Fragment::read(plan, fragment).await?;
            let owner = metadata.owner;
            ensure!(
                catalog.owners.len() <
                    grapharch_core::family_limits::PUBLICATION_ENTRIES
                        as usize,
                "website owner index exceeds selected fragment budget"
            );
            catalog.owners.insert(fragment.clone(), owner.clone());
            let body = metadata.body;
            bytes += body.len();
            ensure!(
                bytes as u64 <=
                    grapharch_core::family_limits::PUBLICATION_CONTENT_BYTES,
                "website exceeds 128 MiB content budget"
            );
            if current.as_ref().is_some_and(|id| id != &owner) {
                let previous = current.take().unwrap();
                catalog
                    .index_page(
                        plan,
                        &previous,
                        first.take().unwrap(),
                        last.take().unwrap(),
                        &page_body,
                    )
                    .await?;
                page_body.clear();
                heading_ids = HeadingIds::default();
            }
            current = Some(owner.clone());
            first.get_or_insert_with(|| fragment.clone());
            last = Some(fragment.clone());
            if let Some(heading) = super::markdown::headings(
                &body,
                catalog.heading_rule,
                &mut heading_ids,
            )
            .into_iter()
            .next()
            {
                let anchor = heading.anchor;
                ensure!(
                    catalog.fragment_anchors.len() <
                        grapharch_core::family_limits::LINK_INDEX_ENTRIES,
                    "fragment anchor index exceeds budget"
                );
                catalog
                    .fragment_anchors
                    .insert(fragment.as_str().into(), anchor.clone());
                for value in metadata.subjects {
                    let subject = node(&value)?;
                    ensure!(
                        catalog.subjects.len() <
                            grapharch_core::family_limits::LINK_INDEX_ENTRIES,
                        "website subject links exceed budget"
                    );
                    catalog
                        .subjects
                        .entry(subject.as_str().into())
                        .or_insert_with(|| {
                            (owner.as_str().into(), anchor.clone())
                        });
                }
            }
            page_body.push_str(&body);
            catalog.insert(plan, owner.clone()).await?;
            ensure!(
                page_body.len() <= grapharch_core::limits::PAGE_CONTENT_BYTES,
                "website page {} exceeds 1 MiB content budget",
                catalog.page(&owner)?.source
            );
            source_aliases::retain(
                &mut catalog,
                fragment,
                &owner,
                metadata.paths,
            )?;
        }
        ensure!(
            catalog.routes.contains_key(""),
            "website requires a home page at /"
        );
        if let Some(id) = current {
            catalog
                .index_page(
                    plan,
                    &id,
                    first.unwrap(),
                    last.unwrap(),
                    &page_body,
                )
                .await?;
        }
        tracing::debug!(
            phase = "website-catalog-fragments",
            elapsed_ms = started.elapsed().as_millis(),
            fragments = catalog.owners.len()
        );
        let mut assets = plan.assets().await?;
        while let Some(row) = assets.next().await? {
            let asset = node(&row["asset"])?;
            ensure!(
                plan.source.has_type(asset, "BinaryAsset").await?,
                "selected plan asset is not a binary artifact"
            );
            catalog.insert(plan, asset.clone()).await?;
        }
        tracing::debug!(
            phase = "website-catalog-assets",
            elapsed_ms = started.elapsed().as_millis(),
            routes = catalog.pages.len()
        );
        catalog.chapters = std::sync::Arc::new(
            super::chapters::Chapters::read(plan, &catalog.pages).await?,
        );
        catalog.rails = super::page_rail::Rails::read(plan).await?;
        claimed_files::read(plan, &mut catalog).await?;
        references::read(plan, &mut catalog).await?;
        repository_sections::read(plan, &mut catalog).await?;
        catalog.rustdoc = super::rustdoc::Index::read(plan, &catalog).await?;
        decisions::read(plan, &mut catalog).await?;
        revisions::read(plan, &mut catalog).await?;
        // Keep only compact headings and page metadata after indexing.
        tracing::debug!(
            phase = "website-catalog-references",
            elapsed_ms = started.elapsed().as_millis(),
            references = catalog.references.len()
        );
        let parents: Vec<_> = catalog
            .pages
            .values()
            .filter_map(|page| {
                page.parent_title
                    .as_ref()
                    .map(|title| (page.id.clone(), title.clone()))
            })
            .collect();
        for (id, parent_title) in parents {
            let matches: Vec<_> = catalog
                .pages
                .values()
                .filter(|page| !page.asset && page.title == parent_title)
                .map(|page| page.id.clone())
                .collect();
            ensure!(
                matches.len() == 1,
                "{}: parent title {parent_title} must identify exactly one \
                 topic",
                catalog.page(&id)?.source
            );
            catalog.pages.get_mut(id.as_str()).unwrap().parent =
                Some(matches[0].clone());
        }
        for page in catalog.pages.values() {
            catalog.ancestors(&page.id)?;
        }
        catalog.qualify_navigation_labels();
        let paths: Vec<_> = catalog
            .pages
            .values()
            .map(|page| {
                if page.asset {
                    page.route.clone()
                } else {
                    format!("{}index.html", page.route)
                }
            })
            .collect();
        let files: std::collections::HashSet<&str> =
            paths.iter().map(String::as_str).collect(); // bounded: the website's pages and assets.
        for path in &paths {
            ensure!(
                !path
                    .match_indices('/')
                    .any(|(end, _)| files.contains(&path[..end])),
                "website artifact paths overlap"
            );
        }
        Ok(catalog)
    }

    async fn insert(&mut self, plan: &Plan, owner: NamedNode) -> Result<()> {
        if self.pages.contains_key(owner.as_str()) {
            return Ok(());
        }
        let binary = plan.source.has_type(&owner, "BinaryAsset").await?;
        let asset = binary || plan.source.has_type(&owner, "TextAsset").await?;
        // bounded: separate page and asset producer allowances; retained
        // gallery output is included in the shared website asset bound.
        let count = if asset {
            self.assets
        } else {
            self.pages.len() - self.assets
        };
        ensure!(
            count <
                if asset {
                    super::budget::ASSETS
                } else {
                    super::budget::PAGES
                },
            "website exceeds {}-{} budget",
            if asset {
                super::budget::ASSETS
            } else {
                super::budget::PAGES
            },
            if asset { "asset" } else { "page" }
        );
        ensure!(
            asset || plan.source.has_type(&owner, "Page").await?,
            "selected website content has no Page or TextAsset owner"
        );
        let source = plan.source.text(&owner, "sourcePath").await?;
        let route = plan.source.text(&owner, "route").await?;
        let artifact = if asset {
            route.clone()
        } else {
            format!("{route}index.html")
        };
        grapharch_render_engine::files::validate_artifact_path(&artifact)?;
        ensure!(
            !super::social_card::owns(&artifact) &&
                !matches!(
                    artifact.as_str(),
                    "style.css" |
                        "manifest.yaml" |
                        "404.html" |
                        ".nojekyll" |
                        "sitemap.xml"
                ) &&
                !(artifact == "robots.txt" && !asset),
            "website route collides with reserved artifact {artifact}"
        );
        ensure!(
            self.sources
                .insert(source.clone(), owner.as_str().into())
                .is_none(),
            "duplicate website source {source}"
        );
        ensure!(
            self.routes
                .insert(route.clone(), owner.as_str().into())
                .is_none(),
            "duplicate website route {route}"
        );
        let (hidden, order, parent_title) = if asset {
            (true, 999, None)
        } else {
            let hidden = match plan
                .source
                .text(&owner, "navigationHidden")
                .await?
                .as_str()
            {
                "true" => true,
                "false" => false,
                _ => anyhow::bail!("invalid navigationHidden"),
            };
            let order =
                plan.source.text(&owner, "navigationOrder").await?.parse()?;
            let parent_title = plan
                .source
                .optional(&owner, "parentTitle")
                .await?
                .map(|value| {
                    match value {
                        oxrdf::Term::Literal(value) => {
                            Ok(value.value().to_owned())
                        },
                        _ => anyhow::bail!("parentTitle must be a literal"),
                    }
                })
                .transpose()?;
            (hidden, order, parent_title)
        };
        let noindex = match plan.source.optional(&owner, "noindex").await? {
            None => false,
            Some(Term::Literal(value)) if value.datatype() == xsd::BOOLEAN => {
                match value.value() {
                    "true" | "1" => true,
                    "false" | "0" => false,
                    _ => anyhow::bail!("{owner} has invalid noindex value"),
                }
            },
            _ => anyhow::bail!("{owner} noindex must be a boolean"),
        };
        let title = title(&plan.source, &owner).await?;
        self.assets += usize::from(asset);
        self.pages.insert(owner.as_str().into(), Page {
            navigation_label: title.clone(),
            title,
            id: owner.clone(),
            source,
            route,
            asset,
            binary,
            hidden,
            noindex,
            order,
            parent: plan
                .source
                .optional(&owner, "parentTopic")
                .await?
                .map(|value| {
                    match value {
                        oxrdf::Term::NamedNode(id) => Ok(id),
                        _ => anyhow::bail!("page parentTopic must be an IRI"),
                    }
                })
                .transpose()?,
            parent_title,
            headings: HashSet::new(),
            bytes: 0,
        });
        Ok(())
    }

    /// Resolve the same authored link for the companion book. Prefer a book
    /// destination for a page, or rebase a website link beside the PDF.
    pub fn markdown_events(
        &self,
        body: &str,
        fragment: &NamedNode,
    ) -> Result<Vec<pulldown_cmark::Event<'static>>> {
        let page = self.page(&self.owner(fragment)?)?;
        Ok(grapharch_core::rustdoc::events(
            body,
            self.rustdoc.enabled(page),
        ))
    }

    pub fn pdf_link(
        &self,
        plan: &Plan,
        fragment: &NamedNode,
        value: &str,
    ) -> Result<String> {
        let owner = self.owner(fragment)?;
        let page = self.page(&owner)?;
        let Some(href) = super::markdown::link(value, page, self)? else {
            return Ok(String::new());
        };
        if url::Url::parse(&href).is_ok() {
            return Ok(href);
        }
        let root = url::Url::parse("https://grapharch.invalid/output/site/")?;
        let resolved = root.join(&page.route)?.join(&href)?;
        if resolved.query().is_none() &&
            resolved.fragment().is_none() &&
            let Some(route) = resolved.path().strip_prefix(root.path()) &&
            let Some(id) = self.routes.get(route) &&
            let Some(target) = self.pages.get(id).filter(|page| !page.asset) &&
            let Some(anchor) = plan.content_anchor(&target.id)
        {
            return Ok(anchor.to_owned());
        }
        self.bases.pdf_link(&root, &resolved)
    }

    /// The issues found while deciding and rendering this website.
    pub fn issues(
        &self,
    ) -> Result<Vec<grapharch_core::diagnostics::Diagnostic>> {
        self.issues.issues()
    }

    pub fn owner(&self, fragment: &NamedNode) -> Result<NamedNode> {
        self.owners.get(fragment).cloned().ok_or_else(|| {
            anyhow::anyhow!(
                "fragment is absent from the selected website owner index: \
                 {fragment}"
            )
        })
    }

    pub(super) fn page(&self, id: &NamedNode) -> Result<&Page> {
        self.pages
            .get(id.as_str())
            .ok_or_else(|| anyhow::anyhow!("website owner not selected: {id}"))
    }

    pub(super) fn ancestors(&self, id: &NamedNode) -> Result<Vec<&Page>> {
        let mut result = Vec::new();
        let mut current = self.page(id)?;
        let mut visited = HashSet::from([id.clone()]);
        while let Some(parent) = &current.parent {
            ensure!(
                visited.insert(parent.clone()),
                "website navigation cycle at {parent}"
            );
            current = self.page(parent)?;
            result.push(current);
        }
        result.reverse();
        Ok(result)
    }

    fn ordered(&self, parent: Option<&NamedNode>) -> Vec<&Page> {
        let mut pages: Vec<_> = self
            .pages
            .values()
            .filter(|page| {
                page.listed() &&
                    !self.chapters.contains(page.id.as_str()) &&
                    page.parent.as_ref() == parent
            })
            .collect();
        pages.sort_by(|a, b| {
            (a.order, &a.title, &a.id).cmp(&(b.order, &b.title, &b.id))
        });
        pages
    }

    pub fn navigation(
        &self,
        active: &NamedNode,
        prefix: &str,
    ) -> Result<String> {
        if let Some(sidebar) = self.chapters.sidebar(active.as_str(), prefix)? {
            return Ok(sidebar);
        }
        let ancestors: HashSet<_> = self
            .ancestors(active)?
            .iter()
            .map(|p| p.id.clone())
            .collect();
        Ok(self.nav_level(None, active, prefix, &ancestors))
    }

    pub fn report_navigation(
        &self,
        active: &NamedNode,
        prefix: &str,
    ) -> String {
        self.nav_level(None, active, prefix, &HashSet::new())
    }

    fn nav_level(
        &self,
        parent: Option<&NamedNode>,
        active: &NamedNode,
        prefix: &str,
        ancestors: &HashSet<NamedNode>,
    ) -> String {
        super::sidebar_tree::list(
            &self.nav_items(parent, active, prefix, ancestors),
        )
    }

    fn nav_items(
        &self,
        parent: Option<&NamedNode>,
        active: &NamedNode,
        prefix: &str,
        ancestors: &HashSet<NamedNode>,
    ) -> String {
        let mut items = String::new();
        for page in self.ordered(parent) {
            let link = super::sidebar_tree::SidebarLink {
                id:      page.id.as_str(),
                route:   &page.route,
                label:   &page.navigation_label,
                current: (&page.id == active).into(),
                hint:    None,
                note:    None,
            };
            if self.ordered(Some(&page.id)).is_empty() {
                items.push_str(&link.leaf(prefix));
            } else {
                let children =
                    self.nav_items(Some(&page.id), active, prefix, ancestors);
                items.push_str(&link.branch(
                    prefix,
                    ancestors.contains(&page.id) || &page.id == active,
                    &children,
                ));
            }
        }
        items
    }

    pub fn previous_next(
        &self,
        id: &NamedNode,
        prefix: &str,
    ) -> Result<String> {
        // Only Documentation pages have an order to be read in.
        if self.chapters.contains(id.as_str()) {
            return Ok(String::new());
        }
        let mut ordered = Vec::new();
        self.flatten(None, &mut ordered);
        let Some(index) = ordered.iter().position(|page| &page.id == id) else {
            return Ok(String::new())
        };
        let mut out = String::new();
        for (page, label) in [
            (
                index.checked_sub(1).and_then(|i| ordered.get(i)),
                "Previous",
            ),
            (ordered.get(index + 1), "Next"),
        ] {
            if let Some(page) = page {
                out.push_str(&format!(
                    "<a href=\"{prefix}{}\"><small>{label}</small>{}</a>",
                    esc(&page.route),
                    esc(&page.navigation_label)
                ));
            }
        }
        Ok(out)
    }

    fn flatten<'a>(
        &'a self,
        parent: Option<&NamedNode>,
        out: &mut Vec<&'a Page>,
    ) {
        for page in self.ordered(parent) {
            out.push(page);
            self.flatten(Some(&page.id), out);
        }
    }
}

fn retain_anchors(
    headings: &mut HashSet<String>,
    body: &str,
) -> anyhow::Result<()> {
    for anchor in grapharch_core::anchor::labels(body)? {
        ensure!(
            headings.insert(anchor.clone()),
            "duplicate explicit anchor or heading ID {anchor}"
        );
    }
    Ok(())
}

#[cfg(test)]
mod explicit_anchor_tests {
    use super::{HashSet, retain_anchors};
    #[test]
    fn explicit_destinations_cannot_shadow_headings_or_each_other() {
        let mut headings = HashSet::from(["existing".to_string()]);
        assert!(
            retain_anchors(&mut headings, "[](urn:grapharch:anchor:existing)")
                .is_err()
        );
        assert!(
            retain_anchors(
                &mut HashSet::new(),
                "[](urn:grapharch:anchor:repeat) \
                 [](urn:grapharch:anchor:repeat)"
            )
            .is_err()
        );
    }
}
