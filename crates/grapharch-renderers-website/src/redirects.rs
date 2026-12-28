//! Explicit retained route aliases preserve published URLs on static hosts.
use {
    super::{catalog::Catalog, website_file::WebsiteFile},
    anyhow::{Result, ensure},
    grapharch_core::site_issue::SiteIssue,
    grapharch_render_engine::{
        markup::html_escape as esc,
        model::{Plan, node},
    },
    oxrdf::{NamedNode, Term},
    std::{
        collections::{BTreeMap, HashSet},
        path::Path,
    },
};
struct Destination {
    owner:  NamedNode,
    anchor: Option<String>,
}
/// The artifact file of a redirect at `route`, once it is known not to
/// collide with a published artifact.
pub(super) fn free_file(route: &str, files: &[String]) -> Result<String> {
    let file = format!("{route}index.html");
    ensure!(
        !super::social_card::owns(route) && !super::page_parts::owns(route),
        "route alias collides with reserved artifact directory: {route}"
    );
    grapharch_render_engine::files::validate_artifact_path(&file)?;
    for other in files
        .iter()
        .map(String::as_str)
        .chain(std::iter::once("manifest.yaml"))
    {
        ensure!(
            file != other &&
                !file.starts_with(&format!("{other}/")) &&
                !other.starts_with(&format!("{file}/")),
            "route alias collides with publication artifact: {file}"
        );
    }
    Ok(file)
}

/// A static page that sends its reader to `target`, keeping the query and
/// fragment, with a refresh and a link for readers without scripts.
pub fn page_html(target: &str, title: &str) -> Result<String> {
    let quoted = serde_json::to_string(target)?;
    let escaped = esc(target);
    Ok(format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta \
         name=\"viewport\" \
         content=\"width=device-width,initial-scale=1\"><meta name=\"robots\" \
         content=\"noindex\"><title>Page moved</title><link rel=\"canonical\" \
         href=\"{escaped}\"><script>const target=new \
         URL({quoted},location.href);if(location.hash)target.hash=location.\
         hash;if(location.search)target.search=location.search;location.\
         replace(target.href);</script><meta http-equiv=\"refresh\" \
         content=\"1;url={escaped}\"></head><body><p>This content has moved. \
         <a href=\"{escaped}\">Continue to {}</a>.</p></body></html>",
        esc(title)
    ))
}

/// Report that `route` does not redirect to the page `owner`.
fn report(
    plan: &Plan,
    catalog: &Catalog,
    route: &str,
    owner: &NamedNode,
) -> Result<()> {
    let issue = SiteIssue::ClaimedPageAlias {
        alias: route.to_owned(),
        path:  catalog.page(owner)?.source.clone(),
    };
    catalog.issues.report(issue.diagnostic(&plan.target))
}

/// The former addresses of pages and sections, each with where it leads.
pub(super) struct Aliases(
    // bounded: at most 2048 explicit publication aliases.
    BTreeMap<String, Destination>,
);

impl Aliases {
    /// Read the aliases of the website's pages, and report those whose address
    /// another page has.
    pub(super) async fn read(plan: &Plan, catalog: &Catalog) -> Result<Self> {
        let mut aliases = BTreeMap::new(); // bounded: as `Self`.
        // A page keeps its address on every file system: some hold no two names
        // that differ only in upper and lower case.
        let mut taken: HashSet<_> = catalog
            .routes
            .keys()
            .map(|r| r.to_ascii_lowercase())
            .collect(); // bounded: the website's pages and assets.
        let mut former = Vec::new(); // bounded: 2048 aliases, as `aliases`.
        let mut seen = HashSet::new(); // bounded: selected pages and fragments, same link-index budget.
        let mut entries = plan.entries().await?;
        while let Some(row) = entries.next().await? {
            let fragment = node(&row["fragment"])?;
            let owner = catalog.owner(fragment)?;
            for resource in [fragment, &owner] {
                if !seen.insert(resource.clone()) {
                    continue;
                }
                ensure!(
                    seen.len() <=
                        grapharch_core::family_limits::LINK_INDEX_ENTRIES,
                    "route alias subject index exceeds budget"
                );
                let mut rows =
                    plan.source.objects(resource, "routeAlias").await?;
                let mut count = 0;
                while let Some(row) = rows.next().await? {
                    count += 1;
                    ensure!(count <= 64, "resource exceeds 64 route aliases");
                    let Term::Literal(value) = &row["value"] else {
                        anyhow::bail!("route alias must be a literal")
                    };
                    ensure!(
                        value.value().len() <= 2048,
                        "route alias exceeds 2048 bytes"
                    );
                    let route = grapharch_core::page::route(
                        "index.md",
                        Some(value.value()),
                    )?;
                    ensure!(
                        aliases.len() + former.len() < super::budget::ALIASES,
                        "website exceeds 2048 route aliases"
                    );
                    if resource == &owner {
                        former.push((
                            catalog.page(&owner)?.source.as_str(),
                            route,
                            owner.clone(),
                        ));
                        continue;
                    }
                    if taken.contains(&route.to_ascii_lowercase()) {
                        report(plan, catalog, &route, &owner)?;
                        continue;
                    }
                    let anchor = Some(
                        catalog
                            .fragment_anchors
                            .get(resource.as_str())
                            .ok_or_else(|| {
                                anyhow::anyhow!(
                                    "aliased fragment has no selected \
                                     heading: {resource}"
                                )
                            })?
                            .clone(),
                    );
                    taken.insert(route.to_ascii_lowercase());
                    aliases.insert(route, Destination {
                        owner: owner.clone(),
                        anchor,
                    });
                }
            }
        }
        former.sort_by_key(|(source, route, _)| (*source, route.clone()));
        for (_, route, owner) in former {
            // The website reports the others when it places its pages.
            if taken.insert(route.to_ascii_lowercase()) {
                aliases.insert(route, Destination { owner, anchor: None });
            }
        }
        Ok(Self(aliases))
    }

    /// The addresses that redirect.
    pub(super) fn routes(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// Write a page that redirects for each alias, beside `files`.
    pub(super) async fn write(
        self,
        plan: &Plan,
        stage: &Path,
        catalog: &Catalog,
        files: &mut Vec<String>,
    ) -> Result<()> {
        for (route, destination) in self.0 {
            let Ok(file) = free_file(&route, files) else {
                // The website reports the addresses of its fixed files when it
                // places its pages. This one is of another file, such as a page
                // of the Repository chapter.
                if WebsiteFile::at(&route).is_none() {
                    report(plan, catalog, &route, &destination.owner)?;
                }
                continue;
            };
            let page = &catalog.pages[destination.owner.as_str()];
            ensure!(
                !page.asset,
                "route alias cannot target a binary or text artifact"
            );
            if let Some(anchor) = &destination.anchor {
                ensure!(
                    page.headings.contains(anchor),
                    "route alias heading is not published: {anchor}"
                );
            }
            let prefix = "../".repeat(
                route.split('/').filter(|part| !part.is_empty()).count(),
            );
            let target = format!(
                "{prefix}{}{}",
                page.route,
                destination
                    .anchor
                    .as_ref()
                    .map(|anchor| format!("#{anchor}"))
                    .unwrap_or_default()
            );
            let html = page_html(&target, &page.title)?;
            let path = stage.join(&file);
            async_fs_io::ensure_dir(
                path.parent().expect("alias file has parent"),
            )
            .await?;
            async_fs_io::write_bytes(path, (html).as_ref()).await?;
            files.push(file);
        }
        Ok(())
    }
}
