mod addresses;
mod claimed_files;
mod decisions;
mod footer;
mod metadata;
mod navigation_labels;
mod order;
mod page_summary;
mod parents;
mod reference_lines;
mod references;
mod repository_sections;
pub(super) mod revisions;
mod sidebar;
mod source_aliases;
mod thing_role;
mod unbuilt_targets;
use {
    self::reference_lines::ReferenceLines,
    anyhow::{Result, ensure},
    grapharch_class_diagram::TextSize,
    grapharch_core::{
        markdown::heading_ids::{AnchorLetters, HeadingIds, HeadingRule},
        page::PageFormat,
    },
    grapharch_render_engine::{
        later_links::LaterLinks,
        markup::html_escape as esc,
        model::{Plan, node, page_title},
    },
    oxrdf::{NamedNode, Term, vocab::xsd},
    std::{
        collections::{BTreeMap, HashMap, HashSet},
        path::Path,
        time::Instant,
    },
};
pub(super) use {sidebar::TOP_PAGES, thing_role::ThingRole};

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
    /// What the page shows of the things of RDF files.
    pub thing_role:       Option<ThingRole>,
    pub headings:         HashSet<String>,
    /// The size of the page's own Markdown.
    pub size:             TextSize,
}

impl Page {
    /// The anchor of this page that a link names. A link to an MDX page may
    /// have the form that another tool gives the heading's anchor.
    pub(super) fn anchor(&self, asked: &str) -> Option<&str> {
        if let Some(anchor) = self.headings.get(asked) {
            return Some(anchor);
        }
        if PageFormat::of(Path::new(&self.source)) != Some(PageFormat::Mdx) {
            return None;
        }
        AnchorLetters::of(asked).only(&self.headings)
    }
}
pub struct Catalog {
    pub(super) rustdoc:            super::rustdoc::Index,
    pub(super) chapters:           std::sync::Arc<super::chapters::Chapters>,
    /// The rails that pages show.
    pub(super) rails:              super::page_rail::Rails,
    /// The reading order of `pages`, once they are complete.
    order:                         std::sync::OnceLock<order::Order>,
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
    /// The generated pages that moved to another address, by the paths that
    /// other generated pages link to.
    // bounded: the website's pages.
    pub(super) moved: HashMap<String, String>,
    pub(super) subjects:           HashMap<String, (String, String)>,
    pub(super) routes:             HashMap<String, String>,
    pub(super) tab_links: HashMap<String, Vec<super::tab_routes::Link>>,
    /// The addresses of the pages whose tabs have none of their own, because
    /// another page has the address of one of them.
    // bounded: the website's pages.
    pub(super) claimed_tabs: HashSet<String>,
    pub(super) repository_routes:  HashMap<String, String>,
    /// The address of the Repository chapter.
    pub(super) repository:         super::repository_area::RepositoryRoute,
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
    /// The recorded references to repository files that do not exist, with the
    /// only file each can mean.
    // bounded: the capacity for references.
    pub(super) missing_files: HashMap<(String, String), Option<String>>,
    /// The lines that have the references a build can report.
    pub(super) reference_lines:    ReferenceLines,
    /// The specifications of this website that could not be built.
    pub(super) unbuilt:            unbuilt_targets::UnbuiltTargets,
    /// The links to what the build writes after this website.
    pub later_links:               Option<LaterLinks>,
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
        size: TextSize,
    ) -> Result<()> {
        let page = self.pages.get_mut(id.as_str()).expect("selected page");
        page.size = size;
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
            order:              std::sync::OnceLock::new(),
            assets:             0,
            abbreviations:      plan.abbreviations.clone(),
            conformance:        plan.conformance,
            pages:              BTreeMap::new(),
            owners:             HashMap::new(),
            fragment_anchors:   HashMap::new(),
            sources:            HashMap::new(),
            moved:              HashMap::new(),
            subjects:           HashMap::new(),
            routes:             HashMap::new(),
            tab_links:          HashMap::new(),
            claimed_tabs:       HashSet::new(),
            references:         HashMap::new(),
            relocated_sections: HashMap::new(),
            repository_routes:  HashMap::new(),
            repository:         Default::default(),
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
            missing_files:      HashMap::new(),
            reference_lines:    ReferenceLines::default(),
            unbuilt:            unbuilt_targets::UnbuiltTargets::default(),
            later_links:        None,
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
        let mut page_size = TextSize::default();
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
                "website exceeds 192 MiB content budget"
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
                        page_size,
                    )
                    .await?;
                page_body.clear();
                page_size = TextSize::default();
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
            page_size += TextSize::of(&body);
            catalog.insert(plan, owner.clone()).await?;
            ensure!(
                page_size.fits_page(),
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
                    page_size,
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
        catalog.repository =
            super::repository_area::RepositoryRoute::read(plan).await?;
        catalog.chapters = std::sync::Arc::new(
            super::chapters::Chapters::read(plan, &catalog.pages)
                .await?
                .with_repository(&catalog.repository),
        );
        let repository = catalog
            .chapters
            .shows(&grapharch_core::chapter::ChapterIri::repository()) &&
            plan.source
                .optional(&plan.project, "softwareProject")
                .await?
                .is_some();
        catalog.release_claimed_tabs(&plan.target, repository)?;
        catalog.rails = super::page_rail::Rails::read(plan).await?;
        claimed_files::read(plan, &mut catalog).await?;
        source_aliases::copies(plan, &mut catalog).await?;
        references::read(plan, &mut catalog).await?;
        repository_sections::read(plan, &mut catalog).await?;
        catalog.rustdoc = super::rustdoc::Index::read(plan, &catalog).await?;
        catalog.unbuilt =
            unbuilt_targets::UnbuiltTargets::read(plan, &catalog).await?;
        decisions::read(plan, &mut catalog).await?;
        revisions::read(plan, &mut catalog).await?;
        // Keep only compact headings and page metadata after indexing.
        tracing::debug!(
            phase = "website-catalog-references",
            elapsed_ms = started.elapsed().as_millis(),
            references = catalog.references.len()
        );
        catalog.adopt(plan).await?;
        catalog.place_beneath_parents(&plan.target)?;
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

    /// Give each page whose parent is not published the page at the address
    /// of that parent, if there is one.
    async fn adopt(&mut self, plan: &Plan) -> Result<()> {
        let mut orphans = Vec::new(); // bounded: the website's pages.
        for page in self.pages.values() {
            let Some(parent) = &page.parent else { continue };
            if self.pages.contains_key(parent.as_str()) {
                continue;
            }
            ensure!(
                plan.source.has_type(parent, "Page").await?,
                "{}: the parent {parent} is not a page",
                page.source
            );
            let route = plan.source.text(parent, "route").await?;
            let adopted = self
                .routes
                .iter()
                .find(|(own, _)| own.eq_ignore_ascii_case(&route))
                .map(|(_, id)| self.pages[id].id.clone())
                .filter(|adopted| *adopted != page.id);
            orphans.push((page.id.clone(), adopted));
        }
        for (id, parent) in orphans {
            if let Some(page) = self.pages.get_mut(id.as_str()) {
                page.parent = parent;
            }
        }
        Ok(())
    }

    /// Whether `owner` has the address and content of the asset `earlier`.
    async fn is_same_asset(
        &self,
        plan: &Plan,
        earlier: &str,
        owner: &NamedNode,
    ) -> Result<bool> {
        let Some(earlier) = self.pages.get(earlier).filter(|page| page.asset)
        else {
            return Ok(false);
        };
        for field in ["route", "contentDigest"] {
            let same = match (
                plan.source.optional(&earlier.id, field).await?,
                plan.source.optional(owner, field).await?,
            ) {
                (Some(earlier), Some(own)) => earlier == own,
                _ => false,
            };
            if !same {
                return Ok(false);
            }
        }
        Ok(true)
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
        let moved = match plan.source.optional(&owner, "movedRoute").await? {
            Some(Term::Literal(route)) => Some(route.value().to_owned()),
            Some(_) => anyhow::bail!("movedRoute must be a literal"),
            None => None,
        };
        let sources = if moved.is_some() {
            &self.moved
        } else {
            &self.sources
        };
        let earlier = sources.get(&source);
        // Definitions and a page can both collect one file: two names for the
        // asset at one address.
        let again = match earlier {
            Some(earlier) if asset => {
                self.is_same_asset(plan, earlier, &owner).await?
            },
            _ => false,
        };
        ensure!(
            earlier.is_none() || again,
            "duplicate website source {source}"
        );
        if !again {
            let sources = if moved.is_some() {
                &mut self.moved
            } else {
                &mut self.sources
            };
            sources.insert(source.clone(), owner.as_str().into());
        }
        let route = match moved {
            Some(route) => route,
            None => plan.source.text(&owner, "route").await?,
        };
        let artifact = if asset {
            route.clone()
        } else {
            format!("{route}index.html")
        };
        grapharch_render_engine::files::validate_artifact_path(&artifact)?;
        ensure!(
            asset || crate::website_file::WebsiteFile::at(&route).is_none(),
            "website route collides with reserved artifact {artifact}"
        );
        ensure!(
            !asset ||
                !super::social_card::owns(&artifact) &&
                    !super::page_parts::owns(&artifact) &&
                    !matches!(
                        artifact.as_str(),
                        "style.css" |
                            super::page_script::FILE |
                            "manifest.yaml" |
                            "404.html" |
                            ".nojekyll" |
                            "sitemap.xml"
                    ),
            "website asset collides with reserved artifact {artifact}"
        );
        if !again {
            ensure!(
                self.routes
                    .insert(route.clone(), owner.as_str().into())
                    .is_none(),
                "duplicate website route {route}"
            );
        }
        let (hidden, order, parent_title) = if asset {
            (true, 999, None)
        } else {
            let hidden = plan
                .source
                .page_setting(
                    &owner,
                    "navigationHidden",
                    Some("false"),
                    boolean,
                )
                .await?
                .ok_or_else(|| {
                    anyhow::anyhow!("{owner} has no navigationHidden")
                })?;
            let default =
                grapharch_core::page::default_navigation_order(&route)
                    .to_string();
            let order = plan
                .source
                .page_setting(
                    &owner,
                    "navigationOrder",
                    Some(&default),
                    |value| {
                        match value {
                            Term::Literal(value) => value.value().parse().ok(),
                            _ => None,
                        }
                    },
                )
                .await?
                .ok_or_else(|| {
                    anyhow::anyhow!("{owner} has no navigationOrder")
                })?;
            let parent_title = plan
                .source
                .page_setting(&owner, "parentTitle", None, |value| {
                    match value {
                        Term::Literal(value) => Some(value.value().to_owned()),
                        _ => None,
                    }
                })
                .await?;
            (hidden, order, parent_title)
        };
        let noindex = plan
            .source
            .page_setting(&owner, "noindex", None, boolean)
            .await?
            .unwrap_or(false);
        let title = page_title(&plan.source, &owner).await?;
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
                .page_setting(&owner, "parentTopic", None, |value| {
                    match value {
                        Term::NamedNode(id) => Some(id.clone()),
                        _ => None,
                    }
                })
                .await?,
            parent_title,
            thing_role: ThingRole::of(&plan.source, &owner).await?,
            headings: HashSet::new(),
            size: TextSize::default(),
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
            self.rustdoc
                .enabled(page)
                .then_some(&|written| self.rustdoc.links(written, page, self)),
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

    pub fn previous_next(
        &self,
        id: &NamedNode,
        prefix: &str,
    ) -> Result<String> {
        // Only Documentation pages have an order to be read in.
        if self.chapters.contains(id.as_str()) {
            return Ok(String::new());
        }
        let mut out = String::new();
        for (page, label) in
            self.neighbours(id).into_iter().zip(["Previous", "Next"])
        {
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
}

/// The truth value that `value` states, if it is one.
fn boolean(value: &Term) -> Option<bool> {
    match value {
        Term::Literal(value) if value.datatype() == xsd::BOOLEAN => {
            match value.value() {
                "true" | "1" => Some(true),
                "false" | "0" => Some(false),
                _ => None,
            }
        },
        _ => None,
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
