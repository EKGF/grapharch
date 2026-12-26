//! Bounded static search from selected, pinned page bodies.
use {
    super::catalog::{Catalog, Page},
    anyhow::{Result, ensure},
    grapharch_core::{
        content_blocks::{Boundary, LANGUAGE},
        diagnostics::{Diagnostic, Severity},
        publication_capacity::PublicationCapacity,
    },
    grapharch_render_engine::{
        content::Entries,
        markup::html_escape as esc,
        model::Plan,
    },
    pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd},
    serde::Serialize,
    std::{collections::HashSet, path::Path},
};
/// The part of the index kept for the titles of pages whose text no longer
/// fits: one sixteenth.
const TITLES: usize = 16;
/// Stable diagnostic code of pages that search finds by title only.
const OVER_BUDGET: &str = "search-text-over-budget";
/// Stable diagnostic code of pages that search does not find.
const LEFT_OUT: &str = "search-pages-over-budget";
#[derive(Serialize)]
struct Record<'a> {
    title: &'a str,
    route: &'a str,
    text:  String,
}
pub(super) async fn write(
    plan: &Plan,
    catalog: &Catalog,
    header: &super::header::Header,
    stage: &Path,
    files: &mut Vec<String>,
) -> Result<()> {
    for name in ["search-index.json", "search.js"] {
        ensure!(
            !files.iter().any(|f| f == name),
            "search artifact collides with publication output: {name}"
        );
    }
    let topics = header
        .repository_area
        .as_ref()
        .map_or(0, |area| area.topics().count());
    let mut index = Index::create(
        &stage.join("search-index.json"),
        &plan.capacity,
        Index::spared(plan, catalog, topics),
    )
    .await?;
    let mut entries = Entries::new(plan).await?;
    let mut current: Option<oxrdf::NamedNode> = None;
    let mut body = super::page_text::PageText::default();
    while let Some(entry) = entries.next(plan).await? {
        let owner = catalog.owner(&entry.fragment)?;
        if current.as_ref().is_some_and(|id| id != &owner) {
            let id = current.take().unwrap();
            index
                .page(
                    &catalog.pages[id.as_str()],
                    &catalog.abbreviations.clean(body.as_str())?,
                )
                .await?;
            body.clear();
        }
        body.push(catalog.page(&owner)?, &entry)?;
        current = Some(owner);
    }
    if let Some(id) = current {
        index
            .page(
                &catalog.pages[id.as_str()],
                &catalog.abbreviations.clean(body.as_str())?,
            )
            .await?;
    }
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
                    title: topic.title(),
                    route: area.route.topic(topic),
                    text,
                })
                .await?;
        }
    }
    for issue in index.finish().await? {
        catalog.issues.report(issue)?;
    }
    async_fs_io::write_bytes(
        stage.join("search.js"),
        (include_str!("search.js")).as_ref(),
    )
    .await?;
    files.extend(["search-index.json".into(), "search.js".into()]);
    Ok(())
}

/// The search index being written, one record at a time.
struct Index {
    output:     async_fs_io::AsyncFile,
    bytes:      usize,
    /// The most bytes the index may have.
    capacity:   usize,
    count:      usize,
    /// The most pages the index may have.
    most:       usize,
    /// Pages whose text no longer fits.
    title_only: usize,
    /// Pages that are left out to give the others room.
    // bounded: the website's pages.
    spared: HashSet<String>,
    /// Pages that are not in the index.
    left_out:   usize,
}

impl Index {
    /// The pages of parts that are left out first when there are more pages
    /// than the index may have: search still finds the thing they are parts
    /// of. `topics` is the number of pages about the repository, which are in
    /// the index too.
    fn spared(
        plan: &Plan,
        catalog: &Catalog,
        topics: usize,
    ) -> HashSet<String> {
        let pages = || catalog.pages.values().filter(|page| page.searched());
        let excess = (pages().count() + topics)
            .saturating_sub(plan.capacity.search_pages);
        let mut parts: Vec<&str> = pages()
            .filter(|page| excess > 0 && catalog.rails.is_part(&page.id))
            .map(|page| page.route.as_str())
            .collect(); // bounded: the website's pages.
        parts.sort_unstable();
        parts
            .into_iter()
            .rev()
            .take(excess)
            .map(str::to_owned)
            .collect()
    }

    async fn create(
        path: &Path,
        capacity: &PublicationCapacity,
        spared: HashSet<String>,
    ) -> Result<Self> {
        let mut output = async_fs_io::AsyncFile::create(path).await?;
        output.write_all(b"[").await?;
        Ok(Self {
            output,
            bytes: 2,
            capacity: capacity.search_bytes,
            count: 0,
            most: capacity.search_pages,
            title_only: 0,
            spared,
            left_out: 0,
        })
    }

