//! Writing the use case pages as one generated contribution.
use {
    super::{
        body::{CaseBody, queries},
        contents::Contents,
        facts::Facts,
        issues::{Issues, Problem},
        model::Model,
        outline::index,
        part::{Part, Rail},
        printed::PrintedUseCases,
        quality::{Quality, described},
        retired,
        routes::ROOT,
        site::Site,
        story::StoryBody,
        vocabulary::{COMPANION, FILE_PATH, QUERY_TEXT},
    },
    anyhow::Result,
    grapharch_core::{
        GeneratedMarkdown,
        GeneratedPage,
        dataset::{Dataset, Stage, identity},
        namespace::{RDF_TYPE, term},
        use_cases::dataset_iri,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

const PROCESSOR: &str = "urn:grapharch:use-case-pages-documentor";
const SUBJECT: &str = "http://purl.org/dc/terms/subject";

/// Document the use cases of the use case dataset, or nothing when the
/// sources have none.
pub async fn document(
    dataset: &Dataset,
    writer: &GraphWriter,
    pages: &dyn GeneratedMarkdown,
    project: &str,
) -> Result<()> {
    let snapshot = dataset.snapshot_collected_for(project).await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    if !view
        .has_type(&dataset_iri(project), "UseCaseDataset")
        .await?
    {
        return Ok(());
    }
    let project = NamedNode::new(project)?;
    let mut issues = Issues::default();
    retired::report(&view, &project, &mut issues).await?;
    let facts = Facts::read(&view).await?;
    let model = Model::new(&facts, &mut issues)?;
    if model.cases.is_empty() {
        return Ok(());
    }
    // Data element pages, which these pages link to, are generated too.
    let placed = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project.as_str()).await?,
    );
    let site = Site::read(&placed, &project, &facts, &model).await?;
    let revision = format!("use-case-pages-v1:{snapshot}");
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
        site: &site,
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

/// One page before it is written.
struct Page<'a> {
    id:     NamedNode,
    title:  String,
    route:  &'a str,
    body:   String,
    class:  &'static str,
    parent: Option<NamedNode>,
    facts:  Vec<(NamedNode, Term)>, // bounded: a handful of facts.
}

/// Its trail already names the use case, so a part or story is not named
/// with it there.
fn trail_label(label: &str) -> (NamedNode, Term) {
    (
        term("breadcrumbLabel"),
        Literal::new_simple_literal(label).into(),
    )
}

struct Output<'a> {
    view:     &'a RevisionView,
    pages:    &'a dyn GeneratedMarkdown,
    project:  &'a NamedNode,
    revision: &'a str,
    site:     &'a Site<'a>,
}

impl Output<'_> {
    async fn write(
        &self,
        stream: &mut ContributionStream,
        issues: &mut Issues,
    ) -> Result<()> {
        let project = self.project.as_str();
        let model = self.site.model;
        let facts = self.site.facts;
        let root = identity("use-cases-index", &[project]);
        self.page(stream, Page {
            id:     root.clone(),
            title:  "Use cases".to_owned(),
            route:  ROOT,
            body:   index(self.site)?,
            class:  "SectionIndexPage",
            parent: None,
            facts:  vec![
                (
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("ChapterLandingPage").into(),
                ),
                (
                    term("printedBody"),
                    Literal::new_simple_literal(
                        PrintedUseCases { facts, model }.markdown(),
                    )
                    .into(),
                ),
            ],
        })
        .await?;
        for case in model.cases.values() {
            let contents = Contents::of(facts, model, case);
            let quality = Quality::of(facts, case, &contents);
            let rail = Rail::new(project, facts, case, &contents, &quality);
            rail.write(stream, project, case).await?;
            if !described(facts, &case.iri) {
                issues.add(
                    Problem::NoDescription,
                    &case.iri,
                    format!("use case {:?} is not described", case.title),
                );
            }
            let notes = self.notes(&case.iri).await?;
            let body = CaseBody {
                site: self.site,
                case,
                contents: &contents,
                quality: &quality,
                notes: &notes,
            };
            let overview = Part::Overview.page(project, &case.iri);
            for part in Part::ALL {
                if !rail.shows(part) {
                    continue;
                }
                let mut page_facts = rail.on(part, case);
                let (title, class, parent) = if part == Part::Overview {
                    page_facts.push((
                        NamedNode::new_unchecked(SUBJECT),
                        case.iri.clone().into(),
                    ));
                    let parent = case.parent.as_ref().map_or_else(
                        || root.clone(),
                        |parent| Part::Overview.page(project, parent),
                    );
                    (case.title.clone(), "UseCasePage", parent)
                } else {
                    page_facts.push(trail_label(part.label()));
                    (
                        format!("{} · {}", part.label(), case.title),
                        "UseCasePartPage",
                        overview.clone(),
                    )
                };
                self.page(stream, Page {
                    id: part.page(project, &case.iri),
                    title,
                    route: &part.route(case),
                    body: body.part(part, issues)?,
                    class,
                    parent: Some(parent),
                    facts: page_facts,
                })
                .await?;
            }
            for story in case
                .stories
                .iter()
                .filter_map(|iri| model.stories.get(iri))
                .filter(|story| story.use_case == case.iri)
            {
                if !described(facts, &story.iri) {
                    issues.add(
                        Problem::StoryNoDescription,
                        &story.iri,
                        format!("story {:?} is not described", story.title),
                    );
                }
                let mut texts = Vec::new(); // bounded: one story's implementations.
                for implementation in queries(self.site, &story.iri) {
                    if let Some(text) = self
                        .text(
                            implementation,
                            &NamedNode::new_unchecked(QUERY_TEXT),
                        )
                        .await?
                    {
                        texts.push((implementation.clone(), text));
                    }
                }
                let notes = self.notes(&story.iri).await?;
                let body = StoryBody {
                    site: self.site,
                    story,
                    queries: &texts,
                    notes: &notes,
                }
                .markdown(issues)?;
                let mut page_facts = rail.on(Part::Stories, case);
                page_facts.push((
                    NamedNode::new_unchecked(SUBJECT),
                    story.iri.clone().into(),
                ));
                page_facts.push(trail_label(&story.title));
                self.page(stream, Page {
                    id: identity("use-case-story-page", &[
                        project,
                        story.iri.as_str(),
                    ]),
                    title: format!("{} · {}", story.title, case.title),
                    route: &story.route,
                    body,
                    class: "StoryPage",
                    parent: Some(Part::Stories.page(project, &case.iri)),
                    facts: page_facts,
                })
                .await?;
            }
        }
        Ok(())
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
    ) -> Result<()> {
        self.pages
            .page(self.project.as_str(), PROCESSOR, GeneratedPage {
                source:   page.id.as_str(),
                id:       &page.id,
                path:     &format!("{}index.md", page.route),
                title:    &page.title,
                route:    page.route,
                body:     page.body,
                revision: self.revision.to_owned(),
            })?
            .produce(stream)
            .await?;
        let mut facts = page.facts;
        facts.extend([
            (term("section"), term("UseCasesSection").into()),
            (
                NamedNode::new_unchecked(RDF_TYPE),
                term(page.class).into(),
            ),
        ]);
        if let Some(parent) = page.parent {
            // The chapter page prints a summary of everything beneath it.
            facts.push((term("websiteOnly"), Literal::from(true).into()));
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
