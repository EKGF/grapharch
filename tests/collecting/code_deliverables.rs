//! The Code chapter's Deliverables section: what each fixture repository
//! publishes is recorded as RDF and rendered as a landing page with one
//! page per deliverable.
use {
    anyhow::Result,
    grapharch::app::quick_build::{BuildOptions, BuildRequest},
    grapharch_core::dataset::Dataset,
    std::path::{Path, PathBuf},
    tokio::{fs, process::Command},
};

const GA: &str = "https://ekgf.org/ontology/grapharch#";
const DOAP: &str = "http://usefulinc.com/ns/doap#";

/// A copy of `tests/fixtures/code-deliverables/<name>` outside this
/// repository's Git work tree, so discovery sees only the fixture.
fn fixture(name: &str) -> Result<tempfile::TempDir> {
    let source: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "tests/fixtures/code-deliverables",
        name,
    ]
    .iter()
    .collect();
    let target = tempfile::tempdir()?;
    copy(&source, target.path())?;
    Ok(target)
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let path = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            std::fs::create_dir_all(&path)?;
            copy(&entry.path(), &path)?;
        } else {
            std::fs::copy(entry.path(), path)?;
        }
    }
    Ok(())
}

/// `(kind, name, registry page)` of every collected deliverable.
async fn deliverables(
    dataset: &Dataset,
) -> Result<Vec<(String, String, String)>> {
    let mut rows = dataset
        .select(format!(
            "SELECT ?kind ?name ?page WHERE {{ GRAPH ?g {{ ?d a \
             <{GA}Deliverable> ; <{GA}deliverableKind> ?kind ; <{DOAP}name> \
             ?name . OPTIONAL {{ ?d <{GA}registryPage> ?page }} }} }} ORDER \
             BY ?kind ?name"
        ))
        .await?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let value = |name: &str| {
            row.get(name).map_or(String::new(), |term| {
                match term {
                    oxrdf::Term::NamedNode(node) => {
                        node.as_str().trim_start_matches(GA).to_owned()
                    },
                    oxrdf::Term::Literal(literal) => literal.value().to_owned(),
                    other => other.to_string(),
                }
            })
        };
        out.push((value("kind"), value("name"), value("page")));
    }
    Ok(out)
}

