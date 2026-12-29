//! Writing the pages of things.
use {
    super::{
        plan::{ClassPage, ThingPage, ThingPages},
        text_room::Room,
        write_texts::ThingTexts,
    },
    anyhow::Result,
    grapharch_core::{
        GeneratedMarkdown,
        dataset::{Dataset, Stage, identity},
        limits::THING_ADDRESSES,
        namespace::{RDF_TYPE, term},
        site_issue::SiteIssue,
        stable_route::IriSlug,
        thing_limit::ThingLimit,
        writer::{ContributionStream, GraphWriter},
    },
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::{
        collections::{BTreeMap, HashSet},
        sync::Arc,
    },
};

pub(crate) const PROCESSOR: &str = "urn:grapharch:thing-pages-documentor";
pub(crate) const LANGUAGE: &str = "en";
/// Where the pages are among others with the same parent, as the pages of
/// files are.
const ORDER: u32 = 500;
/// Most Markdown of all things that the PDF of a website prints. More would
/// leave the website without a PDF.
const PRINTED: usize = 4 * 1024 * 1024;
/// Most bytes of an address made of an IRI: file systems have names of at
/// most 255.
const ADDRESS_BYTES: usize = 200;

/// What the pages are written with.
pub struct Output<'a> {
    pub dataset:  &'a Dataset,
    pub writer:   &'a GraphWriter,
    pub project:  &'a NamedNode,
    /// What the source files state, without what follows from it: the facts
    /// that all things of a class share are on the page of the class.
    pub snapshot: &'a NamedNode,
    /// The prefix of each namespace.
    pub prefixes: &'a Arc<BTreeMap<String, String>>,
    /// The subjects that links lead to.
    pub known:    &'a Arc<HashSet<NamedNode>>,
    /// Whether the project only uses a resource, and need not describe it.
    pub foreign:  &'a (dyn Fn(&NamedNode) -> bool + Send + Sync),
    pub markdown: &'a dyn GeneratedMarkdown,
    /// What the pages of files leave for the rest of the website.
    pub room:     Room,
}

/// What was written so far.
#[derive(Default)]
struct Progress {
    /// The addresses made of IRIs, in lower case.
    // bounded: THING_ADDRESSES.
    addresses: HashSet<String>,
    /// The things with an IRI that has no address.
    unnamed:   usize,
}

