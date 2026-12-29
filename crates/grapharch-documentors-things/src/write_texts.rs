//! Writing what is stated about each thing, in the room that the pages of
//! files leave. When it is too little, the longest texts become shorter;
//! when that is not enough, the largest classes lose their pages.
use {
    super::{
        instance::Instance,
        plan::{ThingPage, ThingPages},
        referrers::Referrers,
        room::kept,
        text_room::{LAST, LEAST, Room, TextRoom},
        write::{LANGUAGE, Output},
    },
    anyhow::Result,
    grapharch_core::{
        limits::PAGE_CONTENT_BYTES,
        thing_limit::ThingLimit,
        view::RevisionView,
    },
    grapharch_documentors_vocabulary::{
        AnnotatedTermDocumentor,
        skos::Decoration,
    },
    oxrdf::NamedNode,
    std::collections::BTreeSet,
};

/// The text about one instance of a thing.
#[derive(Clone, Copy, Debug)]
struct Section {
    /// The place of the thing.
    thing:     usize,
    /// The place of the instance on the page.
    order:     usize,
    bytes:     usize,
    /// Whether it leaves out facts for want of room.
    shortened: bool,
}

/// The texts about the things that have a page.
#[derive(Debug, Default)]
pub struct ThingTexts(
    // bounded: the things with a page, and THING_NAMES for each.
    Vec<Section>,
);

impl ThingTexts {
    /// The Markdown of all of them.
    pub fn bytes(&self) -> usize {
        self.0.iter().map(|section| section.bytes).sum()
    }

    /// The things whose pages show only a part of what is stated.
    pub fn limit(&self) -> Option<ThingLimit> {
        let shortened = self
            .0
            .iter()
            .filter(|section| section.shortened)
            .map(|section| section.thing)
            .collect::<BTreeSet<_>>() // bounded: the things with a page.
            .len();
        (shortened > 0).then_some(ThingLimit::Text { shortened })
    }

    /// The most that each may take, so that all take at most `all`.
    fn longest(&self, all: usize, least: usize) -> Option<usize> {
        let sizes = self.0.iter().map(|section| section.bytes).collect(); // bounded: `self`.
        TextRoom::longest(sizes, all, least)
    }

    /// The classes that lose their pages because `share` has no room for the
    /// least about each thing: the largest ones.
    fn crowded(&self, pages: &ThingPages, share: Room) -> BTreeSet<usize> {
        // bounded: the classes of the things.
        let mut bytes = vec![0; pages.classes.len()];
        let mut entries = vec![0; pages.classes.len()];
        for section in &self.0 {
            let class = pages.things[section.thing].class;
            bytes[class] += section.bytes.min(LEAST);
            entries[class] += 1;
        }
        [kept(&bytes, share.bytes), kept(&entries, share.entries)]
            .iter()
            .flat_map(|kept| kept.iter().enumerate())
            .filter(|(class, kept)| !**kept && pages.classes[*class].shown)
            .map(|(class, _)| class)
            .collect()
    }
}

