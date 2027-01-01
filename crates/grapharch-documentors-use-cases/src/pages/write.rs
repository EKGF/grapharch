//! Writing the pages as one generated contribution.
use {
    super::{
        body::CaseBody,
        contents::Contents,
        ekgids::Definitions,
        evidence,
        facts::{Facts, MAX_FACTS},
        issues::{Issues, Problem},
        kind::{Kind, Part},
        lifecycle::{current_states, phase},
        model::{Model, Story, UseCase},
        object::{Object, ObjectBody},
        outline::index,
        printed::PrintedUseCases,
        quality::{Quality, described},
        site::{Site, Subject},
        sources::Sources,
        story::StoryBody,
        thing::ThingBody,
        things::Things,
        vocabulary::{COMPANION, FILE_PATH, QUERY_TEXT},
    },
    anyhow::Result,
    async_trait::async_trait,
    grapharch_core::{
        GeneratedMarkdown,
        GeneratedPage,
        OBJECT_MAX_PAGES,
        OTHER_MAX_PAGES,
        WEBSITE_MAX_PAGES,
        dataset::{CONTROL, Dataset, Stage, identity},
        documentor::Documentor,
        limits::{FRAGMENT_BYTES, PAGE_CONTENT_BYTES},
        namespace::{RDF_TYPE, term},
        use_cases::dataset_iri,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    grapharch_documentor_support::object_pages::{
        authored::Authored,
        fit::{LeftOut, PageText},
        kind::ObjectPart,
        layout::{Layout, Size},
        rail::Rail,
        state::ThingState,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::{
        collections::{BTreeMap, BTreeSet},
        sync::atomic::{AtomicUsize, Ordering},
    },
};

/// The documentors whose pages are written after these.
const LATER: [&str; 4] = [
    "urn:grapharch:schemas-documentor",
    "urn:grapharch:datasets-documentor",
    "urn:grapharch:specs-section",
    "urn:grapharch:site-section-landings",
];
const PROCESSOR: &str = "urn:grapharch:use-case-pages-documentor";
const SUBJECT: &str = "http://purl.org/dc/terms/subject";
/// The Markdown of all pages after which each other one is a short one, so
/// that together they never use up what a website can hold.
const PLENTY: usize = 48 * 1024 * 1024;
/// Most Markdown of a page that lists everything, with room for the rest of
/// the statement it is stored in.
const LIST: usize = PAGE_CONTENT_BYTES - 4096;
/// Most Markdown of a page after [`PLENTY`] of it.
const SHORT: usize = 6 * 1024;

/// Document the declared data elements and, when the website has a chapter
/// for them, the use cases of the use case dataset.
pub struct UseCasePagesDocumentor<'a> {
    dataset:   &'a Dataset,
    pages:     &'a dyn GeneratedMarkdown,
    project:   &'a str,
    use_cases: bool,
}

impl<'a> UseCasePagesDocumentor<'a> {
    /// Document the data elements of `project`, and its use cases when the
    /// website shows `use_cases`.
    pub fn new(
        dataset: &'a Dataset,
        pages: &'a dyn GeneratedMarkdown,
        project: &'a str,
        use_cases: bool,
    ) -> Self {
        Self { dataset, pages, project, use_cases }
    }
}

impl UseCasePagesDocumentor<'_> {
    /// Write `issues` when no page is written.
    async fn report(
        writer: &GraphWriter,
        project: &NamedNode,
        snapshot: &NamedNode,
        issues: &Issues,
    ) -> Result<()> {
        if issues.is_empty() {
            return Ok(());
        }
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                project.as_str(),
                &format!("use-case-issues-v1:{snapshot}"),
                Stage::Document,
            )
            .await?;
        if let Err(error) = issues.write(&mut stream, project, PROCESSOR).await
        {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }
}

