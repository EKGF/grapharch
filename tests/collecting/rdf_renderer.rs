//! RDF renderer targets publish one file per declared RDF format from the
//! collected text of their sources.
use {
    crate::{rdf_targets, revision_fixture},
    anyhow::{Context, Result, ensure},
    grapharch::app::revision_build::TargetSelection,
    grapharch_rdf_io::rdf::{RdfDocument, RdfSyntax},
    oxrdf::Quad,
    rdf_targets::{TARGETS, build},
    revision_fixture::RevisionFixture,
    std::{collections::HashSet, path::Path},
};

/// Every published file and its media type.
const FILES: [(&str, &str); 7] = [
    ("dprod.ttl", "text/turtle"),
    ("dprod-all.ttl", "text/turtle"),
    ("dprod-all.nt", "application/n-triples"),
    ("dprod-all.nq", "application/n-quads"),
    ("dprod-all.trig", "application/trig"),
    ("dprod-all.jsonld", "application/ld+json"),
    ("dprod-all.rdf", "application/rdf+xml"),
];

/// Add the statements of one document to `into`; `base` keeps the blank
/// nodes of different documents apart.
async fn parse(
    bytes: &[u8],
    syntax: RdfSyntax,
    base: &str,
    into: &mut HashSet<Quad>,
) -> Result<usize> {
    let quads = RdfDocument::new(bytes, syntax, base).quads().await?;
    let count = quads.len();
    into.extend(quads);
    Ok(count)
}

async fn count(bytes: &[u8], media_type: &str) -> Result<usize> {
    let syntax = RdfSyntax::from_media_type(media_type)
        .with_context(|| format!("no parser for {media_type}"))?;
    parse(
        bytes,
        syntax,
        "urn:test:published",
        &mut HashSet::new(),
    )
    .await
}

#[tokio::test]
async fn rdf_targets_publish_every_format_with_its_media_type() -> Result<()> {
    let (built, temp) = build(TARGETS, TargetSelection::All).await?;
    built?;
    let published = temp.path().join("published");
    let rdf = published.join("rdf");
    let source = std::fs::read("examples/dprod/content/ontology.ttl")?;
    assert_eq!(
        std::fs::read(rdf.join("dprod.ttl"))?,
        source,
        "the exact source text is the collected file, byte for byte"
    );
    let mut merged = HashSet::new();
    let ontology = parse(
        &source,
        RdfSyntax::Turtle,
        "urn:test:ontology",
        &mut merged,
    )
    .await?;
    let shapes = std::fs::read("examples/dprod/content/shapes.ttl")?;
    parse(
        &shapes,
        RdfSyntax::Turtle,
        "urn:test:shapes",
        &mut merged,
    )
    .await?;
    assert!(
        merged.len() > ontology,
        "the merged graph adds the shapes"
    );
    for (name, media_type) in FILES.iter().skip(1) {
        assert_eq!(
            count(&std::fs::read(rdf.join(name))?, media_type).await?,
            merged.len(),
            "{name} serializes every merged statement"
        );
    }
    let mut listed = std::fs::read_dir(&rdf)?
        .map(|entry| Ok(entry?.file_name().into_string().unwrap()))
        .collect::<Result<Vec<_>>>()?;
    listed.sort();
    let mut expected = FILES
        .iter()
        .map(|(name, _)| name.to_string())
        .collect::<Vec<_>>();
    expected.sort();
    assert_eq!(
        listed, expected,
        "a shared directory holds only the RDF files"
    );
    let mut manifests = String::new();
    for entry in std::fs::read_dir(published.join(".grapharch/targets"))? {
        manifests.push_str(&std::fs::read_to_string(entry?.path())?);
    }
    for (name, media_type) in FILES {
        assert!(
            manifests.contains(&format!(
                "name: {name}\n    media_type: {media_type}"
            )),
            "{name} is recorded as {media_type}: {manifests}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn republishing_withdraws_formats_a_target_no_longer_declares()
-> Result<()> {
    use grapharch::registry::renderers::{PublishOutcome, Publisher};
    let mut fixture = RevisionFixture::new(Path::new("examples/dprod"))?;
    fixture.edit_definitions(|definitions| {
        Ok(format!("{definitions}\n{TARGETS}"))
    })?;
    let output = tempfile::tempdir()?;
    let selection = || {
        TargetSelection::targets(vec![oxrdf::NamedNode::new(
            "urn:dprod-showcase:rdf-all",
        )?])
    };
    let publish = async |fixture: &RevisionFixture| -> Result<()> {
        let (dataset, plans) = fixture.collect(selection()?).await?;
        let outcome = Publisher::new(dataset)
            .render(&plans[0], output.path())
            .await?;
        ensure!(
            matches!(outcome, PublishOutcome::Published(_)),
            "superseded"
        );
        Ok(())
    };
    publish(&fixture).await?;
    assert!(output.path().join("rdf/dprod-all.nq").is_file());
    fixture.edit_definitions(|definitions| {
        Ok(
            definitions
                .replace("ga:NQuadsFormat,\n        ga:TriGFormat, ", ""),
        )
    })?;
    publish(&fixture).await?;
    assert!(output.path().join("rdf/dprod-all.ttl").is_file());
    assert!(
        !output.path().join("rdf/dprod-all.nq").exists(),
        "N-Quads is withdrawn"
    );
    assert!(
        !output.path().join("rdf/dprod-all.trig").exists(),
        "TriG is withdrawn"
    );
    Ok(())
}
