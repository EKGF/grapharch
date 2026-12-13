//! Python property accessors have distinct semantic URLs in a source-free KG.
use {
    anyhow::Result,
    grapharch::publication::{
        app::quick_build::{BuildOptions, BuildRequest},
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
    },
    tokio::fs,
};

const ACCESSORS: &str = r#"import builtins
class Catalog:
    @property
    def value(self): return self._value
    @value.setter
    def value(self, value): self._value = value
    @value.deleter
    def value(self): del self._value
    def read(self): return self.value
class Child(Catalog):
    @Catalog.value.getter
    def value(self): return self._value
class Other:
    @builtins.property
    def value(self): return 1
"#;

#[tokio::test]
async fn property_roles_survive_source_moves_and_source_free_rendering()
-> Result<()> {
    for padding in ["", "\n\n"] {
        let source = tempfile::tempdir()?;
        fs::write(source.path().join("README.md"), "# Catalog\n").await?;
        fs::write(
            source.path().join("pyproject.toml"),
            "[project]\nname='catalog'\nversion='0.1.0'\n",
        )
        .await?;
        fs::write(
            source.path().join("catalog.py"),
            format!("{padding}{ACCESSORS}"),
        )
        .await?;
        let output = tempfile::tempdir()?;
        let (dataset, plan) = BuildRequest {
            source:  source.path().into(),
            output:  output.path().join("build"),
            options: BuildOptions::offline(),
        }
        .collect()
        .await?;
        let archive = output.path().join("graph.nq");
        dataset.export(archive.clone()).await?;
        fs::remove_dir_all(source.path()).await?;
        let restored = Dataset::memory()?;
        restored.import(archive).await?;
        let PublishOutcome::Published(site) = Publisher::new(restored)
            .render(&plan, output.path())
            .await?
        else {
            panic!("expected website")
        };
        for (kind, name, line) in [
            ("property getter", "Catalog/value", 4),
            ("property setter", "Catalog/value", 6),
            ("property deleter", "Catalog/value", 8),
            ("method", "Catalog/read", 9),
            ("property getter", "Child/value", 12),
            ("property getter", "Other/value", 15),
        ] {
            let route = format!(
                "code/python/modules/catalog/{}/{name}/index.html",
                kind.replace(' ', "~20")
            );
            let html = fs::read_to_string(site.directory.join(&route)).await?;
            assert!(html.contains(kind), "missing role in {route}");
            let line = line + padding.lines().count();
            assert!(html.contains(&format!("catalog.py:{line}")));
            let module = fs::read_to_string(
                site.directory
                    .join("code/python/modules/catalog/index.html"),
            )
            .await?;
            assert!(module.contains(route.trim_end_matches("index.html")));
        }
    }
    Ok(())
}

#[tokio::test]
async fn duplicate_python_methods_remain_ambiguous() -> Result<()> {
    let source = tempfile::tempdir()?;
    fs::write(source.path().join("README.md"), "# Catalog\n").await?;
    fs::write(
        source.path().join("pyproject.toml"),
        "[project]\nname='catalog'\nversion='0.1.0'\n",
    )
    .await?;
    fs::write(
        source.path().join("catalog.py"),
        "class Catalog:\n    def read(self): pass\n    def read(self): pass\n",
    )
    .await?;
    let output = tempfile::tempdir()?;
    let error = BuildRequest {
        source:  source.path().into(),
        output:  output.path().join("build"),
        options: BuildOptions::offline(),
    }
    .collect()
    .await;
    let Err(error) = error else {
        panic!("duplicate methods must fail")
    };
    assert!(format!("{error:#}").contains("ambiguous code reference URL"));
    Ok(())
}
