use {
    super::*,
    grapharch_core::{dataset::Dataset, namespace::term, writer::GraphWriter},
    oxrdf::{GraphName, Quad},
};

const PROJECT: &str = "urn:p";

fn iri(name: &str) -> NamedNode { NamedNode::new_unchecked(name) }

/// A target of the project: its name, its renderer, and whether it states an
/// address and contains another target.
type Target = (&'static str, Renderer, bool, bool);

/// Targets, and the site among them that is expected.
type Case = (&'static [Target], Option<(&'static str, bool)>);

/// The site among `targets`, and whether its address is stated.
async fn site(targets: &[Target]) -> Result<Option<(String, bool)>> {
    let dataset = Dataset::memory()?;
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
    let mut stream = writer.begin(PROJECT, PROJECT, PROJECT, "test").await?;
    let state = |subject: &str, property: &str, value: NamedNode| {
        Quad::new(
            iri(subject),
            term(property),
            value,
            GraphName::DefaultGraph,
        )
    };
    for (name, renderer, addressed, contains) in targets {
        stream.write(state(PROJECT, "target", iri(name))).await?;
        stream
            .write(state(name, "renderer", renderer.iri()))
            .await?;
        if *addressed {
            let address = iri("https://example.org/");
            stream.write(state(name, "publicationUrl", address)).await?;
        }
        if *contains {
            let contained = iri("urn:contained");
            stream
                .write(state(name, "containsTarget", contained))
                .await?;
        }
    }
    stream.complete().await?;
    drop(writer);
    worker.await??;
    let view = RevisionView::new(dataset.clone(), dataset.snapshot().await?);
    Ok(
        SiteTarget::of(&view, &iri(PROJECT)).await?.map(|site| {
            (
                site.iri().as_str().to_owned(),
                site.is_addressed(),
            )
        }),
    )
}

#[tokio::test]
async fn the_site_is_the_website_that_the_others_are_published_in() -> Result<()>
{
    use Renderer::{Specification, Website};
    const SPECIFICATION: Target = ("urn:spec", Specification, false, false);
    let cases: [Case; 6] = [
        (
            &[("urn:a", Website, false, false)],
            Some(("urn:a", false)),
        ),
        // One with an address comes before one without.
        (
            &[
                ("urn:a", Website, false, false),
                ("urn:b", Website, true, false),
            ],
            Some(("urn:b", true)),
        ),
        (&[SPECIFICATION], None),
        // A website beside the specification is another output.
        (
            &[SPECIFICATION, ("urn:a", Website, true, false)],
            None,
        ),
        (
            &[
                SPECIFICATION,
                ("urn:a", Website, false, false),
                ("urn:b", Website, true, true),
            ],
            Some(("urn:b", true)),
        ),
        // The address of another output is not the address of the site.
        (
            &[
                SPECIFICATION,
                ("urn:a", Website, true, false),
                ("urn:b", Website, false, true),
            ],
            Some(("urn:b", false)),
        ),
    ];
    for (targets, expected) in cases {
        assert_eq!(
            site(targets).await?,
            expected.map(|(name, addressed)| (name.to_owned(), addressed)),
            "{targets:?}"
        );
    }
    Ok(())
}