async fn collect(root: &Path) -> Result<Dataset> {
    let output = tempfile::tempdir()?;
    let (dataset, _plan) = BuildRequest {
        source:  root.into(),
        output:  Some(output.path().join("build")),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    Ok(dataset)
}

async fn build(root: &Path) -> Result<tempfile::TempDir> {
    let output = tempfile::tempdir()?;
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict"])
        .arg(root)
        .arg("--output")
        .arg(output.path())
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(output)
}

fn owned(rows: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    rows.iter()
        .map(|(a, b, c)| ((*a).into(), (*b).into(), (*c).into()))
        .collect()
}

#[tokio::test]
async fn rust_crate_binary_image_and_release_assets() -> Result<()> {
    let root = fixture("rust-cli")?;
    assert_eq!(
        deliverables(&collect(root.path()).await?).await?,
        owned(&[
            ("BinaryDeliverable", "harbour-cli", ""),
            (
                "ContainerImageDeliverable",
                "ghcr.io/acme/harbour",
                "https://github.com/acme/harbour/pkgs/container/harbour",
            ),
            (
                "CrateDeliverable",
                "harbour",
                "https://crates.io/crates/harbour"
            ),
            (
                "ReleaseAssetDeliverable",
                "dist/harbour-*.zip",
                "https://github.com/acme/harbour/releases",
            ),
        ])
    );
    let output = build(root.path()).await?;
    let site = output.path().join("site");
    let home = fs::read_to_string(site.join("index.html")).await?;
    assert!(home.contains("href=\"code/\""), "Code tab");
    let section = fs::read_to_string(site.join("code/index.html")).await?;
    let (deliverables, modules) = (
        section.find(">Deliverables<").expect("Deliverables row"),
        section.find(">Modules<").expect("Modules row"),
    );
    assert!(
        deliverables < modules,
        "Deliverables precede Modules"
    );
    let landing =
        fs::read_to_string(site.join("code/deliverables/index.html")).await?;
    for expected in ["Crates", "Binaries", "Container images", "Release assets"]
    {
        assert!(landing.contains(expected), "{expected} missing");
    }
    let image =
        fs::read_to_string(site.join(
            "code/deliverables/images/ghcr.io~2facme~2fharbour/index.html",
        ))
        .await?;
    assert!(
        image.contains("docker/Dockerfile"),
        "built-from Dockerfile"
    );
    assert!(
        image.contains(".github/workflows/release.yml"),
        "evidence"
    );
    assert!(image.contains("docker/build-push-action pushes"));
    let krate = fs::read_to_string(
        site.join("code/deliverables/crates/harbour/index.html"),
    )
    .await?;
    assert!(krate.contains("0.3.1"));
    assert!(krate.contains("MIT OR Apache-2.0"));
    assert!(krate.contains("runs cargo publish --locked"));
    Ok(())
}

#[tokio::test]
async fn python_distribution_and_console_script() -> Result<()> {
    let root = fixture("python-lib")?;
    assert_eq!(
        deliverables(&collect(root.path()).await?).await?,
        owned(&[
            ("BinaryDeliverable", "harbour-report", ""),
            (
                "PythonDistributionDeliverable",
                "harbour-tools",
                "https://pypi.org/project/harbour-tools/",
            ),
        ])
    );
    let output = build(root.path()).await?;
    let script = fs::read_to_string(output.path().join(
        "site/code/deliverables/binaries/python/harbour-report/index.html",
    ))
    .await?;
    assert!(script.contains("harbour.report"), "source module");
    Ok(())
}

#[tokio::test]
async fn npm_package_and_bin_command_without_code_modules() -> Result<()> {
    let root = fixture("node-cli")?;
    assert_eq!(
        deliverables(&collect(root.path()).await?).await?,
        owned(&[
            ("BinaryDeliverable", "harbour", ""),
            (
                "NpmPackageDeliverable",
                "@acme/harbour",
                "https://www.npmjs.com/package/@acme/harbour",
            ),
        ])
    );
    let output = build(root.path()).await?;
    let landing = fs::read_to_string(
        output.path().join("site/code/deliverables/index.html"),
    )
    .await?;
    assert!(landing.contains("npm packages"));
    let section =
        fs::read_to_string(output.path().join("site/code/index.html")).await?;
    assert!(
        !section.contains(">Modules<"),
        "no Modules section without code modules"
    );
    Ok(())
}

#[tokio::test]
async fn deliverables_of_a_kind_are_listed_by_name() -> Result<()> {
    // Enough names that the order of their identifiers is another one.
    const NAMES: [&str; 8] = [
        "anchor", "berth", "crane", "dock", "ferry", "harbour", "pier", "quay",
    ];
    let root = tempfile::tempdir()?;
    fs::write(
        root.path().join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/*\"]\n",
    )
    .await?;
    fs::write(root.path().join("README.md"), "# Harbour\n").await?;
    for name in NAMES {
        let package = root.path().join("crates").join(name);
        fs::create_dir_all(package.join("src")).await?;
        fs::write(
            package.join("Cargo.toml"),
            format!(
                "[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \
                 \"2024\"\nlicense = \"MIT\"\n"
            ),
        )
        .await?;
        fs::write(package.join("src/lib.rs"), "//! A part.\n").await?;
    }
    let output = build(root.path()).await?;
    let landing = fs::read_to_string(
        output.path().join("site/code/deliverables/index.html"),
    )
    .await?;
    let (_, listed) = landing
        .split_once(">Crates</h2>")
        .or_else(|| landing.split_once("id=\"crates\""))
        .expect("a list of crates");
    let places: Vec<_> = NAMES
        .iter()
        .map(|name| listed.find(&format!(">{name} (Crate)<")).expect(name))
        .collect();
    assert!(places.is_sorted(), "{places:?}");
    Ok(())
}