#[async_trait]
impl Documentor for UseCasePagesDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, pages, project, use_cases } = *self;
        let snapshot = dataset.snapshot_collected_for(project).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        let use_cases = use_cases &&
            view.has_type(&dataset_iri(project), "UseCaseDataset")
                .await?;
        let evidence = evidence::Graph::read(dataset, &view).await?;
        let project = NamedNode::new(project)?;
        let mut issues = Issues::default();
        let sources = Sources::read(&view).await?;
        Definitions::read(&view, &sources)
            .await?
            .check(&project, &mut issues);
        if !use_cases && evidence.is_empty() {
            // Nothing has a page, and an EKGID is checked all the same.
            return Self::report(writer, &project, &snapshot, &issues).await;
        }
        for left_out in evidence.left_out() {
            issues.add(
                Problem::ElementsLeftOut,
                &project,
                left_out.to_owned(),
            );
        }
        let facts = Facts::read(&view).await?;
        if facts.full {
            issues.add(
                Problem::ThingsLeftOut,
                &project,
                format!(
                    "the use cases and what they share state more than the \
                     {MAX_FACTS} facts one website documents; what the others \
                     say is not shown"
                ),
            );
        }
        let authored = Authored::read(&view).await?;
        let model = if use_cases {
            Model::new(&facts, &authored, &project, &mut issues)
        } else {
            Model::default()
        };
        let contents: BTreeMap<NamedNode, Contents> = model
            .cases
            .iter()
            .map(|(iri, case)| {
                (iri.clone(), Contents::of(&facts, &model, case))
            })
            .collect(); // bounded: the facts of the use cases.
        let things = Things::new(
            &facts,
            &model,
            &contents,
            &authored,
            evidence.elements(),
            &mut issues,
        );
        let placed = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project.as_str()).await?,
        );
        let origins = sources.of_markdown(&view).await?;
        let subject = Subject {
            facts:    &facts,
            model:    &model,
            contents: &contents,
            things:   &things,
            evidence: &evidence,
        };
        let mut site =
            Site::read(&placed, &project, &authored, origins, subject).await?;
        let layout =
            Layout::new(&Kind::ORDER, &sizes(&site), room(&placed).await?);
        site.place(&layout);
        let revision = format!("use-case-pages-v5:{snapshot}:{}", layout.room);
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                project.as_str(),
                &revision,
                Stage::Document,
            )
            .await?;
        let output = Output {
            view: &view,
            pages,
            project: &project,
            revision: &revision,
            layout,
            site: &site,
            bytes: AtomicUsize::new(0),
        };
        let written = async {
            output.write(&mut stream, &mut issues).await?;
            issues.write(&mut stream, &project, PROCESSOR).await
        }
        .await;
        if let Err(error) = written {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }
}

/// The pages a website has room for beside the authored ones and those of
/// the documentors that have run.
async fn room(placed: &RevisionView) -> Result<usize> {
    let mut rows = placed
        .dataset()
        .select(format!(
            "SELECT (COUNT(DISTINCT ?page) AS ?count) WHERE {{ {} GRAPH \
             <{CONTROL}> {{ {} ?_attempt0 {} ?writer }} FILTER (?writer NOT \
             IN ({})) }}",
            placed.pattern(&format!("?page a {}", term("Page")), 0),
            Dataset::logical_attempt(0),
            term("collector"),
            [PROCESSOR]
                .iter()
                .chain(&LATER)
                .map(|writer| format!("<{writer}>"))
                .collect::<Vec<_>>()
                .join(", ")
        ))
        .await?;
    let others = match rows.next().await?.as_ref().map(|row| &row["count"]) {
        Some(Term::Literal(count)) => count.value().parse::<usize>()?,
        _ => 0,
    };
    // Two pages list all use cases and all data elements.
    Ok(WEBSITE_MAX_PAGES
        .saturating_sub(others + OTHER_MAX_PAGES)
        .min(OBJECT_MAX_PAGES)
        .saturating_sub(2))
}

