use super::validate_artifact_count;

#[test]
fn a_gallery_retains_the_files_of_whole_websites_with_a_finite_budget() {
    assert!(validate_artifact_count(1000).is_ok());
    assert!(validate_artifact_count(4096).is_ok());
    assert!(validate_artifact_count(4097).is_err());
}

#[test]
fn html_only_showcase_does_not_require_a_pdf() -> anyhow::Result<()> {
    let case = oxrdf::NamedNode::new("urn:case")?;
    let artifacts = std::collections::HashMap::from([(
        "site/index.html".to_owned(),
        oxrdf::NamedNode::new("urn:html")?,
    )]);
    assert!(
        super::case::artifact_selection(
            &artifacts,
            None,
            |_| false,
            "PDF",
            &case
        )
        .is_ok(),
        "absence of an unrequested PDF is valid"
    );
    assert!(
        super::case::artifact_selection(
            &artifacts,
            Some("pdf/ex-review-case.pdf"),
            |_| false,
            "PDF",
            &case
        )
        .is_err(),
        "an explicitly requested missing PDF is an error"
    );
    Ok(())
}

#[tokio::test]
async fn ekgf_showcase_selects_its_edition_among_two_pdfs() -> anyhow::Result<()>
{
    let project = oxrdf::NamedNode::new("urn:grapharch:docs")?;
    let cases = super::read(
        include_bytes!("../../examples/showcases.ttl"),
        &project,
    )
    .await?;
    let case = cases
        .iter()
        .find(|case| case.key == "ekgf")
        .expect("EKGF case");
    let edition = oxrdf::NamedNode::new("urn:ekgf:edition")?;
    let artifacts = std::collections::HashMap::from([
        (
            "site/pdf/ekgf-spec-ekg-ontologies.pdf".to_owned(),
            edition.clone(),
        ),
        (
            "site/ekgf-ekg-ontologies.pdf".to_owned(),
            oxrdf::NamedNode::new("urn:ekgf:companion")?,
        ),
    ]);
    assert_eq!(
        super::case::artifact_selection(
            &artifacts,
            case.pdf.as_deref(),
            |path| path.ends_with(".pdf"),
            "PDF edition",
            &case.id,
        )?,
        Some(&edition)
    );
    Ok(())
}

/// The gallery, not the showcased definitions, supplies where an
/// exact-revision showcase is deployed: its artifacts location and slug.
#[tokio::test]
async fn revision_showcases_are_deployed_beneath_the_gallery_artifacts_location()
-> anyhow::Result<()> {
    let project = oxrdf::NamedNode::new("urn:docs")?;
    let case = "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
                .\n<urn:docs> ga:showcase <urn:case> .\n<urn:case> a \
                ga:Showcase ; ga:slug \"dprod\" ; ga:source \
                \"dprod/showcase.ttl\" ; ga:showcaseRunner \
                ga:RevisionBuildShowcaseRunner .\n";
    let cases = super::read(
        format!(
            "{case}<urn:docs> ga:showcaseArtifactsUrl \
             <https://example.org/docs/showcases/artifacts/> .\n"
        )
        .as_bytes(),
        &project,
    )
    .await?;
    assert_eq!(
        cases[0].publication.as_ref().map(|url| url.as_str()),
        Some("https://example.org/docs/showcases/artifacts/dprod/")
    );
    let error = match super::read(case.as_bytes(), &project).await {
        Ok(_) => anyhow::bail!("accepted a revision showcase without location"),
        Err(error) => error.to_string(),
    };
    assert!(
        error.contains("requires ga:showcaseArtifactsUrl"),
        "{error}"
    );
    let error = match super::read(
        format!(
            "{case}<urn:docs> ga:showcaseArtifactsUrl \
             <https://example.org/docs/showcases/artifacts> .\n"
        )
        .as_bytes(),
        &project,
    )
    .await
    {
        Ok(_) => anyhow::bail!("accepted a non-directory location"),
        Err(error) => error.to_string(),
    };
    assert!(
        error.contains("absolute HTTP(S) directory URL"),
        "{error}"
    );
    Ok(())
}
