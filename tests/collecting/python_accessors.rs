//! Python property accessors have distinct semantic URLs in a source-free KG.
use {
    anyhow::Result,
    grapharch::{
        app::quick_build::{BuildOptions, BuildRequest},
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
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
            output:  Some(output.path().join("build")),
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
async fn duplicate_python_methods_document_the_first_and_say_so() -> Result<()>
{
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
    let result = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .arg(source.path())
        .arg("--output")
        .arg(output.path().join("build"))
        .output()
        .await?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{stderr}");
    let site = output.path().join("build/site");
    let method = fs::read_to_string(
        site.join("code/python/modules/catalog/method/Catalog/read/index.html"),
    )
    .await?;
    assert!(method.contains("catalog.py:2"));
    assert!(!method.contains("catalog.py:3"));
    let report = fs::read_to_string(site.join("quality-issues.html")).await?;
    assert!(
        report.contains("code-reference-ambiguous") &&
            report.contains("Catalog.read"),
        "{report}"
    );
    Ok(())
}

/// Functions that Python code declares in parts, one repeated by mistake.
const PARTS: &str = r#"from functools import singledispatch
from typing import overload
@overload
def berth(ship: int) -> str: ...
@overload
def berth(ship: str) -> str: ...
def berth(ship): return "7"
@singledispatch
def area(ship): return 0
@area.register
def _(ship: int): return 1
@area.register(str)
def _(ship): return 2
class Quay:
    @property
    def depth(self): return 1
    @depth.getter
    def depth(self): return 2
def tide(): return 1
def tide(): return 2
"#;

#[tokio::test]
async fn the_parts_of_a_python_function_share_its_page() -> Result<()> {
    let source = tempfile::tempdir()?;
    fs::write(source.path().join("README.md"), "# Harbour\n").await?;
    fs::write(source.path().join("harbour.py"), PARTS).await?;
    let output = tempfile::tempdir()?;
    let result = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--verbose"])
        .arg(source.path())
        .arg("--output")
        .arg(output.path().join("build"))
        .output()
        .await?;
    let messages = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{messages}");
    assert_eq!(
        messages.matches("is declared more than once").count(),
        1,
        "{messages}"
    );
    assert!(messages.contains("function tide is declared more than once"));
    let module = output.path().join("build/site/code/python/modules/harbour");
    for (route, line, variants) in [
        ("function/berth", 7, [
            "def berth(ship: int) -> str",
            "def berth(ship: str) -> str",
        ]),
        ("function/area", 9, [
            "def _(ship: int)",
            "def _(ship)",
        ]),
        ("property~20getter/Quay/depth", 16, [
            "def depth(self)",
            "line 18",
        ]),
    ] {
        let html =
            fs::read_to_string(module.join(route).join("index.html")).await?;
        let text: String = scraper::Html::parse_document(&html)
            .root_element()
            .text()
            .collect();
        assert!(
            text.contains(&format!("harbour.py:{line}")),
            "{route}: {text}"
        );
        for variant in variants {
            assert!(
                text.contains(variant),
                "{route}: {variant}: {text}"
            );
        }
    }
    assert!(!fs::try_exists(module.join("function/_")).await?);
    Ok(())
}

/// Declarations in the branches of `if` and `try` statements.
const BRANCHES: &str = r#"from typing import TYPE_CHECKING
try:
    from fast import berth
except ImportError:
    def berth(ship): return "7"
if has_crane:
    class Quay(Crane):
        def lift(self): return 1
        def moor(self): return 2
else:
    class Quay:
        def moor(self, ship): return 3
if TYPE_CHECKING:
    def tide(): ...
if __name__ == "__main__":
    def main(): return 0
"#;

#[tokio::test]
async fn python_branches_show_their_conditions() -> Result<()> {
    let source = tempfile::tempdir()?;
    fs::write(source.path().join("README.md"), "# Harbour\n").await?;
    fs::write(source.path().join("harbour.py"), BRANCHES).await?;
    let output = tempfile::tempdir()?;
    let result = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--verbose"])
        .arg(source.path())
        .arg("--output")
        .arg(output.path().join("build"))
        .output()
        .await?;
    let messages = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{messages}");
    assert!(
        !messages.contains("is declared more than once"),
        "{messages}"
    );
    let module = output.path().join("build/site/code/python/modules/harbour");
    for (route, line, facts) in [
        ("function/berth", 5, vec![
            "try … except ImportError",
        ]),
        ("class/Quay", 7, vec![
            "class Quay(Crane)",
            "if has_crane",
            "line 11",
            "if has_crane … else",
        ]),
        ("method/Quay/lift", 8, vec!["if has_crane"]),
        ("method/Quay/moor", 9, vec![
            "def moor(self)",
            "def moor(self, ship)",
            "if has_crane … else",
        ]),
        ("function/tide", 14, vec![
            "if TYPE_CHECKING",
            "for type checkers only",
        ]),
    ] {
        let html =
            fs::read_to_string(module.join(route).join("index.html")).await?;
        let text: String = scraper::Html::parse_document(&html)
            .root_element()
            .text()
            .collect();
        let location = format!("harbour.py:{line}");
        assert!(text.contains(&location), "{route}: {text}");
        for fact in facts {
            assert!(text.contains(fact), "{route}: {fact}: {text}");
        }
    }
    assert!(!fs::try_exists(module.join("function/main")).await?);
    Ok(())
}
