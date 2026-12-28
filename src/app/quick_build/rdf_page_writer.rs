//! Writes what the pages of an RDF file show: the file's page, and the pages
//! beneath it.
use {
    super::{
        page_opening::PageOpening,
        quads::{quad, title_quad},
        rdf_page::{
            INSTANCES,
            LANGUAGE,
            OMITTED,
            RdfPage,
            ShownSubject,
            TERMS,
            TOPICS,
        },
    },
    anyhow::Result,
    grapharch_core::{
        dataset::{Dataset, Stage, identity},
        namespace::term,
        writer::{ContributionStream, GraphWriter},
    },
    grapharch_documentor_support::generated_topic::GeneratedTopics,
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    oxrdf::{Literal, NamedNode, Quad},
    std::collections::HashSet,
};

/// Who places the subjects on their pages.
const PROCESSOR: &str = "urn:grapharch:quick-rdf-placements";

/// Writes what the pages of one website show.
pub(super) struct PageWriter<'a> {
    pub(super) writer:   &'a GraphWriter,
    pub(super) project:  &'a NamedNode,
    pub(super) snapshot: &'a NamedNode,
    /// The subjects links lead to.
    pub(super) linked:   &'a HashSet<NamedNode>,
}

impl PageWriter<'_> {
    /// Write what `page` shows, in place of what it showed before.
    pub(super) async fn write(&self, page: &RdfPage) -> Result<()> {
        let mut stream = self
            .writer
            .begin_stage(
                self.project.as_str(),
                PROCESSOR,
                &page.file,
                &format!("{}:{}", self.snapshot.as_str(), page.shown.len()),
                Stage::Document,
            )
            .await?;
        if let Err(error) = self.contribute(&mut stream, page).await {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }

    async fn contribute(
        &self,
        stream: &mut ContributionStream,
        page: &RdfPage,
    ) -> Result<()> {
        let generated = GeneratedTopics::begin(
            stream,
            self.project.as_str(),
            TOPICS,
            &page.file,
            self.snapshot,
        )
        .await?;
        let home = &page.home.page;
        if let Some(note) = page.note() {
            generated
                .add(
                    stream,
                    home,
                    OMITTED,
                    &note,
                    PageOpening::OmittedSubjects.order(),
                )
                .await?;
            let fragment = generated.fragment(home, OMITTED);
            for subject in page
                .omitted
                .iter()
                .filter(|subject| self.linked.contains(*subject))
            {
                stream
                    .write(quad(&fragment, "omittedSubject", subject.clone()))
                    .await?;
            }
        }
        if let Some(list) = &page.list {
            generated
                .add(
                    stream,
                    home,
                    TERMS,
                    &list.text,
                    PageOpening::TERMS,
                )
                .await?;
        }
        if !page.parts().is_divided() {
            return self.show(stream, &generated, page, home, &page.shown).await;
        }
        for ((key, text), order) in
            page.things.iter().zip(PageOpening::TERMS + 1..)
        {
            generated.add(stream, home, key, text, order).await?;
        }
        for (index, part) in page.parts().iter().enumerate() {
            let id = page.part_page(index);
            for fact in Self::part(page, index, &id) {
                stream.write(fact).await?;
            }
            let shown = &page.shown[part.subjects.clone()];
            self.show(stream, &generated, page, &id, shown).await?;
        }
        Ok(())
    }

    /// The facts of the page of part `index`, beneath the file's page.
    fn part(page: &RdfPage, index: usize, id: &NamedNode) -> Vec<Quad> {
        let folder = page.parts().folder(index);
        let text = |text: String| Literal::new_simple_literal(text);
        let mut facts = vec![
            quad(id, "type", term("Page")),
            title_quad(id, &page.parts().title(index, &page.home.title)),
            quad(
                id,
                "sourcePath",
                text(format!(
                    "{}#{}",
                    page.file,
                    folder.trim_end_matches('/')
                )),
            ),
            quad(
                id,
                "route",
                text(format!("{}{folder}", page.home.route)),
            ),
            quad(id, "parentTopic", page.home.page.clone()),
            // The list on the file's page leads to it.
            quad(id, "navigationHidden", Literal::from(true)),
            quad(id, "navigationOrder", Literal::from(500)),
        ];
        facts.extend(
            page.home
                .section
                .iter()
                .map(|section| quad(id, "section", section.clone())),
        );
        facts
    }

    /// Place `shown` on the page `id`: the terms, the list of things when it
    /// is the file's page, and the instances beneath their heading.
    async fn show(
        &self,
        stream: &mut ContributionStream,
        generated: &GeneratedTopics,
        page: &RdfPage,
        id: &NamedNode,
        shown: &[ShownSubject],
    ) -> Result<()> {
        let mut orders = PageOpening::TERMS..;
        let terms = shown.partition_point(|shown| !shown.instance);
        let (terms, instances) = shown.split_at(terms);
        for shown in terms {
            let order = orders.next().expect("a page is bounded");
            self.place(stream, id, &shown.subject, order).await?;
        }
        if *id == page.home.page {
            for (key, text) in &page.things {
                let order = orders.next().expect("a page is bounded");
                generated.add(stream, id, key, text, order).await?;
            }
        }
        if !instances.is_empty() &&
            let Some(heading) = page.heading()
        {
            let order = orders.next().expect("a page is bounded");
            generated
                .add(stream, id, INSTANCES, &heading, order)
                .await?;
        }
        for shown in instances {
            let order = orders.next().expect("a page is bounded");
            self.place(stream, id, &shown.subject, order).await?;
        }
        Ok(())
    }

    /// Place the subject's topic on the page at `order`.
    async fn place(
        &self,
        stream: &mut ContributionStream,
        page: &NamedNode,
        subject: &NamedNode,
        order: u32,
    ) -> Result<()> {
        let fragment = AnnotatedTermDocumentor::fragment_identity(
            self.project,
            subject,
            LANGUAGE,
        );
        let topic = identity("quick-rdf-topic", &[
            page.as_str(),
            subject.as_str(),
        ]);
        for q in [
            quad(page, "topic", topic.clone()),
            quad(&topic, "fragment", fragment.clone()),
            quad(&fragment, "partOf", page.clone()),
            quad(&fragment, "order", Literal::from(order)),
            quad(&topic, "type", term("Topic")),
            // Scope follows the real documented subject, not a synthetic
            // class assertion.
            quad(
                &identity("quick-scope", &[self.project.as_str()]),
                "include",
                subject.clone(),
            ),
        ] {
            stream.write(q).await?;
        }
        Ok(())
    }

    /// Remove the topic of `subject`, which no page shows any more.
    pub(super) async fn remove(
        &self,
        dataset: &Dataset,
        subject: &NamedNode,
    ) -> Result<()> {
        dataset
            .remove(
                self.project.as_str(),
                AnnotatedTermDocumentor::processor_identity(
                    self.project.as_str(),
                    LANGUAGE,
                )
                .as_str(),
                subject.as_str(),
            )
            .await
    }
}
