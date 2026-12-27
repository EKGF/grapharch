//! A license without a file extension in the content directory has a page,
//! whether or not a `ga:Project` declares the website: in the Repository
//! chapter when the website has one. A project's license in a text file keeps
//! its address.
use {
    anyhow::{Result, ensure},
    std::{collections::BTreeSet, path::Path},
    tokio::process::Command,
};

const PROJECT: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <https://example.org/harbour#> .
ex:site a ga:Project ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:target ex:website .
ex:scope a ga:Scope . ex:profile a ga:Profile .
ex:website a ga:Target ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:profile ex:profile ; ga:renderer ga:WebsiteRenderer ;
  ga:destination "site" .
"#;
const MANIFEST: (&str, &str) = (
    "Cargo.toml",
    "[package]\nname = \"harbour\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
);
const FILES: [(&str, &str); 3] = [
    ("index.md", "# Harbour\n"),
    ("LICENSE", "Moor here freely.\n"),
    ("cranes/LICENSE", "Lift nothing.\n"),
];

/// The pages with the text of a license, and the text files, of the website
/// that a build of [`FILES`] and `more` makes.
async fn licenses(more: &[(&str, &str)]) -> Result<BTreeSet<String>> {
    let root = tempfile::tempdir()?;
    for (path, text) in FILES.iter().chain(more) {
        let path = root.path().join("source").join(path);
        std::fs::create_dir_all(path.parent().expect("beneath the source"))?;
        std::fs::write(path, text)?;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "source", "--output", "output"])
        .current_dir(root.path())
        .output()
        .await?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let site = root.path().join("output/site");
    let mut found = BTreeSet::new(); // bounded: one small site.
    let mut directories = vec![site.clone()]; // bounded: one small site.
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory)? {
            let path = entry?.path();
            if path.is_dir() {
                directories.push(path);
            } else if shows_license(&path)? {
                found.insert(path.strip_prefix(&site)?.display().to_string());
            }
        }
    }
    Ok(found)
}

fn shows_license(path: &Path) -> Result<bool> {
    if !path
        .extension()
        .is_some_and(|kind| kind == "html" || kind == "txt") ||
        path.ends_with("llms-full.txt")
    {
        return Ok(false);
    }
    let text = std::fs::read_to_string(path)?;
    Ok(FILES[1..]
        .iter()
        .any(|(_, license)| text.contains(license.trim())))
}

#[tokio::test]
async fn a_license_has_a_page_with_and_without_a_project() -> Result<()> {
    let inferred = licenses(&[MANIFEST]).await?;
    let declared = licenses(&[MANIFEST, ("grapharch.ttl", PROJECT)]).await?;
    ensure!(
        inferred == declared &&
            declared.contains("repository/licensing/index.html"),
        "without a project {inferred:#?}; with one {declared:#?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_license_has_a_page_without_a_repository_chapter() -> Result<()> {
    let found = licenses(&[("grapharch.ttl", PROJECT)]).await?;
    ensure!(
        found.contains("licenses/LICENSE/index.html"),
        "{found:#?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_license_in_a_text_file_keeps_its_address() -> Result<()> {
    let text = "Moor here freely.\n";
    let found =
        licenses(&[("grapharch.ttl", PROJECT), ("COPYING.txt", text)]).await?;
    ensure!(found.contains("COPYING.txt"), "{found:#?}");
    Ok(())
}