    async fn page(&mut self, page: &Page, body: &str) -> Result<()> {
        if !page.searched() {
            return Ok(());
        }
        if self.spared.contains(&page.route) {
            self.left_out += 1;
            return Ok(());
        }
        self.record(Record {
            title: &page.title,
            route: &page.route,
            text:  text(body)?,
        })
        .await
    }

    async fn record(&mut self, record: Record<'_>) -> Result<()> {
        if self.count == self.most {
            self.left_out += 1;
            return Ok(());
        }
        let mut data = serde_json::to_vec(&record)?;
        let mut title_only = false;
        if self.bytes + data.len() + 1 > self.capacity - self.capacity / TITLES
        {
            title_only = true;
            data =
                serde_json::to_vec(&Record { text: String::new(), ..record })?;
        }
        if self.bytes + data.len() + 1 > self.capacity {
            self.left_out += 1;
            return Ok(());
        }
        self.bytes += data.len() + 1;
        self.title_only += usize::from(title_only);
        if self.count > 0 {
            self.output.write_all(b",").await?;
        }
        self.output.write_all(&data).await?;
        self.count += 1;
        Ok(())
    }

    /// Close the index; the issues say which part of the website it leaves
    /// out.
    async fn finish(mut self) -> Result<Vec<Diagnostic>> {
        self.output.write_all(b"]").await?;
        self.output.flush().await?;
        let left_out = (self.left_out > 0).then(|| {
            Diagnostic::new(
                Severity::Error,
                LEFT_OUT,
                format!(
                    "search does not find {} of {} pages, because the search \
                     index holds at most {} pages and {} MiB",
                    self.left_out,
                    self.left_out + self.count,
                    self.most,
                    self.capacity / (1024 * 1024)
                ),
                "website",
            )
            .suggest("Publish the content in several websites")
        });
        let title_only = (self.title_only > 0).then(|| {
            Diagnostic::new(
                Severity::Error,
                OVER_BUDGET,
                format!(
                    "the text of {} of {} pages is not searchable, because \
                     the search index holds at most {} MiB; search finds them \
                     by title",
                    self.title_only,
                    self.count,
                    self.capacity / (1024 * 1024)
                ),
                "website",
            )
            .suggest(
                "Leave large data files out with ga:excludeSourcePath or \
                 ga:excludeSourcePattern",
            )
        });
        Ok(left_out.into_iter().chain(title_only).collect())
    }
}

fn text(body: &str) -> Result<String> {
    let mut result = String::new();
    let mut boundary = false;
    let mut subject = false;
    for event in Parser::new_ext(body, grapharch_core::markdown::options()) {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(ref name)))
                if name.as_ref() == grapharch_core::table_subject::LANGUAGE =>
            {
                subject = true;
            },
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(ref name)))
                if name.as_ref() == LANGUAGE =>
            {
                boundary = true
            },
            Event::End(TagEnd::CodeBlock) => {
                boundary = false;
                subject = false;
                result.push(' ');
            },
            Event::Text(value) if subject => {
                let identity =
                    grapharch_core::table_subject::Subject::parse(&value)?;
                result.push_str(&identity.identifier);
                result.push(' ');
                result.push_str(&identity.iri);
                result.push(' ');
            },
            Event::Text(value) if boundary => {
                match Boundary::parse(&value)? {
                    Boundary::Alternative { title, .. } |
                    Boundary::Admonition { title, .. } => {
                        result.push_str(&title);
                        result.push(' ');
                    },
                    _ => {},
                }
            },
            Event::Text(value) | Event::Code(value) => result.push_str(&value),
            Event::SoftBreak | Event::HardBreak | Event::End(_) => {
                result.push(' ')
            },
            _ => {},
        }
    }
    Ok(result.split_whitespace().collect::<Vec<_>>().join(" ")) // bounded: one 1 MiB page.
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
mod tests {
    #[test]
    fn table_subject_metadata_is_searchable_without_json_syntax()
    -> anyhow::Result<()> {
        let subject = grapharch_core::table_subject::Subject::new(
            "ex:Party".into(),
            "https://example.org/Party".into(),
        )?;
        let source = format!(
            "{}| RDF predicate | Value |\n| --- | --- |\n| rdfs:label | Party \
             |\n",
            subject.markdown()?
        );
        let text = super::text(&source)?;
        assert!(
            text.contains("ex:Party") &&
                text.contains("https://example.org/Party")
        );
        assert!(!text.contains('{') && !text.contains("\"identifier\""));
        Ok(())
    }
}