impl Output<'_> {
    /// Write what is stated about each thing with a page.
    pub async fn texts(&self, pages: &ThingPages) -> Result<ThingTexts> {
        let view = self.view();
        let mut room =
            TextRoom::new(self.room.share().bytes, pages.shown().count());
        let mut texts = ThingTexts::default();
        for (place, thing) in pages.things.iter().enumerate() {
            if !pages.classes[thing.class].shown {
                continue;
            }
            let sections = 1 + thing.thing.others.len();
            let longest = room
                .next()
                .min(PAGE_CONTENT_BYTES / 4 * 3 / sections)
                .max(LEAST);
            for order in 0..sections {
                let mut section =
                    Section { thing: place, order, bytes: 0, shortened: false };
                self.section(pages, &mut section, longest, &view).await?;
                room.taken += section.bytes;
                texts.0.push(section);
            }
            room.pages -= 1;
        }
        Ok(texts)
    }

    /// Take the pages of the largest classes away when the website has no
    /// room for the least about each thing, and return whether it did. The
    /// pages of the files must then be written again.
    pub async fn crowd_out(
        &self,
        pages: &mut ThingPages,
        texts: &mut ThingTexts,
    ) -> Result<bool> {
        let crowded = texts.crowded(pages, self.room.share());
        if crowded.is_empty() {
            return Ok(false);
        }
        let gone = |section: &Section| {
            crowded.contains(&pages.things[section.thing].class)
        };
        let processor = AnnotatedTermDocumentor::processor_identity(
            self.project.as_str(),
            LANGUAGE,
        );
        let subjects: Vec<NamedNode> = texts
            .0
            .iter()
            .filter(|section| gone(section))
            .map(|section| {
                let thing = &pages.things[section.thing].thing;
                thing.instance(section.order).iri.clone()
            })
            .collect(); // bounded: `texts`.
        texts.0.retain(|section| !gone(section));
        for subject in subjects {
            self.dataset
                .remove(
                    self.project.as_str(),
                    processor.as_str(),
                    subject.as_str(),
                )
                .await?;
        }
        pages.crowd_out(&crowded);
        Ok(true)
    }

    /// Shorten the longest texts until all fit the share of the things.
    pub async fn fit(
        &self,
        pages: &ThingPages,
        texts: &mut ThingTexts,
    ) -> Result<()> {
        self.shorten(pages, texts, self.room.share().bytes).await
    }

    /// Shorten the longest texts until all take at most `all` bytes. This
    /// leaves less than 2 KiB of a text only when `all` turns out to be
    /// smaller than the share that [`Self::crowd_out`] was decided on.
    pub async fn shorten(
        &self,
        pages: &ThingPages,
        texts: &mut ThingTexts,
        all: usize,
    ) -> Result<()> {
        if texts.bytes() <= all {
            return Ok(());
        }
        let longest = texts
            .longest(all, LEAST)
            .or_else(|| texts.longest(all, LAST))
            .unwrap_or(LAST);
        let view = self.view();
        for section in &mut texts.0 {
            if section.bytes > longest {
                self.section(pages, section, longest, &view).await?;
            }
        }
        Ok(())
    }

    /// What the source files state.
    fn view(&self) -> RevisionView {
        RevisionView::new(self.dataset.clone(), self.snapshot.clone())
    }

    /// Write `section` in at most `room` bytes: what all files state about
    /// the thing, or what they state about it under another name.
    async fn section(
        &self,
        pages: &ThingPages,
        section: &mut Section,
        room: usize,
        view: &RevisionView,
    ) -> Result<()> {
        let page = &pages.things[section.thing];
        let instance = page.thing.instance(section.order);
        // The first heading is the title of the page.
        let mut arrangement = Decoration {
            depth: Some(u32::from(section.order > 0)),
            body: instance.described_in(),
            ..Decoration::default()
        };
        let title = if section.order == 0 {
            arrangement.body.insert_str(0, &Self::names(page));
            arrangement.referrers = Referrers::read(view, &page.thing)
                .await?
                .markdown(pages, self.prefixes, self.known, "##");
            page.title.clone()
        } else {
            // The section is about another name of the thing.
            AnnotatedTermDocumentor::compacted(self.prefixes, &instance.iri)
        };
        let documentor = self
            .documentor(instance, room, arrangement)?
            .with_names(pages.names().clone())
            .with_unlabelled_name(title);
        let topic = documentor.topic().await?;
        section.shortened = topic.shortened();
        section.bytes = topic.size().stored;
        topic.write(self.writer).await
    }

    /// The documentor of the topic about `instance`.
    fn documentor(
        &self,
        instance: &Instance,
        room: usize,
        arrangement: Decoration,
    ) -> Result<AnnotatedTermDocumentor> {
        let documentor = AnnotatedTermDocumentor::new(
            self.dataset.clone(),
            self.snapshot.clone(),
            self.project.as_str(),
            instance.iri.clone(),
            LANGUAGE,
            self.prefixes.clone(),
            self.known.clone(),
        )?
        .with_source_annotations()
        .with_label_heading()
        .with_room(room)
        .with_arrangement(arrangement);
        let documentor = match instance.files.first() {
            Some(file) => documentor.with_source_file(file),
            None => documentor,
        };
        Ok(if (self.foreign)(&instance.iri) {
            documentor.with_foreign_term()
        } else {
            documentor
        })
    }

    /// The other IRIs that name the thing.
    fn names(thing: &ThingPage) -> String {
        let names: Vec<String> = thing
            .thing
            .names
            .iter()
            .map(|name| format!("- `{}`\n", name.as_str()))
            .collect(); // bounded: THING_NAMES.
        if names.is_empty() {
            return String::new();
        }
        format!(
            "\n\n**Other names of this thing:**\n\n{}",
            names.concat()
        )
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{
            super::plan::tests::{harbour, iri},
            *,
        },
        grapharch_core::thing_limit::LimitedClass,
    };

    /// A text of `bytes` about each thing of `pages`.
    fn texts(pages: &ThingPages, bytes: usize) -> ThingTexts {
        ThingTexts(
            (0..pages.things.len())
                .map(|thing| {
                    Section { thing, order: 0, bytes, shortened: thing < 2 }
                })
                .collect(),
        )
    }

    #[test]
    fn the_largest_class_loses_its_pages_when_the_least_is_too_much() {
        let mut pages = harbour(50, 100);
        let texts = texts(&pages, 9000);
        assert_eq!(texts.bytes(), 52 * 9000);
        assert_eq!(
            texts.limit(),
            Some(ThingLimit::Text { shortened: 2 })
        );
        let crowded = |bytes, entries| {
            texts.crowded(&pages, Room { bytes, entries }).len()
        };
        assert_eq!(crowded(52 * LEAST, 52), 0);
        assert_eq!(crowded(52 * LEAST, 51), 1);
        assert_eq!(crowded(LEAST, 52), 2);
        let classes = texts.crowded(&pages, Room {
            bytes:   52 * LEAST - 1,
            entries: 52,
        });
        pages.crowd_out(&classes);
        assert!(pages.has(&iri("a/Quay")) && !pages.has(&iri("ship00001")));
        assert!(pages.crowded_out(&iri("vessel")));
        assert!(!pages.crowded_out(&iri("a/Quay")));
        assert_eq!(pages.limits(), [ThingLimit::Crowded {
            classes: vec![LimitedClass { iri: iri("Ship"), things: 50 }],
        }]);
    }

    #[test]
    fn a_text_that_needs_less_than_the_least_counts_as_it_is() {
        let pages = harbour(50, 100);
        let texts = texts(&pages, 100);
        let crowded =
            |bytes| texts.crowded(&pages, Room { bytes, entries: 100 }).len();
        assert_eq!(crowded(5200), 0);
        assert_eq!(crowded(5199), 1);
    }
}