impl Output<'_> {
    /// Write every page, which show `texts`, and return the limits that were
    /// reached; the one of the texts is known later.
    pub async fn write(
        &self,
        pages: &ThingPages,
        texts: &ThingTexts,
    ) -> Result<Vec<ThingLimit>> {
        let mut limits = pages.limits();
        if pages.is_empty() {
            return Ok(limits);
        }
        let mut progress = Progress::default();
        let mut stream = self
            .writer
            .begin_stage(
                self.project.as_str(),
                PROCESSOR,
                self.project.as_str(),
                &self.revision(),
                Stage::Document,
            )
            .await?;
        if let Err(error) = self
            .contribute(&mut stream, pages, texts, &mut progress)
            .await
        {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await?;
        if progress.unnamed > 0 {
            limits.push(ThingLimit::Addresses { things: progress.unnamed });
        }
        Ok(limits)
    }

    /// The things without a label that the project should describe, as one
    /// issue for each class, against the page of the class.
    pub fn unlabelled(
        &self,
        pages: &ThingPages,
    ) -> Vec<(SiteIssue, NamedNode)> {
        // bounded: the classes of the things.
        let mut classes: BTreeMap<usize, (usize, &NamedNode)> = BTreeMap::new();
        for page in pages.shown() {
            let iri = &page.thing.main.iri;
            if page.thing.label().is_none() && !(self.foreign)(iri) {
                classes.entry(page.class).or_insert((0, iri)).0 += 1;
            }
        }
        classes
            .into_iter()
            .map(|(class, (things, example))| {
                let class = &pages.classes[class];
                let issue = SiteIssue::UnlabelledThings {
                    class: class.class.iri.clone(),
                    things,
                    example: example.clone(),
                };
                (issue, self.class_page(class))
            })
            .collect()
    }

    pub(crate) fn revision(&self) -> String {
        format!("thing-pages-v2:{}", self.snapshot.as_str())
    }

    async fn contribute(
        &self,
        stream: &mut ContributionStream,
        pages: &ThingPages,
        texts: &ThingTexts,
        progress: &mut Progress,
    ) -> Result<()> {
        self.lists(stream, pages).await?;
        let website_only = texts.bytes() > PRINTED;
        for thing in pages.shown() {
            self.thing(stream, pages, thing, progress).await?;
            if website_only {
                stream
                    .write(fact(
                        &self.page_of(thing),
                        "websiteOnly",
                        Literal::from(true),
                    ))
                    .await?;
            }
        }
        Ok(())
    }

    pub(crate) fn class_page(&self, class: &ClassPage) -> NamedNode {
        identity("thing-class", &[
            self.project.as_str(),
            class.class.iri.as_str(),
        ])
    }

    fn page_of(&self, thing: &ThingPage) -> NamedNode {
        identity("thing-page", &[
            self.project.as_str(),
            thing.thing.main.iri.as_str(),
        ])
    }

    /// Write the page of one thing, with the places of its texts.
    async fn thing(
        &self,
        stream: &mut ContributionStream,
        pages: &ThingPages,
        thing: &ThingPage,
        progress: &mut Progress,
    ) -> Result<()> {
        let page = self.page_of(thing);
        for quad in self.page_facts(thing, &page, pages) {
            stream.write(quad).await?;
        }
        for address in Self::addresses(thing, progress) {
            stream
                .write(fact(
                    &page,
                    "routeAlias",
                    Literal::new_simple_literal(address),
                ))
                .await?;
        }
        for (order, instance) in thing.thing.instances().enumerate() {
            let fragment = AnnotatedTermDocumentor::fragment_identity(
                self.project,
                &instance.iri,
                LANGUAGE,
            );
            self.place(stream, &page, &instance.iri, &fragment, order)
                .await?;
            if order == 0 {
                for name in &thing.thing.names {
                    // Links to another name lead to the thing.
                    stream
                        .write(fact(&fragment, "omittedSubject", name.clone()))
                        .await?;
                }
            }
        }
        Ok(())
    }

    fn page_facts(
        &self,
        thing: &ThingPage,
        page: &NamedNode,
        pages: &ThingPages,
    ) -> [Quad; 9] {
        let text = |value: &str| Literal::new_simple_literal(value);
        [
            fact(page, "type", term("Page")),
            fact(page, "type", term("ThingPage")),
            Quad::new(
                page.clone(),
                NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
                text(&thing.title),
                GraphName::DefaultGraph,
            ),
            fact(
                page,
                "sourcePath",
                text(&format!("{}index.md", thing.route)),
            ),
            fact(page, "route", text(&thing.route)),
            fact(page, "navigationHidden", Literal::from(false)),
            fact(page, "navigationOrder", Literal::from(ORDER)),
            fact(page, "section", term("ThingsSection")),
            fact(
                page,
                "parentTopic",
                self.class_page(&pages.classes[thing.class]),
            ),
        ]
    }

    /// Place the topic about `subject` on `page`.
    async fn place(
        &self,
        stream: &mut ContributionStream,
        page: &NamedNode,
        subject: &NamedNode,
        fragment: &NamedNode,
        order: usize,
    ) -> Result<()> {
        let topic = identity("thing-topic", &[page.as_str(), subject.as_str()]);
        for quad in [
            fact(page, "topic", topic.clone()),
            fact(&topic, "type", term("Topic")),
            fact(&topic, "fragment", fragment.clone()),
            fact(fragment, "partOf", page.clone()),
            fact(fragment, "order", Literal::from(order as u64)),
            fact(
                &identity("quick-scope", &[self.project.as_str()]),
                "include",
                subject.clone(),
            ),
        ] {
            stream.write(quad).await?;
        }
        Ok(())
    }

    /// The addresses made of the IRIs of `thing` that lead to its page.
    fn addresses(thing: &ThingPage, progress: &mut Progress) -> Vec<String> {
        let mut addresses = Vec::new(); // bounded: THING_NAMES.
        let mut complete = true;
        for iri in thing.thing.iris() {
            let route = IriSlug::new(iri.as_str()).route();
            if route.len() > ADDRESS_BYTES ||
                progress.addresses.len() >= THING_ADDRESSES
            {
                complete = false;
            } else if progress.addresses.insert(route.to_lowercase()) {
                // Of two IRIs that differ only in scheme, final separator or
                // case, the first has the address.
                addresses.push(route);
            }
        }
        progress.unnamed += usize::from(!complete);
        addresses
    }
}

pub(crate) fn fact(
    subject: &NamedNode,
    property: &str,
    value: impl Into<Term>,
) -> Quad {
    Quad::new(
        subject.clone(),
        if property == "type" {
            NamedNode::new_unchecked(RDF_TYPE)
        } else {
            term(property)
        },
        value,
        GraphName::DefaultGraph,
    )
}
