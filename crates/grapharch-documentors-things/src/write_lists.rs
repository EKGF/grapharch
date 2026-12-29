//! Writing the pages that list classes and things.
use {
    super::{
        lists::{INDEX_ROUTE, ListPage},
        plan::{ClassPage, ThingPages},
        write::{Output, PROCESSOR, fact},
    },
    anyhow::Result,
    grapharch_core::{
        GeneratedPage,
        dataset::identity,
        namespace::term,
        plain_text::PlainText,
        writer::ContributionStream,
    },
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    oxrdf::{Literal, NamedNode},
};

impl Output<'_> {
    /// Write the page of all classes, and the pages of each.
    pub(crate) async fn lists(
        &self,
        stream: &mut ContributionStream,
        pages: &ThingPages,
    ) -> Result<()> {
        let index = identity("things-index", &[self.project.as_str()]);
        self.list(
            stream,
            &index,
            ListPage {
                route: INDEX_ROUTE.into(),
                title: "Things".into(),
                body:  pages.index(),
            },
            "SectionIndexPage",
            None,
        )
        .await?;
        stream
            .write(fact(
                &index,
                "listedEntries",
                Literal::from(pages.shown().count() as u64),
            ))
            .await?;
        for clash in &pages.clashes {
            let page = pages.classes_named(clash);
            // None of these classes may have pages.
            if !page.title.is_empty() {
                self.apart(stream, page, &index).await?;
            }
        }
        for class in pages.shown_classes() {
            self.class(stream, pages, class, &index).await?;
        }
        Ok(())
    }

    /// Write the pages that list the things of `class`.
    async fn class(
        &self,
        stream: &mut ContributionStream,
        pages: &ThingPages,
        class: &ClassPage,
        index: &NamedNode,
    ) -> Result<()> {
        let page = self.class_page(class);
        let iri = &class.class.iri;
        let name = PlainText::new(&AnnotatedTermDocumentor::compacted(
            self.prefixes,
            iri,
        ))
        .cell();
        let name =
            if self.known.contains(iri) || iri.as_str().starts_with("http") {
                format!("[{name}](<{}>)", iri.as_str())
            } else {
                name
            };
        for (number, list) in
            pages.class_pages(class, &name).into_iter().enumerate()
        {
            if number == 0 {
                self.list(stream, &page, list, "ThingClassPage", Some(index))
                    .await?;
            } else {
                self.apart(stream, list, &page).await?;
            }
        }
        for clash in &class.clashes {
            self.apart(stream, pages.things_named(clash), &page).await?;
        }
        Ok(())
    }

    /// Write a list that the navigation has no entry for.
    async fn apart(
        &self,
        stream: &mut ContributionStream,
        list: ListPage,
        parent: &NamedNode,
    ) -> Result<()> {
        let page = identity("thing-list", &[
            self.project.as_str(),
            &list.route,
        ]);
        let list = ListPage {
            // The collector of the page writes what its frontmatter states.
            body: format!("---\nnav_exclude: true\n---\n{}", list.body),
            ..list
        };
        self.list(
            stream,
            &page,
            list,
            "ThingClassPage",
            Some(parent),
        )
        .await
    }

    async fn list(
        &self,
        stream: &mut ContributionStream,
        page: &NamedNode,
        list: ListPage,
        class: &str,
        parent: Option<&NamedNode>,
    ) -> Result<()> {
        self.markdown
            .whole_page(self.project.as_str(), PROCESSOR, GeneratedPage {
                source:   page.as_str(),
                id:       page,
                path:     &format!("{}index.md", list.route),
                title:    &list.title,
                route:    &list.route,
                body:     list.body,
                revision: self.revision(),
            })?
            .produce(stream)
            .await?;
        stream
            .write(fact(page, "section", term("ThingsSection")))
            .await?;
        stream.write(fact(page, "type", term(class))).await?;
        if let Some(parent) = parent {
            stream
                .write(fact(page, "parentTopic", parent.clone()))
                .await?;
        }
        Ok(())
    }
}
