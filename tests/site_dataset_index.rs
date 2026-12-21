//! A section with pages always has its index page, whichever collector made
//! the pages: a repository whose only Datasets pages are files another file
//! already documents still gets the Datasets index, and every OWL syntax
//! behaves alike.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    site_fixture::{build_prepared, page, table},
    std::path::Path,
};

const FUNCTIONAL: &str = "Prefix(:=<http://example.org/p#>)\nOntology(<http://example.org/p>\nDeclaration(Class(:A))\n)\n";
const OWL_JSON: &str = "{\"owlJson\":\"1\",\"prefixes\":{\"\":\"http://example.org/p#\"},\"ontology\":\"<http://example.org/p>\"}\n{\"Class\":\":A\"}\n";

/// Write `examples/<name>` of the source tree.
async fn example(source: &Path, name: &str, body: &str) -> Result<()> {
    async_fs_io::write_bytes(
        source.join("examples").join(name),
        body.as_bytes(),
    )
    .await?;
    Ok(())
}

/// Build a repository holding the same ontology in two example files, so one
/// file only lists the file that documents the ontology.
async fn build_pair(
    first: (&str, &str),
    second: (&str, &str),
) -> Result<site_fixture::Built> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    async_fs_io::ensure_dir(source.join("examples")).await?;
    async_fs_io::write_bytes(
        source.join("README.md"),
        b"# Examples\n\nTwo copies.\n",
    )
    .await?;
    example(&source, first.0, first.1).await?;
    example(&source, second.0, second.1).await?;
    build_prepared(root, source).await
}

async fn assert_indexed(
    first: (&str, &str),
    second: (&str, &str),
) -> Result<()> {
    let built = build_pair(first, second).await?;
    let index = page(&built.site(), "data/datasets");
    let files: Vec<_> = table(&index)
        .into_iter()
        .map(|(cells, _)| cells[0].clone())
        .collect();
    assert_eq!(
        files.len(),
        1,
        "{} and {}: the Datasets index lists the file with its own page: \
         {files:?}",
        first.0,
        second.0
    );
    Ok(())
}

#[tokio::test]
async fn duplicate_functional_syntax_files_get_a_datasets_index() -> Result<()>
{
    assert_indexed(("a.ofn", FUNCTIONAL), ("b.ofn", FUNCTIONAL)).await
}

#[tokio::test]
async fn duplicate_owl_json_lines_files_get_a_datasets_index() -> Result<()> {
    assert_indexed(("a.owjl", OWL_JSON), ("b.owjl", OWL_JSON)).await
}

#[tokio::test]
async fn owl_json_duplicates_behave_like_functional_syntax() -> Result<()> {
    assert_indexed(("a.ofn", FUNCTIONAL), ("b.owjl", OWL_JSON)).await
}
