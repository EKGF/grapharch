//! The topics that the page of a file shows.
use {
    super::fixture::{Fixture, harbour},
    crate::{ForeignTerms, PageHome, RdfPageLimits, SubjectBound, Topics},
    anyhow::Result,
    grapharch_class_diagram::ClassDiagrams,
    grapharch_collectors_markdown::GeneratedMarkdownFiles,
    grapharch_core::{
        namespace::term,
        publication_capacity::PublicationCapacity,
    },
    grapharch_documentors_things::ThingPages,
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    oxrdf::NamedNode,
    std::{collections::BTreeMap, sync::Arc},
};

/// The subjects on the page of a file with two terms and an instance, in
/// order, when the website has room for what `capacity` states.
async fn shown(capacity: PublicationCapacity) -> Result<Vec<String>> {
    let fixture = Fixture::of(&[(
        "a.ttl",
        ":Ship a owl:Class . :berth1 a :Berth . :Berth a owl:Class .",
    )])
    .await?;
    let read = fixture.sources(true, SubjectBound::default()).await?;
    let source = &read.sources[0];
    let mut limits = RdfPageLimits::new(capacity, read.sources.iter());
    let known = limits.linked().clone();
    let page = NamedNode::new("urn:test:page")?;
    Topics {
        dataset:        &fixture.dataset,
        writer:         &fixture.writer,
        project:        &fixture.project,
        snapshot:       &fixture
            .dataset
            .snapshot_document_input_for(fixture.project.as_str())
            .await?,
        known:          &known,
        foreign:        &ForeignTerms::read(
            &fixture.dataset,
            &fixture.view().await?,
        )
        .await?,
        prefixes:       &Arc::new(BTreeMap::new()),
        class_diagrams: &ClassDiagrams::local(),
        home:           &PageHome {
            page:    page.clone(),
            title:   "Berths".to_owned(),
            route:   "data/berths/".to_owned(),
            section: None,
        },
        things:         &ThingPages::default(),
    }
    .write(source, &mut limits)
    .await?;
    limits
        .settle(
            &fixture.dataset,
            &fixture.writer,
            &fixture.project,
            &GeneratedMarkdownFiles,
        )
        .await?;
    let fragments = fixture
        .values(&format!(
            "{page} {} ?topic . ?topic {} ?value . ?value {} ?order",
            term("topic"),
            term("fragment"),
            term("order")
        ))
        .await?;
    // The headings and notes between them are not subjects.
    Ok(fragments
        .iter()
        .filter_map(|fragment| {
            ["Berth", "Ship", "berth1"].into_iter().find(|name| {
                AnnotatedTermDocumentor::fragment_identity(
                    &fixture.project,
                    &harbour(name),
                    "en",
                )
                .as_str() ==
                    fragment
            })
        })
        .map(str::to_owned)
        .collect())
}

#[tokio::test]
async fn terms_come_before_instances() -> Result<()> {
    assert_eq!(shown(PublicationCapacity::default()).await?, [
        "Berth", "Ship", "berth1"
    ]);
    Ok(())
}

#[tokio::test]
async fn a_full_website_leaves_out_the_last_subjects() -> Result<()> {
    for entries in 1..=3 {
        let capacity =
            PublicationCapacity { entries, ..PublicationCapacity::default() };
        let shown = shown(capacity).await?;
        assert!(shown.len() < 3, "{entries}: {shown:?}");
        assert!(
            ["Berth", "Ship", "berth1"].starts_with(
                &shown.iter().map(String::as_str).collect::<Vec<_>>()
            ),
            "{entries}: {shown:?}"
        );
    }
    Ok(())
}
