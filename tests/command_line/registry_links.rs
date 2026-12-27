//! The footer links every registry a repository's own packages are published
//! to, whether the README shows a badge, a plain link, or only a workflow
//! publishes them.
use {
    anyhow::{Result, ensure},
    std::path::Path,
    tokio::process::Command,
};

const CARGO: &str = "[package]\nname = \"pets\"\nversion = \"1.0.0\"\n\
                     repository = \"https://github.com/example/pets\"\n";
const NPM: &str = "{\"name\": \"@example/pets\", \"version\": \"1.0.0\", \
                   \"main\": \"index.js\"}";
const PYTHON: &str = "[project]\nname = \"pets-py\"\nversion = \"1.0.0\"\n";

fn write(root: &Path, path: &str, body: &str) -> Result<()> {
    let path = root.join(path);
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }
    Ok(std::fs::write(path, body)?)
}

/// The registry links of the built home page's footer, in order.
async fn footer(files: &[(&str, &str)]) -> Result<Vec<(String, String)>> {
    let root = tempfile::tempdir()?;
    for (path, body) in files {
        write(root.path(), path, body)?;
    }
    let output = root.path().join("output/grapharch");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(root.path())
        .arg("--output")
        .arg(&output)
        .arg("--offline")
        .output()
        .await?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let home = std::fs::read_to_string(output.join("site/index.html"))?;
    let selector = scraper::Selector::parse(".repository-resources a").unwrap();
    let icon = scraper::Selector::parse("svg[data-icon]").unwrap();
    let home = scraper::Html::parse_document(&home);
    for link in home.select(&selector) {
        let label = link.text().collect::<String>();
        let expected = match label.as_str() {
            "crates.io" => "crates-io",
            "npm" => "npm",
            "PyPI" => "pypi",
            _ => continue,
        };
        let shown = link
            .select(&icon)
            .next()
            .and_then(|svg| svg.value().attr("data-icon"));
        ensure!(
            shown == Some(expected),
            "{label} shows the icon {shown:?}"
        );
    }
    Ok(home
        .select(&selector)
        .map(|link| {
            (
                link.text().collect::<String>(),
                link.value().attr("href").unwrap_or_default().to_owned(),
            )
        })
        .filter(|(label, _)| {
            matches!(label.as_str(), "crates.io" | "npm" | "PyPI")
        })
        .collect())
}

fn links(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(label, url)| ((*label).to_owned(), (*url).to_owned()))
        .collect()
}

#[tokio::test]
async fn plain_readme_links_to_own_packages_reach_the_footer() -> Result<()> {
    let found = footer(&[
        ("Cargo.toml", CARGO),
        ("src/lib.rs", ""),
        ("package.json", NPM),
        ("pyproject.toml", PYTHON),
        (
            "README.md",
            "# Pets\n\nInstall from [crates.io](https://crates.io/crates/pets), \
             [npm](https://www.npmjs.com/package/@example/pets) or \
             [PyPI](https://pypi.org/project/pets-py/). Uses \
             [age](https://crates.io/crates/age).\n",
        ),
    ])
    .await?;
    assert_eq!(
        found,
        links(&[
            ("crates.io", "https://crates.io/crates/pets"),
            ("PyPI", "https://pypi.org/project/pets-py/"),
            (
                "npm",
                "https://www.npmjs.com/package/@example/pets"
            ),
        ])
    );
    Ok(())
}

#[tokio::test]
async fn packages_a_workflow_publishes_reach_the_footer() -> Result<()> {
    let found = footer(&[
        ("Cargo.toml", CARGO),
        ("src/lib.rs", ""),
        ("node/package.json", NPM),
        ("python/pyproject.toml", PYTHON),
        ("README.md", "# Pets\n"),
        (
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  publish:\n    steps:\n      - uses: \
             example/actions/publish-tested-crate@v1\n        env:\n          \
             CARGO_REGISTRY_TOKEN: ${{ secrets.TOKEN }}\n      - \
             working-directory: node\n        run: pnpm publish\n      - \
             uses: pypa/gh-action-pypi-publish@release/v1\n",
        ),
    ])
    .await?;
    assert_eq!(
        found,
        links(&[
            ("crates.io", "https://crates.io/crates/pets"),
            ("PyPI", "https://pypi.org/project/pets-py/"),
            (
                "npm",
                "https://www.npmjs.com/package/@example/pets"
            ),
        ])
    );
    Ok(())
}

#[tokio::test]
async fn unpublished_packages_and_dry_runs_claim_no_registry() -> Result<()> {
    let found = footer(&[
        ("Cargo.toml", CARGO),
        ("src/lib.rs", ""),
        ("package.json", NPM),
        (
            "README.md",
            "# Pets\n\n[age](https://crates.io/crates/age)\n",
        ),
        (
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  check:\n    steps:\n      - run: cargo \
             publish --dry-run\n      - run: npm publish --dry-run\n",
        ),
    ])
    .await?;
    assert_eq!(found, links(&[]));
    Ok(())
}

#[tokio::test]
async fn a_workspace_shows_one_link_per_registry() -> Result<()> {
    let found = footer(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n\n[package]\nname = \
             \"pets\"\nversion = \"1.0.0\"\n",
        ),
        ("src/lib.rs", ""),
        (
            "crates/core/Cargo.toml",
            "[package]\nname = \"a-pets-core\"\nversion = \"1.0.0\"\n",
        ),
        ("crates/core/src/lib.rs", ""),
        (
            "README.md",
            "# Pets\n\n[a-pets-core](https://crates.io/crates/a-pets-core) \
             and [pets](https://crates.io/crates/pets)\n",
        ),
    ])
    .await?;
    assert_eq!(
        found,
        links(&[("crates.io", "https://crates.io/crates/pets")])
    );
    Ok(())
}
