//! A GraphArch resource that is incomplete or wrong ends the build only in
//! the project's own definitions. In any other RDF file it is not used, and a
//! quality issue names the file and the reason.
use {
    anyhow::Result,
    base64::{Engine, engine::general_purpose::STANDARD},
    sha2::{Digest, Sha256},
    std::process::Output,
    tokio::process::Command,
};

const PREFIXES: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix ex: <https://example.org/harbour#> .
ex:Berth a owl:Class ; rdfs:label "Berth" .
"#;
const CODE: &str = "unusable-grapharch-resource";

/// Build a small website with `files`, each a path and its statements.
async fn build(files: &[(&str, &str)]) -> Result<(tempfile::TempDir, Output)> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    std::fs::create_dir_all(&source)?;
    std::fs::write(source.join("index.md"), "# Harbour\n")?;
    for (path, statements) in files {
        std::fs::write(
            source.join(path),
            format!("{PREFIXES}{statements}\n"),
        )?;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--verbose"])
        .arg(&source)
        .arg("--output")
        .arg(root.path().join("output"))
        .output()
        .await?;
    Ok((root, output))
}

/// Build `statements` in an ordinary file, and return its issues of the kind.
async fn issues(statements: &str) -> Result<Vec<String>> {
    let (_root, output) = build(&[("berths.ttl", statements)]).await?;
    let messages = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{statements}: {messages}"
    );
    Ok(messages
        .lines()
        .filter(|line| line.contains(CODE))
        .map(str::to_owned)
        .collect())
}

/// Whether a page of the website built in `root` contains `text`.
fn shows(root: &std::path::Path, text: &str) -> Result<bool> {
    let mut pages = vec![root.join("output/site")]; // bounded: one small site.
    let mut shown = false;
    while let Some(at) = pages.pop() {
        if at.is_dir() {
            for entry in std::fs::read_dir(at)? {
                pages.push(entry?.path());
            }
        } else if at.extension().is_some_and(|kind| kind == "html") &&
            !at.ends_with("quality-issues.html")
        {
            shown |= std::fs::read_to_string(&at)?.contains(text);
        }
    }
    Ok(shown)
}

