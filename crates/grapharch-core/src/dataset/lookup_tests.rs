use {super::*, crate::dataset::Stage, oxrdf::Quad};

const PROJECT: &str = "urn:test:project";

fn node(name: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("urn:test:{name}"))
}

async fn contribute(
    dataset: &Dataset,
    source: &str,
    revision: &str,
    values: impl IntoIterator<Item = NamedNode>,
) -> Result<()> {
    let attempt = dataset
        .begin_stage(
            PROJECT,
            "urn:test:collector",
            source,
            revision,
            Stage::Collect,
        )
        .await?;
    for value in values {
        attempt
            .push(vec![Quad::new(
                node("subject"),
                node("property"),
                value,
                node(source),
            )])
            .await?;
    }
    attempt.complete().await
}

async fn all(mut rows: Rows) -> Result<Vec<Term>> {
    let mut values = Vec::new();
    while let Some(row) = rows.next().await? {
        values.push(row["value"].clone());
    }
    Ok(values)
}

/// The values of `variable` a SPARQL query finds for `statement`, which a point
/// read must equal.
async fn queried(
    dataset: &Dataset,
    snapshot: &NamedNode,
    variable: &str,
    statement: &str,
) -> Result<Rows> {
    let pattern = Dataset::logical_pattern(snapshot, statement, 0);
    dataset
        .select(format!(
            "SELECT DISTINCT {variable} WHERE {{ {pattern} }}"
        ))
        .await
}

/// The point read, after checking that SPARQL answers the same in the same
/// order.
async fn read(dataset: &Dataset, snapshot: &NamedNode) -> Result<Vec<Term>> {
    let (subject, property) = (node("subject"), node("property"));
    let point =
        all(dataset.values(snapshot, &subject, &property).await?).await?;
    let query = all(queried(
        dataset,
        snapshot,
        "?value",
        &format!("{subject} {property} ?value"),
    )
    .await?)
    .await?;
    assert_eq!(point, query);
    let properties = async |dataset: &Dataset| -> Result<Vec<Term>> {
        let absent = node("absent");
        let predicates = vec![absent, property.clone()];
        let mut rows =
            dataset.properties(snapshot, &subject, predicates).await?;
        let mut values = Vec::new();
        while let Some(row) = rows.next().await? {
            assert_eq!(row["predicate"], property.clone().into());
            values.push(row["value"].clone());
        }
        Ok(values)
    };
    assert_eq!(properties(dataset).await?, query);
    for name in ["a", "b", "c", "d"] {
        for subject in [Some(&subject), None] {
            let object = node(name);
            let found = dataset
                .states(snapshot, subject, property.as_ref(), &object)
                .await?;
            assert_eq!(
                found,
                queried(
                    dataset,
                    snapshot,
                    "?_physical0",
                    &format!(
                        "{} {property} {object}",
                        subject.map_or_else(
                            || "?subject".to_owned(),
                            ToString::to_string
                        )
                    ),
                )
                .await?
                .next()
                .await?
                .is_some()
            );
            assert_eq!(found, point.contains(&object.into()));
        }
    }
    Ok(point)
}

#[tokio::test]
async fn a_point_read_sees_exactly_the_pinned_contributions() -> Result<()> {
    let dataset = Dataset::memory()?;
    contribute(&dataset, "one", "r1", [node("a"), node("b")]).await?;
    contribute(&dataset, "two", "r1", [node("b"), node("c")]).await?;
    let first = dataset.snapshot().await?;
    assert_eq!(read(&dataset, &first).await?.len(), 3);
    // A staged attempt, its replacement and a removal are other snapshots'.
    let staged = dataset
        .begin(PROJECT, "urn:test:collector", "one", "r2")
        .await?;
    staged
        .push(vec![Quad::new(
            node("subject"),
            node("property"),
            node("d"),
            node("one"),
        )])
        .await?;
    assert_eq!(read(&dataset, &first).await?.len(), 3);
    staged.complete().await?;
    let second = dataset.snapshot().await?;
    assert_eq!(read(&dataset, &first).await?.len(), 3);
    assert_eq!(read(&dataset, &second).await?.len(), 3);
    assert!(read(&dataset, &second).await?.contains(&node("d").into()));
    dataset.remove(PROJECT, "urn:test:collector", "two").await?;
    let third = dataset.snapshot().await?;
    assert_eq!(read(&dataset, &third).await?, [node("d").into()]);
    Ok(())
}

#[tokio::test]
async fn a_property_with_many_values_is_streamed() -> Result<()> {
    let dataset = Dataset::memory()?;
    for count in [MAX_VALUES, MAX_VALUES + 1] {
        contribute(
            &dataset,
            "many",
            &format!("{count}"),
            (0..count).map(|index| node(&index.to_string())),
        )
        .await?;
        let snapshot = dataset.snapshot().await?;
        assert_eq!(read(&dataset, &snapshot).await?.len(), count);
    }
    Ok(())
}

#[tokio::test]
async fn a_snapshot_is_pinned_again_only_after_a_write() -> Result<()> {
    let dataset = Dataset::memory()?;
    contribute(&dataset, "one", "r1", [node("a")]).await?;
    let first = dataset.snapshot().await?;
    assert_eq!(dataset.snapshot().await?, first);
    contribute(&dataset, "one", "r2", [node("b")]).await?;
    let second = dataset.snapshot().await?;
    assert_ne!(second, first);
    contribute(&dataset, "one", "r1", [node("a")]).await?;
    assert_eq!(dataset.snapshot().await?, first);
    Ok(())
}

#[tokio::test]
async fn only_an_undeclared_term_that_is_shown_is_rejected() -> Result<()> {
    let dataset = Dataset::memory()?;
    let state = async |revision: &str, predicate: &str| -> Result<_> {
        let attempt = dataset
            .begin_stage(
                PROJECT,
                "urn:test:collector",
                "model.ttl",
                revision,
                Stage::Collect,
            )
            .await?;
        attempt
            .push(vec![Quad::new(
                node("subject"),
                term(predicate),
                node("value"),
                node("graph"),
            )])
            .await?;
        attempt.complete().await?;
        Ok(crate::view::RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(PROJECT).await?,
        ))
    };
    let mistaken = state("one", "noSuchTerm").await?;
    let corrected = state("two", "subject").await?;
    let error = mistaken.require_declared_terms().await.unwrap_err();
    let error = error.to_string();
    assert!(
        error.contains("model.ttl") && error.contains("noSuchTerm"),
        "{error}"
    );
    corrected.require_declared_terms().await
}
