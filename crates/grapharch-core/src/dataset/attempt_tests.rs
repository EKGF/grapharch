use {
    super::*,
    oxrdf::{GraphName, Literal},
};

#[tokio::test]
async fn version_comparison_binds_existing_attempt_and_skips_unrelated_versions()
-> anyhow::Result<()> {
    let dataset = Dataset::memory()?;
    let quad = Quad::new(
        NamedNode::new("urn:subject")?,
        NamedNode::new("urn:predicate")?,
        Literal::new_simple_literal("value"),
        GraphName::DefaultGraph,
    );
    let first = dataset
        .begin("urn:project", "urn:processor", "source", "r1")
        .await?;
    let first_id = first.id.clone();
    first.push(vec![quad.clone()]).await?;
    first.complete().await?;
    let first_snapshot = dataset.snapshot_for("urn:project").await?;
    let equal = dataset
        .begin("urn:project", "urn:processor", "source", "r1")
        .await?;
    equal.push(vec![quad.clone()]).await?;
    let inspection = equal.clone();
    dataset
        .run(move |store| {
            store.transaction::<_, io::Error>(|transaction| {
                let previous = inspection
                    .previous_data(&transaction)?
                    .expect("existing version");
                assert_eq!(previous, first_id);
                assert!(!inspection.differs_from(&transaction, &previous)?);
                Ok(())
            })?;
            Ok(())
        })
        .await?;
    equal.complete().await?;
    assert_eq!(
        first_snapshot,
        dataset.snapshot_for("urn:project").await?
    );
    // An existing contribution elsewhere must not trigger a cold version's
    // set comparison, regardless of its source identity or physical graphs.
    let cold = dataset
        .begin("urn:project", "urn:other", "unrelated", "r1")
        .await?;
    let inspection = cold.clone();
    dataset
        .run(move |store| {
            store.transaction::<_, io::Error>(|transaction| {
                assert!(inspection.previous_data(&transaction)?.is_none());
                Ok(())
            })?;
            Ok(())
        })
        .await?;
    cold.push(vec![quad]).await?;
    cold.complete().await?;
    Ok(())
}

#[tokio::test]
async fn the_first_record_of_a_run_stands_for_its_revision()
-> anyhow::Result<()> {
    let dataset = Dataset::memory()?;
    let mut snapshots = Vec::new();
    for (run, record) in [("one", true), ("two", true), ("three", false)] {
        let mut attempt = dataset
            .begin("urn:project", "urn:processor", "source", "r1")
            .await?;
        if record {
            attempt.records_run();
        }
        attempt
            .push(vec![Quad::new(
                NamedNode::new("urn:subject")?,
                term("source"),
                Literal::new_simple_literal(run),
                GraphName::DefaultGraph,
            )])
            .await?;
        assert_eq!(attempt.complete().await.is_ok(), record);
        if record {
            snapshots.push(dataset.snapshot_for("urn:project").await?);
        }
    }
    assert_eq!(snapshots[0], snapshots[1]);
    let view = crate::view::RevisionView::new(dataset, snapshots[1].clone());
    let subject = NamedNode::new("urn:subject")?;
    assert_eq!(view.text(&subject, "source").await?, "one");
    Ok(())
}

#[tokio::test]
async fn invalid_or_conflicting_version_data_pointers_are_rejected()
-> anyhow::Result<()> {
    let dataset = Dataset::memory()?;
    let attempt = dataset
        .begin("urn:project", "urn:processor", "source", "r1")
        .await?;
    dataset
        .run(move |store| {
            store.transaction::<_, io::Error>(|mut transaction| {
                let invalid = Quad::new(
                    attempt.version.clone(),
                    term("data"),
                    Literal::new_simple_literal("not an IRI"),
                    NamedNode::new_unchecked(CONTROL),
                );
                transaction.insert(invalid.as_ref())?;
                assert!(attempt.previous_data(&transaction).is_err());
                transaction.remove(invalid.as_ref())?;
                for id in ["urn:previous:one", "urn:previous:two"] {
                    transaction.insert(
                        Quad::new(
                            attempt.version.clone(),
                            term("data"),
                            NamedNode::new_unchecked(id),
                            NamedNode::new_unchecked(CONTROL),
                        )
                        .as_ref(),
                    )?;
                }
                assert!(attempt.previous_data(&transaction).is_err());
                Ok(())
            })?;
            Ok(())
        })
        .await?;
    Ok(())
}