/// How many pages the things of each kind have when every part has one.
fn sizes(site: &Site<'_>) -> BTreeMap<Kind, Size> {
    let mut sizes: BTreeMap<Kind, Size> = BTreeMap::new(); // bounded: the kinds.
    let mut add = |body: &dyn ObjectBody| {
        let size = sizes.entry(body.object().kind).or_default();
        size.things += 1;
        size.pages += body.entries().iter().filter(|entry| entry.shown).count();
    };
    for case in site.model.cases.values() {
        let contents = &site.contents[&case.object.iri];
        add(&CaseBody { site, case, contents, notes: &[] });
    }
    for story in site.model.stories.values() {
        add(&StoryBody {
            site,
            story,
            quality: Quality::of(site.facts, &story.object.iri),
            queries: Vec::new(),
            notes: Vec::new(),
        });
    }
    for thing in site.things.all.values() {
        add(&ThingBody { site, thing });
    }
    sizes
}

/// One page before it is written.
struct Page<'a> {
    id:      NamedNode,
    title:   &'a str,
    route:   &'a str,
    body:    String,
    section: &'static str,
    class:   &'static str,
    parent:  Option<NamedNode>,
    /// Whether the page is on the website only.
    web:     bool,
    facts:   Vec<(NamedNode, Term)>, // bounded: a handful of facts.
    /// Its parts, as they are when there is no room for them.
    // bounded: Kind::parts.
    parts: Vec<LeftOut>,
}

struct Output<'a> {
    view:     &'a RevisionView,
    pages:    &'a dyn GeneratedMarkdown,
    project:  &'a NamedNode,
    revision: &'a str,
    layout:   Layout<Kind>,
    site:     &'a Site<'a>,
    /// The Markdown written so far.
    bytes:    AtomicUsize,
}

