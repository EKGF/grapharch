//! Versions 0.3.35 and 0.3.37 placed specifications in a website without
//! listing them in its manifest. A build replaces such an output as far as
//! it proves which files are GraphArch's, and keeps any other file.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::{Result, ensure},
    site_fixture::prepare,
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

const PLACED: [&str; 4] = [
    "spec/finance/index.html",
    "spec/finance/main.typ",
    "spec/finance/manifest.yaml",
    "pdf/finance.pdf",
];

struct Project {
    _root:  tempfile::TempDir,
    source: PathBuf,
    output: PathBuf,
}

impl Project {
    /// A project with one specification and its output of version 0.3.37.
    async fn built_by_0_3_37() -> Result<Self> {
        let (root, source) = prepare("specs-single")?;
        let project = Self {
            output: root.path().join("output"),
            source,
            _root: root,
        };
        project.build().await?;
        let manifest = project.site("manifest.yaml");
        let listed = std::fs::read_to_string(&manifest)?;
        let (placed, kept): (Vec<&str>, Vec<&str>) =
            listed.lines().partition(|line| {
                line.starts_with("- spec/") || line.starts_with("- pdf/")
            });
        for file in PLACED {
            assert!(
                placed.contains(&format!("- {file}").as_str()),
                "{file}"
            );
        }
        std::fs::write(&manifest, kept.join("\n") + "\n")?;
        Ok(project)
    }

    fn site(&self, file: &str) -> PathBuf {
        self.output.join("site").join(file)
    }

    async fn build(&self) -> Result<()> {
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--output"])
            .arg(&self.output)
            .arg(&self.source)
            .output()
            .await?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(())
    }

    fn change(&self, file: &str, from: &str, to: &str) -> Result<()> {
        let path = self.source.join(file);
        let text = std::fs::read_to_string(&path)?;
        assert!(text.contains(from), "{file} contains {from}");
        std::fs::write(path, text.replace(from, to))?;
        Ok(())
    }
}

fn contents(file: &Path) -> Result<Vec<u8>> { Ok(std::fs::read(file)?) }

#[tokio::test]
async fn an_earlier_website_with_specifications_is_replaced() -> Result<()> {
    let project = Project::built_by_0_3_37().await?;
    std::fs::write(project.site("spec/finance/index.html"), "earlier")?;
    for _ in 0..2 {
        project.build().await?;
        for file in PLACED {
            assert!(project.site(file).is_file(), "{file}");
        }
        let page = contents(&project.site("spec/finance/index.html"))?;
        assert_ne!(page, b"earlier");
    }
    Ok(())
}

#[tokio::test]
async fn a_specification_that_is_gone_leaves_an_earlier_website() -> Result<()>
{
    let project = Project::built_by_0_3_37().await?;
    project.change(
        "site-config/publication.ttl",
        "ga:slug \"finance\"",
        "ga:slug \"money\"",
    )?;
    for _ in 0..2 {
        project.build().await?;
        for file in PLACED {
            assert!(!project.site(file).exists(), "{file}");
        }
        assert!(project.site("spec/money/index.html").is_file());
    }
    Ok(())
}

#[tokio::test]
async fn an_added_file_in_an_earlier_website_is_kept() -> Result<()> {
    let project = Project::built_by_0_3_37().await?;
    let notes = project.site("spec/finance/notes.txt");
    std::fs::write(&notes, "mine")?;
    let error = project.build().await.unwrap_err().to_string();
    assert!(
        error.contains("spec/finance/notes.txt"),
        "{error}"
    );
    assert_eq!(contents(&notes)?, b"mine");
    assert!(project.site("pdf/finance.pdf").is_file());
    // Without it, the same output is replaced.
    std::fs::remove_file(notes)?;
    project.build().await
}

#[tokio::test]
async fn the_graph_of_another_build_proves_nothing() -> Result<()> {
    let project = Project::built_by_0_3_37().await?;
    let graph = project.output.join("documentation.nq");
    let site = std::fs::read_to_string(project.site("manifest.yaml"))?;
    let target = site
        .lines()
        .find_map(|line| line.strip_prefix("target: "))
        .expect("the website names its target")
        .to_owned();
    let other = std::fs::read_to_string(&graph)?
        .replace(&target, "urn:grapharch:quick-target:other");
    std::fs::write(&graph, other)?;
    let error = project.build().await.unwrap_err().to_string();
    assert!(error.contains("unowned"), "{error}");
    for file in PLACED {
        assert!(project.site(file).is_file(), "{file}");
    }
    Ok(())
}
