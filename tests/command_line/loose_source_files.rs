//! A source file that is in no package has a page under Code.
use {
    anyhow::{Result, ensure},
    std::path::PathBuf,
    tokio::process::Command,
};

const README: (&str, &str) = ("README.md", "# Harbour\n");

/// The website of a few made-up files.
struct Harbour {
    root:     tempfile::TempDir,
    messages: String,
}

impl Harbour {
    async fn build(files: &[(&str, &str)]) -> Result<Self> {
        let root = tempfile::tempdir()?;
        for (path, text) in files {
            let path = root.path().join("harbour").join(path);
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(path, text)?;
        }
        let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--verbose", "harbour", "--output"])
            .arg("output")
            .current_dir(root.path())
            .output()
            .await?;
        let messages = String::from_utf8_lossy(&output.stderr).into_owned();
        ensure!(output.status.success(), "{messages}");
        Ok(Self { root, messages })
    }

    fn code(&self) -> PathBuf { self.root.path().join("output/site/code") }

    /// The visible text of every page under Code, by route.
    fn pages(&self) -> Result<Vec<(String, String)>> {
        let mut pages = Vec::new(); // bounded: one small site.
        let mut directories = vec![self.code()]; // bounded: one small site.
        while let Some(directory) = directories.pop() {
            if !directory.is_dir() {
                continue;
            }
            for entry in std::fs::read_dir(directory)? {
                let path = entry?.path();
                if path.is_dir() {
                    directories.push(path);
                } else if path.extension().is_some_and(|kind| kind == "html") {
                    let html = std::fs::read_to_string(&path)?;
                    let main = scraper::Selector::parse("main").unwrap();
                    let text = scraper::Html::parse_document(&html)
                        .select(&main)
                        .flat_map(|main| main.text())
                        .collect();
                    let route = path
                        .strip_prefix(self.code())?
                        .display()
                        .to_string()
                        .replace('\\', "/");
                    pages.push((route, text));
                }
            }
        }
        pages.sort();
        Ok(pages)
    }

    /// The text of the only page whose route holds `name`.
    fn page(&self, name: &str) -> Result<String> {
        let pages = self.pages()?;
        let found: Vec<_> = pages
            .iter()
            .filter(|(route, _)| route.contains(name))
            .collect(); // bounded: `pages`.
        ensure!(
            found.len() == 1,
            "{name}: {:#?}\n{}",
            pages.iter().map(|(route, _)| route).collect::<Vec<_>>(),
            self.messages
        );
        Ok(found[0].1.clone())
    }
}

#[tokio::test]
async fn a_python_file_needs_no_pyproject() -> Result<()> {
    let harbour = Harbour::build(&[
        README,
        (
            "tools/dredge.py",
            "def deepen(berth):\n    \"\"\"Deepen a berth.\"\"\"\n",
        ),
    ])
    .await?;
    let page = harbour.page("python/modules/tools/dredge/index.html")?;
    assert!(page.contains("deepen"), "{page}");
    Ok(())
}

#[tokio::test]
async fn database_models_outside_a_python_project_stay_a_schema() -> Result<()>
{
    let harbour =
        Harbour::build(
            &[
                README,
                (
                    "models.py",
                    "from django.db import models\nclass \
                     Berth(models.Model):\n    depth = models.IntegerField()\n",
                ),
            ],
        )
        .await?;
    assert!(
        harbour.pages()?.is_empty(),
        "{:#?}",
        harbour.pages()?
    );
    let schemas = harbour.code().with_file_name("data").join("schemas");
    assert!(schemas.join("models.py/index.html").is_file());
    Ok(())
}

#[tokio::test]
async fn a_models_file_without_database_models_is_code() -> Result<()> {
    let harbour = Harbour::build(&[
        README,
        ("models.py", "class Berth:\n    depth = 12\n"),
    ])
    .await?;
    let page = harbour.page("python/modules/models/index.html")?;
    assert!(page.contains("Berth"), "{page}");
    Ok(())
}

