//! MkDocs tolerates Markdown headings that skip a level. Imported MkDocs sites
//! and zero-configuration builds declare `ga:LenientHeadings`; an explicitly
//! configured project stays strict unless it declares the same policy.
use {
    anyhow::Result,
    grapharch::publication::{
        dataset::Dataset,
        quick_build::{BuildOptions, BuildRequest},
    },
    std::path::Path,
};

const GA: &str = "https://ekgf.org/ontology/grapharch#";

async fn collect(root: &Path, options: BuildOptions) -> Result<Dataset> {
    let output = tempfile::tempdir()?;
    let (dataset, _) = BuildRequest {
        source: root.to_owned(),
        output: output.path().to_owned(),
        options,
    }
    .collect()
    .await?;
    Ok(dataset)
}

/// The heading policy individuals the collected projects declare.
async fn policies(dataset: &Dataset) -> Result<Vec<String>> {
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?policy WHERE {{ GRAPH ?g {{ ?project \
             <{GA}headingPolicy> ?policy }} }}"
        ))
        .await?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().await? {
        found.push(row["policy"].to_string());
    }
    Ok(found)
}

#[tokio::test]
async fn mkdocs_import_declares_lenient_headings() -> Result<()> {
    let source = tempfile::tempdir()?;
    let root = source.path();
    tokio::fs::write(root.join("mkdocs.yml"), "site_name: Knowledge\n").await?;
    tokio::fs::create_dir_all(root.join("docs")).await?;
    tokio::fs::write(root.join("docs/index.md"), "# Home\n\nAn EKG.\n").await?;
    let dataset = collect(root, BuildOptions::offline()).await?;
    assert_eq!(policies(&dataset).await?, [format!(
        "<{GA}LenientHeadings>"
    )]);
    Ok(())
}

#[tokio::test]
async fn zero_configuration_build_declares_lenient_headings() -> Result<()> {
    let source = tempfile::tempdir()?;
    tokio::fs::write(
        source.path().join("index.md"),
        "# Home\n\nAn EKG.\n",
    )
    .await?;
    let dataset = collect(source.path(), BuildOptions::offline()).await?;
    assert_eq!(policies(&dataset).await?, [format!(
        "<{GA}LenientHeadings>"
    )]);
    Ok(())
}

#[tokio::test]
async fn strict_zero_configuration_build_declares_strict_headings() -> Result<()>
{
    let source = tempfile::tempdir()?;
    tokio::fs::write(
        source.path().join("index.md"),
        "# Home\n\nAn EKG.\n",
    )
    .await?;
    let options = BuildOptions { strict: true, ..BuildOptions::offline() };
    let dataset = collect(source.path(), options).await?;
    assert_eq!(policies(&dataset).await?, [format!(
        "<{GA}StrictHeadings>"
    )]);
    Ok(())
}
