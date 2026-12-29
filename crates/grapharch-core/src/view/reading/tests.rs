//! A page and an RDF file that describe one subject.
use {
    super::super::RevisionView,
    crate::{
        dataset::{Dataset, Stage},
        namespace::{RDF_TYPE, term},
    },
    anyhow::Result,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

const PROJECT: &str = "urn:reading-test:project";

fn node(iri: &str) -> NamedNode { NamedNode::new_unchecked(iri) }
fn subject() -> NamedNode { node("https://example.test/harbour/") }
fn title() -> NamedNode { node("http://purl.org/dc/terms/title") }
fn text(value: &str) -> Term { Literal::new_simple_literal(value).into() }
fn tagged(value: &str, tag: &str) -> Term {
    Literal::new_language_tagged_literal_unchecked(value, tag).into()
}

/// What one file, or a stage of the build, states of the subject.
struct Contribution<'a> {
    file:   &'a str,
    stage:  Stage,
    stated: &'a [(NamedNode, Term)],
}

impl<'a> Contribution<'a> {
    fn new(
        file: &'a str,
        stage: Stage,
        stated: &'a [(NamedNode, Term)],
    ) -> Self {
        Self { file, stage, stated }
    }
}

async fn view(contributions: &[Contribution<'_>]) -> Result<RevisionView> {
    let dataset = Dataset::memory()?;
    for Contribution { file, stage, stated } in contributions {
        let attempt = dataset
            .begin_stage(
                PROJECT,
                &format!("urn:reading-test:{file}"),
                file,
                "r1",
                *stage,
            )
            .await?;
        attempt
            .push(
                stated
                    .iter()
                    .map(|(predicate, value)| {
                        Quad::new(
                            subject(),
                            predicate.clone(),
                            value.clone(),
                            GraphName::DefaultGraph,
                        )
                    })
                    .collect(),
            )
            .await?;
        attempt.complete().await?;
    }
    let snapshot = dataset.snapshot_for(PROJECT).await?;
    Ok(RevisionView::new(dataset, snapshot))
}

async fn page_only(stated: &[(NamedNode, Term)]) -> Result<RevisionView> {
    view(&[Contribution::new("guide.md", Stage::Collect, stated)]).await
}

fn page(value: Term) -> [(NamedNode, Term); 2] {
    [(term("sourcePath"), text("guide.md")), (title(), value)]
}

#[tokio::test]
async fn a_page_and_its_resource_each_keep_their_title() -> Result<()> {
    let view = view(&[
        Contribution::new("a.ttl", Stage::Collect, &[
            (title(), tagged("Harbour ontology", "en")),
            (title(), tagged("Havenontologie", "nl")),
        ]),
        Contribution::new("guide.md", Stage::Collect, &page(text("Guide"))),
    ])
    .await?;
    assert_eq!(
        view.optional_by(&subject(), &title()).await?,
        Some(tagged("Harbour ontology", "en"))
    );
    assert_eq!(view.page_values(&subject(), &title()).await?, [
        text("Guide"),
        tagged("Harbour ontology", "en"),
        tagged("Havenontologie", "nl"),
    ]);
    assert_eq!(
        view.values_beside_page(&subject(), &title()).await?.len(),
        2
    );
    Ok(())
}

#[tokio::test]
async fn the_only_title_is_that_of_the_page_and_the_resource() -> Result<()> {
    for file in ["guide.md", "a.ttl"] {
        let stated = page(text("Guide"));
        let stated = if file == "guide.md" {
            &stated[..]
        } else {
            &stated[1..]
        };
        let view =
            view(&[Contribution::new(file, Stage::Collect, stated)]).await?;
        assert_eq!(
            view.optional_by(&subject(), &title()).await?,
            Some(text("Guide"))
        );
        assert_eq!(view.page_values(&subject(), &title()).await?, [
            text("Guide")
        ]);
        assert_eq!(
            view.values_beside_page(&subject(), &title())
                .await?
                .is_empty(),
            file == "guide.md"
        );
    }
    Ok(())
}

#[tokio::test]
async fn of_two_titles_in_one_language_data_has_the_first() -> Result<()> {
    let one = [(title(), tagged("Port", "en"))];
    let other = [(title(), tagged("Harbour", "en"))];
    let view = view(&[
        Contribution::new("a.ttl", Stage::Collect, &one),
        Contribution::new("b.ttl", Stage::Collect, &other),
    ])
    .await?;
    let expected = tagged("Harbour", "en");
    assert_eq!(
        view.optional_by(&subject(), &title()).await?,
        Some(expected.clone())
    );
    for values in [
        view.page_values(&subject(), &title()).await?,
        view.values_beside_page(&subject(), &title()).await?,
    ] {
        assert_eq!(values.first(), Some(&expected));
    }
    Ok(())
}

#[tokio::test]
async fn two_titles_in_the_configuration_are_an_error() -> Result<()> {
    let kind = node(RDF_TYPE);
    let one = [
        (kind.clone(), term("Target").into()),
        (title(), tagged("Port", "en")),
    ];
    let other = [(title(), tagged("Harbour", "en"))];
    let view = view(&[
        Contribution::new("a.ttl", Stage::Collect, &one),
        Contribution::new("b.ttl", Stage::Collect, &other),
    ])
    .await?;
    let error = view.optional_by(&subject(), &title()).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("has more than one dct:title: \"Port\" in a.ttl"),
        "{error}"
    );
    // A page about an ontology does not make that a configuration.
    let page = [
        (term("sourcePath"), text("guide.md")),
        (kind, term("Target").into()),
    ];
    let beside = page_only(&page).await?;
    assert!(!beside.is_configuration(&subject()).await?);
    Ok(())
}

#[tokio::test]
async fn a_language_is_chosen_in_a_fixed_order() -> Result<()> {
    let stated = [
        (title(), text(" ")),
        (title(), tagged("Port", "fr")),
        (title(), text("Harbor")),
        (title(), tagged("Harbour", "en-GB")),
    ];
    let view =
        view(&[Contribution::new("a.ttl", Stage::Collect, &stated)]).await?;
    assert_eq!(
        view.optional_by(&subject(), &title()).await?,
        Some(tagged("Harbour", "en-GB"))
    );
    assert_eq!(view.page_values(&subject(), &title()).await?, [
        tagged("Harbour", "en-GB"),
        text("Harbor"),
        tagged("Port", "fr"),
        text(" "),
    ]);
    Ok(())
}

#[tokio::test]
async fn a_file_places_a_page_that_does_not_place_itself() -> Result<()> {
    let order = |value: u32| -> Term { Literal::from(value).into() };
    let read = |value: &Term| {
        match value {
            Term::Literal(text) => text.value().parse::<u32>().ok(),
            _ => None,
        }
    };
    for (own, expected) in [(999, 3), (5, 5)] {
        let stated = [
            (term("sourcePath"), text("guide.md")),
            (term("navigationOrder"), order(own)),
        ];
        let made = [(term("navigationOrder"), order(1))];
        let hint = [
            (term("navigationOrder"), order(3)),
            (term("navigationOrder"), text("first")),
        ];
        let view = view(&[
            Contribution::new("made", Stage::Document, &made),
            Contribution::new("a.ttl", Stage::Collect, &hint),
            Contribution::new("guide.md", Stage::Collect, &stated),
        ])
        .await?;
        assert_eq!(
            view.page_setting(&subject(), "navigationOrder", Some("999"), read)
                .await?,
            Some(expected)
        );
    }
    Ok(())
}
