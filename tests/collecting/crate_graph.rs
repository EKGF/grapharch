//! The stage fence, as documented in the architecture's code layout, is the
//! dependency graph of the workspace crates: a foundation crate depends on no
//! other crate and every crate may use it; `grapharch-core` depends on no
//! stage; a model crate depends only on core and every later crate may use it;
//! the preview server depends only on core and no stage depends on
//! it; the planner, support crates and suites depend only on core, their
//! kind's support crate and the suites listed here; the `grapharch` app
//! depends on everything. Cargo enforces each edge at compile time; this
//! test keeps the graph equal to the documented one. Test-only code may use
//! another stage's crates as fixtures (dev-dependencies), but never the app
//! and never in a cycle. The manifests also keep RDF parsing and writing in
//! our own codecs.
use {
    anyhow::{Context, Result, ensure},
    serde::Deserialize,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
        process::Command,
    },
};

/// Suite-to-suite dependencies within one kind, besides the kind's support
/// crate (`grapharch-collector-support`, `grapharch-documentor-support`,
/// `grapharch-render-engine`). Each is a declared allowance:
///
/// - the Git suite reads the Markdown, images and RDF of a pinned revision with
///   the Markdown, Image and RDF suites, and the Markdown suite reads image
///   references;
/// - the Thing suite documents each thing in the way in which the Vocabulary
///   suite documents a term;
/// - the RDF suite documents the terms of a file with the Vocabulary suite, and
///   its pages lead to those of the Thing suite;
/// - the OWL Class Diagram Renderer Suite is a fragment renderer embedded in
///   every Markdown rendering: the render engine's Markdown pipeline and the
///   Website, PDF and Bookshelf suites resolve class-diagram blocks with it;
/// - the Website suite publishes each ontology page's file and its other
///   serializations through the Ontology Formats Renderer Suite;
/// - the Bookshelf suite composes each module book from the Specification
///   suite's pages and the PDF suite's Typst document.
const SUITE_EDGES: &[(&str, &str)] = &[
    (
        "grapharch-collectors-git",
        "grapharch-collectors-image",
    ),
    (
        "grapharch-collectors-git",
        "grapharch-collectors-markdown",
    ),
    (
        "grapharch-collectors-markdown",
        "grapharch-collectors-image",
    ),
    (
        "grapharch-documentors-rdf",
        "grapharch-documentors-things",
    ),
    (
        "grapharch-documentors-rdf",
        "grapharch-documentors-vocabulary",
    ),
    (
        "grapharch-documentors-things",
        "grapharch-documentors-vocabulary",
    ),
    (
        "grapharch-render-engine",
        "grapharch-renderers-class-diagram",
    ),
    (
        "grapharch-renderers-website",
        "grapharch-renderers-class-diagram",
    ),
    (
        "grapharch-renderers-pdf",
        "grapharch-renderers-class-diagram",
    ),
    (
        "grapharch-renderers-bookshelf",
        "grapharch-renderers-class-diagram",
    ),
    (
        "grapharch-renderers-bookshelf",
        "grapharch-renderers-specification",
    ),
    (
        "grapharch-renderers-website",
        "grapharch-renderers-ontology-formats",
    ),
    (
        "grapharch-renderers-bookshelf",
        "grapharch-renderers-pdf",
    ),
];

/// Suites below their kind's support crate: the support crate depends on
/// them, so they depend only on core.
const BELOW_SUPPORT: &[&str] = &["grapharch-renderers-class-diagram"];

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name:         String,
    dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    kind: Option<String>,
}

/// A workspace crate's place in the stage layout.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Foundation,
    Core,
    Model,
    Planner,
    Preview,
    App,
    Support(&'static str),
    Suite(&'static str),
}

impl Place {
    fn of(name: &str) -> Result<Self> {
        Ok(match name {
            "grapharch-rdf-io" | "grapharch-yaml" => Self::Foundation,
            "grapharch-core" => Self::Core,
            "grapharch-class-diagram" | "grapharch-known-vocabularies" => {
                Self::Model
            },
            "grapharch-planner" => Self::Planner,
            "grapharch-preview" => Self::Preview,
            "grapharch" => Self::App,
            "grapharch-collector-support" => Self::Support("collector"),
            "grapharch-documentor-support" => Self::Support("documentor"),
            "grapharch-render-engine" => Self::Support("renderer"),
            _ if name.starts_with("grapharch-collectors-") => {
                Self::Suite("collector")
            },
            _ if name.starts_with("grapharch-documentors-") => {
                Self::Suite("documentor")
            },
            _ if name.starts_with("grapharch-renderers-") => {
                Self::Suite("renderer")
            },
            _ => anyhow::bail!("crate {name} has no place in the stage layout"),
        })
    }

    fn support(kind: &str) -> &'static str {
        match kind {
            "collector" => "grapharch-collector-support",
            "documentor" => "grapharch-documentor-support",
            _ => "grapharch-render-engine",
        }
    }

    fn may_depend(self, from: &str, to: &str) -> bool {
        if Self::of(to).is_ok_and(|place| place == Self::Foundation) {
            return self != Self::Foundation;
        }
        if self == Self::Foundation {
            return false;
        }
        if to == "grapharch-core" || self == Self::App {
            return true;
        }
        if Self::of(to).is_ok_and(|place| place == Self::Model) {
            return !matches!(self, Self::Core | Self::Model);
        }
        let declared = SUITE_EDGES.contains(&(from, to));
        match self {
            Self::Foundation |
            Self::Core |
            Self::Model |
            Self::Planner |
            Self::Preview => false,
            Self::Support(_) => declared,
            Self::Suite(kind) => {
                declared ||
                    (to == Self::support(kind) &&
                        !BELOW_SUPPORT.contains(&from))
            },
            Self::App => true,
        }
    }
}