impl Output<'_> {
    async fn write(
        &self,
        stream: &mut ContributionStream,
        issues: &mut Issues,
    ) -> Result<()> {
        for kind in self.layout.together() {
            issues.add(
                Problem::PartsOnOnePage,
                self.project,
                format!(
                    "the website has room for {} pages of use cases and what \
                     they share, so the parts of each {} are together on its \
                     own page",
                    self.layout.room,
                    kind.name()
                ),
            );
        }
        for short in self.layout.short() {
            issues.no_room(self.project, short.kind, short.things, short.of);
        }
        let site = self.site;
        let objects = site
            .model
            .cases
            .keys()
            .chain(site.model.stories.keys())
            .chain(site.things.all.keys());
        let states: BTreeSet<&NamedNode> = objects
            .flat_map(|iri| current_states(site.facts, iri))
            .collect(); // bounded: the states in use.
        for state in states {
            ThingState {
                iri:   state,
                title: site.facts.title(state),
                phase: phase(site.facts, state),
            }
            .write(stream, self.project.as_str())
            .await?;
        }
        if !site.model.cases.is_empty() {
            self.chapter(stream, issues).await?;
        }
        for case in site.model.cases.values() {
            self.case(stream, case, issues).await?;
        }
        for story in site.model.stories.values() {
            self.story(stream, story, issues).await?;
        }
        if !site.evidence.is_empty() {
            self.page(
                stream,
                Page {
                    id:      self.elements(),
                    title:   "Data Elements",
                    route:   &site.elements,
                    body:    evidence::inventory(site)?,
                    section: Kind::DataElement.section(),
                    class:   "SectionIndexPage",
                    parent:  None,
                    web:     false,
                    facts:   vec![(
                        term("printedBody"),
                        Literal::new_simple_literal(evidence::printed(site)?)
                            .into(),
                    )],
                    parts:   Vec::new(),
                },
                issues,
            )
            .await?;
        }
        for thing in site.things.all.values() {
            self.object(stream, &ThingBody { site, thing }, issues)
                .await?;
        }
        Ok(())
    }

    /// The page of all use cases.
    fn root(&self) -> NamedNode {
        identity("use-cases-index", &[self.project.as_str()])
    }

    /// The page of all data elements.
    fn elements(&self) -> NamedNode {
        identity("data-elements-index", &[self.project.as_str()])
    }

    async fn chapter(
        &self,
        stream: &mut ContributionStream,
        issues: &mut Issues,
    ) -> Result<()> {
        let (facts, model) = (self.site.facts, self.site.model);
        self.page(
            stream,
            Page {
                id:      self.root(),
                title:   "Use cases",
                route:   &self.site.root,
                body:    index(self.site)?,
                section: Kind::UseCase.section(),
                class:   "SectionIndexPage",
                parent:  None,
                web:     false,
                facts:   vec![
                    (
                        NamedNode::new_unchecked(RDF_TYPE),
                        term("ChapterLandingPage").into(),
                    ),
                    (
                        term("printedBody"),
                        Literal::new_simple_literal(
                            PageText::within(
                                PrintedUseCases {
                                    facts,
                                    model,
                                    route: &self.site.root,
                                }
                                .markdown(),
                                LIST,
                                &[],
                            )?
                            .text,
                        )
                        .into(),
                    ),
                ],
                parts:   Vec::new(),
            },
            issues,
        )
        .await
    }

    async fn case(
        &self,
        stream: &mut ContributionStream,
        case: &UseCase,
        issues: &mut Issues,
    ) -> Result<()> {
        let site = self.site;
        let iri = &case.object.iri;
        if !described(site.facts, iri) {
            issues.add(
                Problem::NoDescription,
                iri,
                format!(
                    "use case {:?} is not described",
                    case.object.title
                ),
            );
        }
        let contents = &site.contents[iri];
        let body = CaseBody {
            site,
            case,
            contents,
            notes: &self.notes(iri).await?,
        };
        self.object(stream, &body, issues).await
    }

    async fn story(
        &self,
        stream: &mut ContributionStream,
        story: &Story,
        issues: &mut Issues,
    ) -> Result<()> {
        let site = self.site;
        let iri = &story.object.iri;
        story.check_aims(site.facts, issues);
        story.check_contributions(site.facts, issues);
        let mut queries = Vec::new(); // bounded: one story's implementations.
        for implementation in site.queries(iri) {
            let text = NamedNode::new_unchecked(QUERY_TEXT);
            if let Some(text) = self.text(implementation, &text).await? {
                queries.push((implementation.clone(), text));
            }
        }
        let body = StoryBody {
            site,
            story,
            quality: Quality::of(site.facts, iri),
            queries,
            notes: self.notes(iri).await?,
        };
        self.object(stream, &body, issues).await
    }

    /// Write the rail of one thing and the pages that show it.
    async fn object(
        &self,
        stream: &mut ContributionStream,
        body: &(dyn ObjectBody + Sync),
        issues: &mut Issues,
    ) -> Result<()> {
        let project = self.project.as_str();
        let object = body.object();
        if !self.site.has_page(object) {
            return Ok(());
        }
        let site = self.site;
        let rail = Rail::new(
            project,
            object,
            body.entries(),
            &site.by_title(current_states(site.facts, &object.iri)),
            self.layout.apart(object.kind),
        );
        rail.write(stream, project).await?;
        for parts in rail.pages() {
            let part = parts[0];
            let route = part.beneath(&object.route);
            let mut facts = rail.on(part);
            let title;
            let (class, parent) = if part == Part::Overview {
                title = object.title.clone();
                facts.push((
                    NamedNode::new_unchecked(SUBJECT),
                    object.iri.clone().into(),
                ));
                (object.kind.page_class(), self.above(object))
            } else {
                title = format!("{} · {}", part.label(), object.title);
                // Its trail already names the thing it is a part of.
                facts.push((
                    term("breadcrumbLabel"),
                    Literal::new_simple_literal(part.label()).into(),
                ));
                (
                    "ObjectPartPage",
                    object.page(project, Part::Overview),
                )
            };
            self.page(
                stream,
                Page {
                    id: object.page(project, part),
                    title: &title,
                    route: &route,
                    body: body.markdown(&parts, &route, issues)?,
                    section: object.kind.section(),
                    class,
                    parent: Some(parent),
                    web: true,
                    facts,
                    parts: rail
                        .entries
                        .iter()
                        .filter(|entry| parts.contains(&entry.part))
                        .map(LeftOut::of)
                        .collect(),
                },
                issues,
            )
            .await?;
        }
        Ok(())
    }

    /// The page above that of `object`: the use case it is shown in, or the
    /// list of its kind.
    fn above(&self, object: &Object) -> NamedNode {
        let case = match object.kind {
            Kind::DataElement => return self.elements(),
            Kind::UseCase => {
                self.site
                    .model
                    .cases
                    .get(&object.iri)
                    .and_then(|case| case.parent.as_ref())
            },
            _ => object.home.as_ref(),
        };
        case.map_or_else(
            || self.root(),
            |case| {
                Object::page_of(
                    self.project.as_str(),
                    Kind::UseCase,
                    case,
                    Part::Overview,
                )
            },
        )
    }

    /// The Markdown files that belong to `owner`, by path.
    async fn notes(&self, owner: &NamedNode) -> Result<Vec<(String, String)>> {
        let mut notes = Vec::new(); // bounded: the files of one owner.
        for file in self.site.facts.nodes(owner, COMPANION) {
            if let Some(path) = self.site.facts.text(file, FILE_PATH) &&
                let Some(text) =
                    self.text(file, &term("documentText")).await?
            {
                notes.push((path.to_owned(), text));
            }
        }
        notes.sort();
        Ok(notes)
    }

    /// The first text of `property`, in value order.
    async fn text(
        &self,
        subject: &NamedNode,
        property: &NamedNode,
    ) -> Result<Option<String>> {
        let mut rows = self.view.objects_by(subject, property).await?;
        let mut found: Option<String> = None;
        while let Some(row) = rows.next().await? {
            if let Term::Literal(value) = &row["value"] &&
                found.as_deref().is_none_or(|known| value.value() < known)
            {
                found = Some(value.value().to_owned());
            }
        }
        Ok(found)
    }

    async fn page(
        &self,
        stream: &mut ContributionStream,
        page: Page<'_>,
        issues: &mut Issues,
    ) -> Result<()> {
        // A list of everything has the most to say, and is one page.
        let most = if page.class == "SectionIndexPage" {
            LIST
        } else if self.bytes.load(Ordering::Relaxed) > PLENTY {
            SHORT
        } else {
            FRAGMENT_BYTES
        };
        let body = PageText::within(page.body, most, &page.parts)?;
        self.bytes.fetch_add(body.text.len(), Ordering::Relaxed);
        if body.cut {
            issues.add(
                Problem::PageTooLong,
                &page.id,
                format!("{} is longer than a page can be", page.route),
            );
        }
        self.pages
            .whole_page(self.project.as_str(), PROCESSOR, GeneratedPage {
                source:   page.id.as_str(),
                id:       &page.id,
                path:     &format!("{}index.md", page.route),
                title:    page.title,
                route:    page.route,
                body:     body.text,
                revision: self.revision.to_owned(),
            })?
            .produce(stream)
            .await?;
        let mut facts = page.facts;
        facts.extend([
            (term("section"), term(page.section).into()),
            (
                NamedNode::new_unchecked(RDF_TYPE),
                term(page.class).into(),
            ),
        ]);
        if page.web {
            // The chapter page prints a summary of the use cases.
            facts.push((term("websiteOnly"), Literal::from(true).into()));
        }
        if let Some(parent) = page.parent {
            facts.push((term("parentTopic"), parent.into()));
        }
        for (predicate, object) in facts {
            stream
                .write(Quad::new(
                    page.id.clone(),
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        Ok(())
    }
}
