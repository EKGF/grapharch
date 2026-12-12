use {
    super::*,
    crate::publication::{
        collectors::markdown::GeneratedMarkdownFiles,
        core::{dataset::identity, view::RevisionView},
    },
    oxrdf::{Literal, Term},
};

async fn source(
    writer: &GraphWriter,
    revision: &str,
    member: bool,
) -> Result<()> {
    let p = NamedNode::new("urn:code-test:project")?;
    let package = NamedNode::new("urn:code-test:package")?;
    let root = NamedNode::new("urn:code-test:root")?;
    let file = NamedNode::new("urn:code-test:file")?;
    let declaration = NamedNode::new("urn:code-test:item")?;
    let mut stream = writer
        .begin(
            p.as_str(),
            "urn:code-test:collector",
            "urn:code-test:source",
            revision,
        )
        .await?;
    let facts: [(NamedNode, NamedNode, Term); 8] = [
        (
            p.clone(),
            term("codePackage"),
            package.clone().into(),
        ),
        (
            package.clone(),
            NamedNode::new("http://usefulinc.com/ns/doap#name")?,
            Literal::new_simple_literal("catalog").into(),
        ),
        (package, term("rustModule"), root.clone().into()),
        (
            root.clone(),
            term("rustQualifiedName"),
            Literal::new_simple_literal("catalog").into(),
        ),
        (
            root.clone(),
            term("rustKind"),
            Literal::new_simple_literal("library").into(),
        ),
        (
            root.clone(),
            term("rustSourceFile"),
            file.clone().into(),
        ),
        (
            root.clone(),
            term("sourceLine"),
            Literal::from(1).into(),
        ),
        (
            file.clone(),
            term("sourcePath"),
            Literal::new_simple_literal("src/lib.rs").into(),
        ),
    ];
    for (s, predicate, o) in facts {
        stream
            .write(Quad::new(
                s,
                predicate,
                o,
                GraphName::DefaultGraph,
            ))
            .await?;
    }
    if member {
        let facts: [(NamedNode, NamedNode, Term); 5] = [
            (
                root,
                term("rustDeclaration"),
                declaration.clone().into(),
            ),
            (
                declaration.clone(),
                term("rustQualifiedName"),
                Literal::new_simple_literal("catalog::Token").into(),
            ),
            (
                declaration.clone(),
                term("rustKind"),
                Literal::new_simple_literal("struct").into(),
            ),
            (
                declaration.clone(),
                term("rustSourceFile"),
                file.into(),
            ),
            (
                declaration,
                term("sourceLine"),
                Literal::from(2).into(),
            ),
        ];
        for (s, predicate, o) in facts {
            stream
                .write(Quad::new(
                    s,
                    predicate,
                    o,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
    }
    stream.complete().await?;
    Ok(())
}

#[tokio::test]
async fn unchanged_pages_are_reused_and_removed_items_retire_without_losing_history()
-> Result<()> {
    let dataset = Dataset::memory()?;
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 16, 4 * 1024 * 1024)?;
    let project = NamedNode::new("urn:code-test:project")?;
    source(&writer, "first", true).await?;
    document(
        &dataset,
        &writer,
        &GeneratedMarkdownFiles,
        &project,
    )
    .await?;
    let before = dataset.snapshot_for(project.as_str()).await?;
    document(
        &dataset,
        &writer,
        &GeneratedMarkdownFiles,
        &project,
    )
    .await?;
    assert_eq!(
        before,
        dataset.snapshot_for(project.as_str()).await?
    );
    let page = identity("code-reference-page", &[
        project.as_str(),
        "code/rust/catalog/library/struct/catalog/Token/",
    ]);
    source(&writer, "second", false).await?;
    document(
        &dataset,
        &writer,
        &GeneratedMarkdownFiles,
        &project,
    )
    .await?;
    let current = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project.as_str()).await?,
    );
    assert!(!current.has_type(&page, "CodeReferencePage").await?);
    let historical = RevisionView::new(dataset, before);
    assert!(historical.has_type(&page, "CodeReferencePage").await?);
    drop(writer);
    worker.await??;
    Ok(())
}