#[tokio::test]
async fn a_rust_file_needs_no_package() -> Result<()> {
    let harbour = Harbour::build(&[
        (
            "main.rs",
            "//! Runs the harbour.\nmod quay;\n/// A crane.\npub struct \
             Crane;\nfn main() {}\n",
        ),
        ("quay.rs", "/// A berth.\npub struct Berth;\n"),
        ("tools/dredge.rs", "//! Dredges the harbour.\n"),
    ])
    .await?;
    let page = harbour.page("module/modules/main/index.html")?;
    assert!(page.contains("main.rs"), "{page}");
    assert!(page.contains("Runs the harbour."), "{page}");
    let page = harbour.page("dredge")?;
    assert!(page.contains("tools/dredge.rs"), "{page}");
    // The module of another file is not a crate of its own as well.
    harbour.page("modules/main/quay/index.html")?;
    assert!(
        !harbour
            .pages()?
            .iter()
            .any(|(route, _)| route.contains("quay.rs")),
        "{:#?}",
        harbour.pages()?
    );
    Ok(())
}

#[tokio::test]
async fn a_rust_file_that_cannot_be_read_is_reported() -> Result<()> {
    let harbour =
        Harbour::build(&[README, ("broken.rs", "pub struct {\n")]).await?;
    assert!(
        harbour
            .messages
            .contains("broken.rs is not in the code reference"),
        "{}",
        harbour.messages
    );
    Ok(())
}

/// Two scripts and a test, outside a package.
const LEFT_OUT: [(&str, &str); 3] = [
    ("scripts/dredge.py", "def deepen():\n    pass\n"),
    ("scripts/moor.rs", "//! Moors a ship.\n"),
    ("test_quay.py", "def test_quay():\n    pass\n"),
];

#[tokio::test]
async fn scripts_and_tests_are_counted_and_have_no_page() -> Result<()> {
    let mut files = vec![README, ("quay.py", "class Quay:\n    pass\n")];
    files.extend(LEFT_OUT);
    let harbour = Harbour::build(&files).await?;
    harbour.page("python/modules/quay/index.html")?;
    for name in ["dredge", "moor", "test_quay"] {
        assert!(
            !harbour
                .pages()?
                .iter()
                .any(|(route, _)| route.contains(name)),
            "{name}: {:#?}",
            harbour.pages()?
        );
    }
    let messages = &harbour.messages;
    assert_eq!(
        messages.matches("loose-code-left-out").count(),
        1,
        "{messages}"
    );
    assert!(
        messages.contains("3 Python or Rust files"),
        "{messages}"
    );
    assert!(!messages.contains("dredge.py"), "{messages}");
    Ok(())
}

#[tokio::test]
async fn a_project_includes_its_scripts_after_all() -> Result<()> {
    let mut files = vec![
        README,
        (
            "grapharch.ttl",
            r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <https://example.org/harbour#> .
ex:site a ga:Project ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:includeSourcePattern "scripts/**" ; ga:target ex:website .
ex:scope a ga:Scope . ex:profile a ga:Profile .
ex:website a ga:Target ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:profile ex:profile ; ga:renderer ga:WebsiteRenderer ;
  ga:destination "site" .
"#,
        ),
    ];
    files.extend(LEFT_OUT);
    let harbour = Harbour::build(&files).await?;
    harbour.page("scripts/dredge/index.html")?;
    harbour.page("moor")?;
    assert!(
        harbour.messages.contains("1 Python or Rust file "),
        "{}",
        harbour.messages
    );
    Ok(())
}

/// Each declaration after the first is an issue of its own, also when only
/// its line differs, as with the variants of an overloaded function.
#[tokio::test]
async fn each_repeated_declaration_is_reported() -> Result<()> {
    let harbour = Harbour::build(&[
        README,
        (
            "signals.py",
            "def berth(ship: int) -> str: ...\ndef berth(ship: str) -> str: \
             ...\ndef berth(ship: bytes) -> str: ...\n",
        ),
    ])
    .await?;
    for (line, reported) in [(1, 0), (2, 1), (3, 1)] {
        assert_eq!(
            harbour
                .messages
                .matches(&format!("signals.py:{line}: function berth"))
                .count(),
            reported,
            "{line}: {}",
            harbour.messages
        );
    }
    Ok(())
}
