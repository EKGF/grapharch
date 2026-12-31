//! Packages & downloads: one section for a package name, with a card for
//! each registry that something shows the package goes to.
use {
    anyhow::Result,
    grapharch::{
        app::quick_build::{BuildOptions, BuildRequest},
        registry::renderers::{PublishOutcome, Publisher},
    },
    scraper::{ElementRef, Html, Selector},
    std::path::Path,
};

async fn packages_page(files: &[(&str, &str)]) -> Result<Html> {
    let source = tempfile::tempdir()?;
    for (path, text) in files {
        let path = source.path().join(path);
        tokio::fs::create_dir_all(path.parent().unwrap_or(Path::new("")))
            .await?;
        tokio::fs::write(path, text).await?;
    }
    let out = tempfile::tempdir()?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().into(),
        output:  Some(out.path().join("build")),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let PublishOutcome::Published(site) =
        Publisher::new(dataset).render(&plan, out.path()).await?
    else {
        panic!("publication required")
    };
    Ok(Html::parse_document(
        &tokio::fs::read_to_string(
            site.directory.join("repository/packages/index.html"),
        )
        .await?,
    ))
}

fn select<'a>(scope: ElementRef<'a>, selector: &str) -> Vec<ElementRef<'a>> {
    scope.select(&Selector::parse(selector).unwrap()).collect()
}

fn text(element: ElementRef<'_>) -> String { element.text().collect() }

/// The release job calls a workflow of another repository, as EKGF
/// repositories do; nothing in the README links crates.io.
const CALLED_RELEASE: &str = "on: push\njobs:\n  release:\n    uses: \
                              example/.github/.github/workflows/release.yml@\
                              main\n    with:\n      publish-crates: true\n";

#[tokio::test]
async fn a_crate_that_a_called_workflow_publishes_links_crates_io() -> Result<()>
{
    let page = packages_page(&[
        (
            "Cargo.toml",
            "[package]\nname=\"profiles\"\nversion=\"0.2.0\"\n\
             description=\"Names of standards\"\n\
             repository=\"https://github.com/example/profiles\"\n",
        ),
        ("src/lib.rs", ""),
        ("README.md", "# Profiles\n\nNames.\n"),
        (".github/workflows/release.yml", CALLED_RELEASE),
    ])
    .await?;
    let packages = select(page.root_element(), "section.package");
    assert_eq!(packages.len(), 1);
    let hubs = select(packages[0], ".package-hub");
    assert_eq!(hubs.len(), 1);
    let link = select(hubs[0], ".package-hub-name a");
    assert_eq!(
        link[0].value().attr("href"),
        Some("https://crates.io/crates/profiles")
    );
    assert_eq!(text(link[0]), "crates.io");
    assert_eq!(
        text(select(hubs[0], ".package-kind")[0]),
        "Rust crate"
    );
    assert_eq!(
        text(select(hubs[0], ".package-version")[0]),
        "0.2.0"
    );
    // A library is added to a project, not installed as a command.
    assert_eq!(
        text(select(hubs[0], "pre")[0]).trim(),
        "cargo add profiles"
    );
    assert!(text(hubs[0]).contains("Declared in Cargo.toml"));
    assert_eq!(
        select(hubs[0], ".package-source a")[0].value().attr("href"),
        Some("https://docs.rs/profiles")
    );
    assert!(select(packages[0], ".package-registries").is_empty());
    Ok(())
}

#[tokio::test]
async fn one_name_on_two_registries_is_one_package_with_two_hubs() -> Result<()>
{
    let page = packages_page(&[
        (
            "Cargo.toml",
            "[package]\nname=\"triplify\"\nversion=\"0.3.0\"\n\
             description=\"Tables to RDF, in Rust\"\n\
             repository=\"https://github.com/example/triplify\"\n",
        ),
        ("src/main.rs", "fn main() {}\n"),
        (
            "pyproject.toml",
            "[project]\nname=\"triplify\"\nversion=\"0.3.0\"\n\
             description=\"Tables to RDF, in Python\"\n\
             requires-python=\">=3.10\"\n",
        ),
        (
            "README.md",
            "# Triplify\n\n[![PyPI](https://img.shields.io/pypi/v/triplify.svg)](https://pypi.org/project/triplify/)\n\nTables.\n",
        ),
        (".github/workflows/release.yml", CALLED_RELEASE),
    ])
    .await?;
    let packages = select(page.root_element(), "section.package");
    assert_eq!(packages.len(), 1, "one section for the one name");
    assert_eq!(text(select(packages[0], "h2")[0]), "triplify");
    assert_eq!(
        text(select(packages[0], ".package-registries")[0]),
        "Published to 2 registries: crates.io and PyPI."
    );
    let hubs = select(packages[0], ".package-hub");
    let seen: Vec<_> = hubs
        .iter()
        .map(|hub| {
            let link = select(*hub, ".package-hub-name a")[0];
            (
                text(link),
                link.value().attr("href").unwrap().to_owned(),
                text(select(*hub, ".package-kind")[0]),
                text(select(*hub, "pre")[0]).trim().to_owned(),
            )
        })
        .collect();
    assert_eq!(seen, [
        (
            "crates.io".to_owned(),
            "https://crates.io/crates/triplify".to_owned(),
            "Rust crate".to_owned(),
            "cargo install triplify".to_owned()
        ),
        (
            "PyPI".to_owned(),
            "https://pypi.org/project/triplify/".to_owned(),
            "Python package".to_owned(),
            "pip install triplify".to_owned()
        ),
    ]);
    assert!(text(hubs[0]).contains("Tables to RDF, in Rust"));
    assert!(text(hubs[0]).contains("Declared in Cargo.toml"));
    assert!(text(hubs[1]).contains("Tables to RDF, in Python"));
    assert!(text(hubs[1]).contains("Declared in pyproject.toml"));
    assert!(text(hubs[1]).contains("Python requirement >=3.10"));
    Ok(())
}

#[tokio::test]
async fn a_package_nothing_publishes_has_no_registry_link() -> Result<()> {
    let page = packages_page(&[
        (
            "Cargo.toml",
            "[package]\nname=\"quiet\"\nversion=\"0.1.0\"\n",
        ),
        ("src/lib.rs", ""),
        ("README.md", "# Quiet\n\nNothing.\n"),
    ])
    .await?;
    let hubs = select(
        page.root_element(),
        "section.package .package-hub",
    );
    assert_eq!(hubs.len(), 1);
    assert_eq!(
        text(select(hubs[0], ".package-hub-name")[0]),
        "Rust crate"
    );
    assert_eq!(
        text(select(hubs[0], ".package-kind")[0]),
        "No registry page recorded"
    );
    assert!(select(hubs[0], "a, pre").is_empty());
    Ok(())
}
