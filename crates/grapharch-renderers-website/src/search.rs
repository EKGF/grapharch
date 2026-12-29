//! Bounded static search from selected, pinned page bodies.
use {
    self::{
        index::{FILE, Index, Record},
        thing_names::ThingNames,
        visible_text::VisibleText,
    },
    super::catalog::{Catalog, ThingRole},
    anyhow::{Result, ensure},
    grapharch_render_engine::{
        content::Entries,
        markup::html_escape as esc,
        model::Plan,
    },
    std::path::Path,
};

mod index;
mod texts;
mod thing_names;
mod visible_text;
mod words;

pub(super) async fn write(
    plan: &Plan,
    catalog: &Catalog,
    header: &super::header::Header,
    stage: &Path,
    files: &mut Vec<String>,
) -> Result<()> {
    for name in [FILE, "search.js"] {
        ensure!(
            !files.iter().any(|f| f == name),
            "search artifact collides with publication output: {name}"
        );
    }
    let mut index = Index::new(stage, &plan.capacity);
    index.pages(plan, catalog, None).await?;
    if let Some(area) = &header.repository_area {
        let software = header.software.as_ref().expect("repository metadata");
        for topic in area.topics() {
            let html = area.body(topic, software)?;
            let text = {
                let document = scraper::Html::parse_fragment(&html);
                // bounded: one capped repository topic body.
                document.root_element().text().collect::<Vec<_>>().join(" ")
            };
            index
                .record(Record {
                    title: topic.title().to_owned(),
                    route: area.route.topic(topic).to_owned(),
                    text,
                    names: None,
                })
                .await?;
        }
    }
    // The pages of things come last: they have the room that others leave.
    let names = ThingNames::of(catalog);
    if !names.is_empty() {
        index.pages(plan, catalog, Some(&names)).await?;
    }
    for issue in index.finish(files).await? {
        catalog.issues.report(issue)?;
    }
    async_fs_io::write_bytes(
        stage.join("search.js"),
        concat!(
            include_str!("search_index.js"),
            include_str!("search.js")
        )
        .as_ref(),
    )
    .await?;
    files.push("search.js".into());
    Ok(())
}

impl Index {
    /// Add the pages of things, which have `names`, or else all other pages.
    async fn pages(
        &mut self,
        plan: &Plan,
        catalog: &Catalog,
        names: Option<&ThingNames<'_>>,
    ) -> Result<()> {
        let mut entries = Entries::new(plan).await?;
        let mut current: Option<oxrdf::NamedNode> = None;
        let mut body = super::page_text::PageText::default();
        while let Some(entry) = entries.next(plan).await? {
            let owner = catalog.owner(&entry.fragment)?;
            let page = catalog.page(&owner)?;
            if (page.thing_role == Some(ThingRole::Thing)) != names.is_some() {
                continue;
            }
            if current.as_ref().is_some_and(|id| id != &owner) {
                let id = current.take().unwrap();
                self.add(catalog, &id, body.as_str(), names).await?;
                body.clear();
            }
            body.push(page, &entry)?;
            current = Some(owner);
        }
        if let Some(id) = current {
            self.add(catalog, &id, body.as_str(), names).await?;
        }
        Ok(())
    }

    /// Add the page `id` with the Markdown `body`, if search finds it.
    async fn add(
        &mut self,
        catalog: &Catalog,
        id: &oxrdf::NamedNode,
        body: &str,
        names: Option<&ThingNames<'_>>,
    ) -> Result<()> {
        let page = &catalog.pages[id.as_str()];
        if !page.searched() {
            return Ok(());
        }
        self.record(Record {
            title: page.title.clone(),
            route: page.route.clone(),
            text:  VisibleText::of(&catalog.abbreviations.clean(body)?)?,
            names: names.map(|names| names.about(catalog, page)),
        })
        .await
    }
}

pub(super) fn button() -> &'static str {
    "<button type=\"button\" class=\"site-search-open\" aria-label=\"Search \
     documentation\" aria-haspopup=\"dialog\"><svg viewBox=\"0 0 24 24\" \
     aria-hidden=\"true\"><circle cx=\"10.5\" cy=\"10.5\" r=\"6.5\"/><path \
     d=\"m16 16 5 5\"/></svg></button>"
}
pub(super) fn dialog(prefix: &str, highlight: bool) -> String {
    let highlight = if highlight {
        " data-search-highlight"
    } else {
        ""
    };
    format!(
        "<dialog class=\"site-search\" aria-labelledby=\"site-search-title\" \
         data-search-index=\"{}search-index.json\"{highlight}><div \
         class=\"site-search-heading\"><h2 id=\"site-search-title\">Search \
         documentation</h2><button type=\"button\" \
         class=\"site-search-close\" aria-label=\"Close \
         search\">Close</button></div><label for=\"site-search-query\">Search \
         all pages</label><input id=\"site-search-query\" type=\"search\" \
         maxlength=\"128\" autocomplete=\"off\"><p \
         class=\"site-search-status\" role=\"status\" \
         aria-live=\"polite\">Enter words to search this site.</p><ul \
         class=\"site-search-results\"></ul></dialog><script \
         src=\"{}search.js\" defer></script>",
        esc(prefix),
        esc(prefix)
    )
}

#[cfg(test)]
mod tests;
