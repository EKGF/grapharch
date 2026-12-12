//! Python manifests and source declarations survive a source-free render.
use {
    anyhow::Result,
    grapharch::publication::{
        app::quick_build::{BuildOptions, BuildRequest},
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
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
    assert!(graph.contains("#PythonDistributionDeliverable>"));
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

#[tokio::test]
async fn mkdocs_build_environment_does_not_enter_the_repository_code_graph()
-> Result<()> {
    let source = tempfile::tempdir()?;
    tokio::fs::create_dir_all(source.path().join("docs")).await?;
    tokio::fs::create_dir_all(source.path().join("tests")).await?;
    for (file, content) in [
        (
            "grapharch.ttl",
            r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:docs> a ga:Project ; dct:title "Documentation" ; ga:contentSource "docs" ; ga:target <urn:site> .
<urn:site> a ga:Target ; ga:scope <urn:scope> ; ga:profile <urn:profile> ; ga:renderer ga:WebsiteRenderer ; ga:destination "site" .
<urn:scope> a ga:Scope .
<urn:profile> a ga:Profile .
"#,
        ),
        (
            "docs/index.md",
            "# Documentation\n\nThe public guide.\n",
        ),
        ("mkdocs.yml", "site_name: Documentation\n"),
        (
            "pyproject.toml",
            "[project]\nname = 'docs'\nversion = '1.2.3'\ndependencies = \
             ['MkDocs_Material>=9', 'cairosvg']\n",
        ),
        (
            "tests/test_docs.py",
            "def test_mkdocs_source():\n    pass\n",
        ),
    ] {
        tokio::fs::write(source.path().join(file), content).await?;
    }

    let output = tempfile::tempdir()?;
    let collected = grapharch::publication::app::website::collect(
        source.path(),
        &source.path().join("grapharch.ttl"),
        "urn:docs",
        "urn:site",
        2,
    )
    .await?;
    let archive = output.path().join("documentation.nq");
    collected.dataset.export(archive.clone()).await?;
    assert_no_generated_python(&tokio::fs::read_to_string(&archive).await?);
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored)
        .render(&collected.plan, output.path())
        .await?
    else {
        panic!("expected website");
    };
    assert!(!tokio::fs::try_exists(site.directory.join("code")).await?);

    let manifest = source.path().join("pyproject.toml");
    let docs_manifest = tokio::fs::read_to_string(&manifest).await?;
    for evidence in [
        "\n[build-system]\nrequires = ['setuptools']\nbuild-backend = \
         'setuptools.build_meta'\n",
        "\n[tool.uv]\npackage = true\n",
        "\n[project.scripts]\ndocs = 'docs:main'\n",
        "",
    ] {
        tokio::fs::write(&manifest, format!("{docs_manifest}{evidence}"))
            .await?;
        let module = source.path().join("docs.py");
        if evidence.is_empty() {
            tokio::fs::write(&module, "def main():\n    pass\n").await?;
        }
        let packaged = grapharch::publication::app::website::collect(
            source.path(),
            &source.path().join("grapharch.ttl"),
            "urn:docs",
            "urn:site",
            2,
        )
        .await?;
        let artifact = tempfile::tempdir()?;
        let archive = artifact.path().join("real-package.nq");
        packaged.dataset.export(archive.clone()).await?;
        let graph = tokio::fs::read_to_string(&archive).await?;
        assert!(graph.contains("#CodePackage>"), "{evidence}");
        assert!(
            graph.contains("#PythonDistributionDeliverable>"),
            "{evidence}"
        );
        if evidence.is_empty() {
            tokio::fs::remove_file(module).await?;
        }
    }
    tokio::fs::write(&manifest, docs_manifest).await?;

    // The same legacy MkDocs input discovered through the convenience
    // command must not collect documentation tooling as Python code.
    tokio::fs::remove_file(source.path().join("grapharch.ttl")).await?;
    tokio::fs::create_dir(source.path().join("docs/code")).await?;
    tokio::fs::write(
        source.path().join("docs/code/index.md"),
        "# Code\n\nAuthored code reference.\n",
    )
    .await?;
    let (imported, plan) = BuildRequest {
        source:  source.path().into(),
        output:  output.path().join("imported"),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let archive = output.path().join("imported.nq");
    imported.export(archive.clone()).await?;
    assert_no_generated_python(&tokio::fs::read_to_string(archive).await?);
    let PublishOutcome::Published(site) = Publisher::new(imported)
        .render(&plan, &output.path().join("imported"))
        .await?
    else {
        panic!("expected website");
    };
    let authored =
        tokio::fs::read_to_string(site.directory.join("code/index.html"))
            .await?;
    assert!(authored.contains("Authored code reference."));
    Ok(())
}

fn assert_no_generated_python(graph: &str) {
    for unwanted in [
        "#CodePackage>",
        "#PythonDistributionDeliverable>",
        "#PythonCodeModule>",
        "#PythonCodeDeclaration>",
    ] {
        assert!(
            !graph.contains(unwanted),
            "unexpected graph record {unwanted}"
        );
    }
}
