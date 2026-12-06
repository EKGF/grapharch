//! Python manifests and source declarations survive a source-free render.
use {
    anyhow::Result,
    grapharch::publication::{
        dataset::Dataset,
        quick_build::{BuildOptions, BuildRequest},
        render::{PublishOutcome, Publisher},
    },
};

#[tokio::test]
async fn python_package_details_and_components_render_from_retained_graph()
-> Result<()> {
    let source = tempfile::tempdir()?;
    async_fs_io::ensure_dir(source.path().join("src/scraper")).await?;
    for (file, content) in [
        (
            "README.md",
            "# Scraper\n\nCollect project documentation.\n",
        ),
        (
            "pyproject.toml",
            r#"
[project]
name = "scraper"
version = "1.2.3"
description = "Download project documentation"
requires-python = ">=3.13"
dependencies = ["requests>=2.32", "python-dotenv"]

[project.scripts]
scrape-docs = "scraper.cli:main"
"#,
        ),
        (
            "src/scraper/cli.py",
            r#"
raise RuntimeError("collectors must never execute Python source")

class Crawler:
    def fetch(self, url):
        pass

def decorate(function):
    def nested():
        pass
    return function

@decorate
async def main():
    pass
"#,
        ),
    ] {
        async_fs_io::write_bytes(source.path().join(file), (content).as_ref())
            .await?;
    }
    let output = tempfile::tempdir()?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().into(),
        output:  output.path().join("build"),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let archive = output.path().join("documentation.nq");
    dataset.export(archive.clone()).await?;
    let graph = tokio::fs::read_to_string(&archive).await?;
    assert!(graph.contains("#PythonCodeModule>"));
    assert!(graph.contains("#PythonCodeDeclaration>"));
    async_fs_io::remove_dir_all(source.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored)
        .render(&plan, output.path())
        .await?
    else {
        panic!("expected website");
    };
    let html = tokio::fs::read_to_string(
        site.directory.join("repository/packages/index.html"),
    )
    .await?;
    for expected in [
        "Download project documentation",
        "Python requirement",
        "&gt;=3.13",
        "requests&gt;=2.32",
        "scrape-docs",
        "scraper.cli:main",
    ] {
        assert!(html.contains(expected), "missing {expected}");
    }
    assert!(!html.contains("Python code components"));
    let code = tokio::fs::read_to_string(
        site.directory
            .join("code/python/modules/scraper/cli/index.html"),
    )
    .await?;
    for expected in ["src/scraper/cli.py", "Crawler.fetch", "async function"] {
        assert!(code.contains(expected), "missing {expected}");
    }
    assert!(!code.contains("nested"));
    assert!(
        site.directory
            .join("code/python/modules/scraper/cli/class/Crawler/index.html")
            .exists()
    );
    assert!(
        site.directory
            .join(
                "code/python/modules/scraper/cli/method/Crawler/fetch/index.\
                 html"
            )
            .exists()
    );
    assert!(!html.contains("pip install scraper"));
    Ok(())
}