#[tokio::test]
async fn an_incomplete_resource_in_an_ordinary_file_is_reported() -> Result<()>
{
    for class in [
        "BinaryAsset",
        "TextAsset",
        "FletcherDiagram",
        "Contribution",
        "Fragment",
        "Placement",
    ] {
        let found = issues(&format!("ex:thing a ga:{class} .")).await?;
        assert_eq!(found.len(), 1, "{class}: {found:?}");
        assert!(
            found[0].contains("berths.ttl") &&
                found[0].contains(&format!("ga:{class}")),
            "{found:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn so_is_one_of_a_class_of_the_file_itself() -> Result<()> {
    for class in [
        "BinaryAsset",
        "CollectorUse",
        "Contribution",
        "Fragment",
        "Placement",
        "Target",
    ] {
        let found = issues(&format!(
            "ex:Mine a owl:Class ; rdfs:subClassOf ex:Middle . ex:Middle \
             rdfs:subClassOf ga:{class} . ex:thing a ex:Mine ."
        ))
        .await?;
        assert_eq!(found.len(), 1, "{class}: {found:?}");
    }
    Ok(())
}

#[tokio::test]
async fn a_wrong_value_is_reported() -> Result<()> {
    for (class, value) in [
        ("Showcase", "ga:gitCommit \"abc\""),
        ("Showcase", "ga:gitRef \"a\", \"b\""),
        ("OntologyModule", "ga:moduleMember \"x\""),
        ("ReferenceSection", "ga:definedTermsOnly \"x\""),
        ("Component", "ga:fragment ex:no"),
    ] {
        let found =
            issues(&format!("ex:thing a ga:{class} ; {value} .")).await?;
        assert_eq!(found.len(), 1, "{class} {value}: {found:?}");
    }
    for (class, value) in [
        ("Scope", "ga:traverse ex:p"),
        ("Profile", "ga:pdfStandard ex:no"),
        ("DocumentorUse", "ga:documentorType ex:no"),
    ] {
        let found = issues(&format!(
            "ex:Mine rdfs:subClassOf ga:{class} . ex:thing a ex:Mine ; \
             {value} ."
        ))
        .await?;
        assert_eq!(found.len(), 1, "{class} {value}: {found:?}");
    }
    Ok(())
}

#[tokio::test]
async fn a_resource_that_needs_an_unusable_one_is_reported_too() -> Result<()> {
    let found = issues(
        "ex:section a ga:ReferenceSection ; ga:component ex:part . ex:part a \
         ga:Component ; ga:fragment ex:text . ex:text a ga:Fragment .",
    )
    .await?;
    for name in ["#section", "#part", "#text"] {
        assert!(
            found.iter().any(|issue| issue.contains(name)),
            "{name}: {found:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn usable_resources_and_the_rest_of_the_file_stay() -> Result<()> {
    assert!(
        issues("ex:thing a ga:Showcase ; ga:gitRef \"main\" .")
            .await?
            .is_empty()
    );
    let (root, output) =
        build(&[("berths.ttl", "ex:thing a ga:Placement .")]).await?;
    assert!(output.status.success());
    assert!(
        shows(root.path(), "Berth")?,
        "the class beside it has a page"
    );
    Ok(())
}

/// The file is collected again without the unusable resource; its
/// configuration must stay out of the pages then too.
#[tokio::test]
async fn the_configuration_in_such_a_file_stays_out_of_the_pages() -> Result<()>
{
    let mixed = "ex:quay a ga:Project ; rdfs:label \"Configured quay\" . \
                 ex:Mine rdfs:subClassOf ga:Placement ; rdfs:label \"Mine\" . \
                 ex:thing a ex:Mine .";
    let (root, output) = build(&[("berths.ttl", mixed)]).await?;
    let messages = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{messages}");
    assert!(messages.contains(CODE), "{messages}");
    assert!(shows(root.path(), "Berth")?);
    assert!(!shows(root.path(), "Configured quay")?);
    Ok(())
}

#[tokio::test]
async fn the_definitions_of_the_project_still_end_the_build() -> Result<()> {
    for (statements, message) in [
        (
            "ex:thing a ga:Placement .",
            "grapharch.ttl:7: the ga:Placement \
             <https://example.org/harbour#thing> has no ga:component, which \
             names what is placed. Add it, for example `ga:component \
             ex:introduction`",
        ),
        (
            "ex:thing a ga:Showcase ; ga:gitCommit \"abc\" .",
            "grapharch.ttl:7: the ga:Showcase \
             <https://example.org/harbour#thing> has the ga:gitCommit \
             \"abc\", which is not the 40 characters of a Git commit",
        ),
        (
            "ex:thing a ga:BinaryAsset .",
            "grapharch.ttl:7: the ga:BinaryAsset \
             <https://example.org/harbour#thing> has no ga:route, which \
             GraphArch states of each ga:BinaryAsset that it makes. Name the \
             file in a ga:CollectorUse, which makes the resource, or remove \
             its class",
        ),
        (
            "ex:thing a ga:BinaryAsset ; ga:route \"a.png\" ; ga:format \
             \"image/png\" .",
            "has no ga:contentDigest",
        ),
        (
            "ex:thing a ga:TextAsset .",
            "has no ga:route, which GraphArch states of each ga:TextAsset",
        ),
        (
            "ex:thing a ga:FletcherDiagram .",
            "has no ga:route, which GraphArch states of each \
             ga:FletcherDiagram",
        ),
    ] {
        let definitions = format!("ex:site a ga:SiteOverlay . {statements}");
        let (_root, output) = build(&[("grapharch.ttl", &definitions)]).await?;
        assert!(!output.status.success(), "{statements}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(message), "{error}");
    }
    Ok(())
}

/// The definitions of a target with this renderer, with `asset` in them.
fn declared(renderer: &str, asset: &str) -> String {
    format!(
        "ex:harbour a ga:Project ; <http://purl.org/dc/terms/title> \"Harbour\" ; ga:scope ex:all ; ga:target ex:web . \
         ex:web a ga:Target ; <http://purl.org/dc/terms/title> \"Harbour\" ; ga:scope ex:all ; ga:profile ex:plain ; \
         ga:renderer ga:{renderer} ; ga:destination \"site\" . ex:all a \
         ga:Scope . ex:plain a ga:Profile . {asset}"
    )
}

#[tokio::test]
async fn an_incomplete_asset_in_a_declared_project_ends_the_build() -> Result<()>
{
    for renderer in ["WebsiteRenderer", "HtmlRenderer"] {
        let definitions = declared(renderer, "ex:thing a ga:BinaryAsset .");
        let (_root, output) = build(&[("grapharch.ttl", &definitions)]).await?;
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{renderer}: {error}");
        assert!(
            error.contains(
                "grapharch.ttl:7: the ga:BinaryAsset \
                 <https://example.org/harbour#thing> has no ga:route"
            ),
            "{renderer}: {error}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_complete_asset_in_the_definitions_is_accepted() -> Result<()> {
    let image = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" \
                 height=\"8\"><rect width=\"8\" height=\"8\"/></svg>";
    let asset = format!(
        "ex:thing a ga:BinaryAsset ; ga:route \"assets/thing.svg\" ; \
         ga:sourcePath \"assets/thing.svg\" ; ga:format \"image/svg+xml\" ; \
         ga:contentSize {} ; ga:contentDigest \"{}\" ; ga:chunk ex:chunk . \
         ex:chunk ga:order 0 ; ga:base64 \"{}\" .",
        image.len(),
        hex::encode(Sha256::digest(image)),
        STANDARD.encode(image)
    );
    for definitions in [
        declared("WebsiteRenderer", &asset),
        format!("ex:site a ga:SiteOverlay . {asset}"),
    ] {
        let (_root, output) = build(&[("grapharch.ttl", &definitions)]).await?;
        let messages = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{messages}");
        assert!(!messages.contains(CODE), "{messages}");
    }
    // This target has no ontology to publish; the asset is not what is wrong.
    let definitions = declared("HtmlRenderer", &asset);
    let (_root, output) = build(&[("grapharch.ttl", &definitions)]).await?;
    let messages = String::from_utf8_lossy(&output.stderr);
    assert!(!messages.contains("ga:BinaryAsset"), "{messages}");
    Ok(())
}
