//! Which file documents which subject.
use {
    super::fixture::{Fixture, harbour},
    crate::{ForeignTerms, ModelKind, SubjectBound},
    anyhow::Result,
};

#[tokio::test]
async fn the_first_file_documents_a_subject_that_others_repeat() -> Result<()> {
    let fixture = Fixture::of(&[
        ("a.ttl", ":Berth a owl:Class . :berth1 a :Berth ."),
        ("b.ttl", ":Berth a owl:Class . :berth1 a :Berth ."),
    ])
    .await?;
    let read = fixture.sources(false, SubjectBound::default()).await?;
    let [first, second] = &read.sources[..] else {
        panic!("two files")
    };
    assert_eq!(first.terms, [harbour("Berth")]);
    assert_eq!(first.instances, [harbour("berth1")]);
    assert!(first.home_page && !second.home_page);
    assert!(!second.has_subjects() && second.has_page());
    assert_eq!(second.repeated, [harbour("berth1")]);
    assert!(second.aliases.iter().eq(["a.ttl"]));
    assert_ne!(
        first.page(&fixture.project),
        second.page(&fixture.project)
    );
    Ok(())
}

#[tokio::test]
async fn subjects_beyond_the_bound_are_counted() -> Result<()> {
    let fixture = Fixture::of(&[(
        "a.ttl",
        ":A a owl:Class . :B a owl:Class . :C a owl:Class .",
    )])
    .await?;
    let read = fixture.sources(true, SubjectBound::try_new(2)?).await?;
    assert_eq!(read.sources[0].terms.len(), 2);
    assert_eq!(read.omitted, 1);
    Ok(())
}

#[tokio::test]
async fn an_ontology_stays_in_data_when_there_is_no_home_page() -> Result<()> {
    let fixture = Fixture::of(&[("o.ttl", ":o a owl:Ontology .")]).await?;
    let read = fixture.sources(false, SubjectBound::default()).await?;
    assert!(!read.sources[0].home_page);
    assert_eq!(
        read.sources[0].model,
        Some((ModelKind::Ontology, Some(harbour("o"))))
    );
    Ok(())
}

#[tokio::test]
async fn a_specification_takes_what_the_ontology_defines() -> Result<()> {
    let fixture = Fixture::of(&[(
        "o.ttl",
        ":o a owl:Ontology . :Berth a owl:Class ; rdfs:isDefinedBy :o . \
         :berth1 a :Berth .",
    )])
    .await?;
    let mut read = fixture.sources(true, SubjectBound::default()).await?;
    let foreign =
        ForeignTerms::read(&fixture.dataset, &fixture.view().await?).await?;
    let source = &mut read.sources[0];
    source
        .leave_to_specification(&harbour("o"), &foreign)
        .await?;
    assert!(source.terms.is_empty());
    assert_eq!(source.elsewhere, [harbour("Berth"), harbour("o")]);
    assert_eq!(source.instances, [harbour("berth1")]);
    assert_eq!(source.subject_count(), 3);
    Ok(())
}