fn metadata() -> Result<Metadata> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps", "--locked"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .context("run cargo metadata")?;
    ensure!(output.status.success(), "cargo metadata failed");
    Ok(serde_json::from_slice(&output.stdout)?)
}

#[test]
fn crate_dependencies_follow_the_stage_fence() -> Result<()> {
    let metadata = metadata()?;
    let members: BTreeSet<_> =
        metadata.packages.iter().map(|p| p.name.as_str()).collect();
    let mut violations = Vec::new();
    let mut graph: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for package in &metadata.packages {
        let place = Place::of(&package.name)?;
        for dependency in &package.dependencies {
            if !members.contains(dependency.name.as_str()) {
                continue;
            }
            graph
                .entry(package.name.as_str())
                .or_default()
                .insert(dependency.name.as_str());
            let test_only = dependency.kind.as_deref() == Some("dev");
            let allowed = if test_only {
                dependency.name != "grapharch"
            } else {
                place.may_depend(&package.name, &dependency.name)
            };
            if !allowed {
                violations.push(format!(
                    "{} -> {}{}",
                    package.name,
                    dependency.name,
                    if test_only { " (dev)" } else { "" }
                ));
            }
        }
        if !matches!(place, Place::Foundation | Place::Core) {
            ensure!(
                package.dependencies.iter().any(|d| {
                    d.name == "grapharch-core" ||
                        Place::of(&d.name)
                            .is_ok_and(|place| place == Place::Foundation)
                }),
                "{} must build on grapharch-core or a foundation crate",
                package.name
            );
        }
    }
    ensure!(
        violations.is_empty(),
        "crate dependencies crossing the stage fence:\n{}",
        violations.join("\n")
    );
    let mut order = Vec::new();
    while order.len() < members.len() {
        let ready: Vec<_> = members
            .iter()
            .filter(|name| !order.contains(*name))
            .filter(|name| {
                graph
                    .get(**name)
                    .is_none_or(|needs| needs.iter().all(|n| order.contains(n)))
            })
            .copied()
            .collect();
        ensure!(
            !ready.is_empty(),
            "workspace crates, including dev-dependencies, form a cycle"
        );
        order.extend(ready);
    }
    Ok(())
}

/// Third-party crates that parse or write RDF.
const FOREIGN_RDF: &[&str] = &[
    "oxrdfio", "oxttl", "oxrdfxml", "oxjsonld", "rio_api", "sophia",
];

#[test]
fn rdf_is_read_and_written_only_through_our_codecs() -> Result<()> {
    let mut manifests = Vec::new();
    for package in &metadata()?.packages {
        for dependency in &package.dependencies {
            if FOREIGN_RDF.contains(&dependency.name.as_str()) {
                manifests.push((package.name.clone(), dependency.name.clone()));
            }
        }
    }
    assert!(
        manifests.is_empty(),
        "read and write RDF through grapharch_rdf_io::rdf: {manifests:?}"
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut pending: Vec<PathBuf> = ["src", "crates", "tests"]
        .map(|name| root.join(name))
        .into();
    let mut uses = Vec::new();
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(directory)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") ||
                path.ends_with("tests/collecting/crate_graph.rs")
            {
                continue;
            }
            let text = std::fs::read_to_string(&path)?;
            // Oxigraph re-exports its parsers and loads files with them.
            if ["oxttl::", "oxigraph::io", ".load_from_reader("]
                .iter()
                .any(|name| text.contains(name))
            {
                uses.push(path.strip_prefix(root)?.to_owned());
            }
        }
    }
    assert!(
        uses.is_empty(),
        "RDF parsed outside grapharch_rdf_io::rdf: {uses:?}"
    );
    Ok(())
}
