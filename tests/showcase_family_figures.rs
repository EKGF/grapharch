//! Authored family figures of a publication discovered from repository hints.
//! Their image collector uses name `ga:sourcePath` from the source root, in
//! whatever directory of the source the RDF files are.
#[path = "support/family_repository.rs"]
mod family_repository;

use {
    anyhow::Result,
    grapharch::app::ontology_family::{self, FamilySource},
    grapharch_collectors_git::git::{TargetSelection, remote_publication},
    grapharch_core::dataset::Dataset,
    std::path::Path,
};

const PROJECT: &str = r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix pub:<https://ekgf.org/ontology/artifact-publication#> .
@prefix dct:<http://purl.org/dc/terms/> .
<urn:example:project> a ga:Project; ga:target <urn:example:target> .
<urn:example:scope> a ga:Scope .
<urn:example:profile> a ga:Profile; pub:publishesFamily <urn:example:family> .
<urn:example:target> a ga:Target; dct:title "Figure family"; dct:description "A repository-backed example.";
 <http://www.w3.org/2000/01/rdf-schema#comment> "Documentation preview.";
 ga:scope <urn:example:scope>; ga:profile <urn:example:profile>; ga:renderer ga:SpecificationRenderer ; ga:documentType ga:SpecificationDocument ; ga:slug "target"; ga:destination "site/specification";
 ga:thisVersion <https://example.org/reference/>; ga:latestVersion <https://example.org/reference/>;
 ga:license <https://creativecommons.org/publicdomain/zero/1.0/>; ga:publicationStatus "Draft";
 ga:publicationDate "2026-10-25"^^<http://www.w3.org/2001/XMLSchema#date>; ga:publisher <urn:example:authority> .
<urn:example:authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; ga:slug "example"; <http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en; ga:shortName "Example" .
"#;

const FIGURES: &str = r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix dct:<http://purl.org/dc/terms/> .
<https://example.org/ontology#> ga:figure <urn:example:figure> .
<urn:example:figure> a ga:Figure ; ga:asset <urn:example:figureAsset> ; ga:order 1 ;
    dct:title "One illustrated idea." .
<urn:example:project> ga:collector <urn:example:figureImage> .
<urn:example:figureImage> a ga:CollectorUse ; ga:collectorType ga:ImageCollector ;
    ga:source "publication/site/figures/idea.svg" ; ga:sourcePath "publication/site/figures/idea.svg" ;
    ga:asset <urn:example:figureAsset> .
"#;

const VOCABULARY: &str = r#"
@prefix owl:<http://www.w3.org/2002/07/owl#> . @prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
@prefix gov:<https://ekgf.org/ontology/artifact-governance#> . @prefix sh:<http://www.w3.org/ns/shacl#> .
<urn:example:family> a gov:Family; rdfs:label "Figure family"@en .
<https://example.org/ontology#> a owl:Ontology; gov:inFamily <urn:example:family>; rdfs:label "Figure ontology"@en; sh:declare [sh:prefix "example";sh:namespace "https://example.org/ontology#"] .
<https://example.org/ontology#Thing> a owl:Class;rdfs:label "Thing"@en;rdfs:comment "Illustrated term"@en .
"#;

/// A website containing the family reference whose page shows the same image
/// file as the figure.
const WEBSITE: &str = r#"
@prefix ga:<https://ekgf.org/ontology/grapharch#> .
@prefix dct:<http://purl.org/dc/terms/> .
<urn:example:project> ga:target <urn:example:website> ; ga:contentSource "publication/site" ;
    ga:excludeSourcePath "publication/figures.ttl" .
<urn:example:website> a ga:Target ; dct:title "Figure site" ; ga:scope <urn:example:websiteScope> ;
    ga:profile <urn:example:websiteProfile> ; ga:renderer ga:WebsiteRenderer ;
    ga:publicationUrl <https://example.org/> ; ga:destination "site" ;
    ga:containsTarget <urn:example:target> .
<urn:example:websiteScope> a ga:Scope .
<urn:example:websiteProfile> a ga:Profile ; ga:layout "documentation" .
"#;

const PAGE: &str =
    "# Figure site\n\n![One illustrated idea.](figures/idea.svg)\n";

const IMAGE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>"#;

/// A repository with its project hints in `publication/`.
fn repository(root: &Path) -> Result<()> {
    repository_with_hints(root, "publication", FIGURES)
}

/// A repository with its project hints in `hints`, and the image of its figure
/// in another directory.
fn repository_with_hints(root: &Path, hints: &str, figure: &str) -> Result<()> {
    std::fs::create_dir_all(root.join("publication/site/figures"))?;
    let hints = root.join(hints);
    std::fs::create_dir_all(&hints)?;
    std::fs::write(hints.join("grapharch.ttl"), PROJECT)?;
    // Only the conventional file is read from the hidden directory.
    let figures = if hints.ends_with(".grapharch") {
        root.join("publication")
    } else {
        hints
    };
    std::fs::write(figures.join("figures.ttl"), figure)?;
    std::fs::write(
        root.join("publication/site/figures/idea.svg"),
        IMAGE,
    )?;
    std::fs::write(root.join("vocabulary.ttl"), VOCABULARY)?;
    Ok(())
}

/// The same repository with a website page showing the figure's image.
fn website_repository(root: &Path) -> Result<()> {
    repository(root)?;
    std::fs::write(root.join("publication/website.ttl"), WEBSITE)?;
    std::fs::write(root.join("publication/site/index.md"), PAGE)?;
    Ok(())
}

async fn retains_figure_asset(dataset: &Dataset) -> Result<bool> {
    let mut rows = dataset
        .select(
            "SELECT ?g WHERE { GRAPH ?g { <urn:example:figureAsset> a \
             <https://ekgf.org/ontology/grapharch#BinaryAsset> } } LIMIT 1"
                .to_owned(),
        )
        .await?;
    Ok(rows.next().await?.is_some())
}

#[tokio::test]
async fn image_paths_start_at_the_source_root_wherever_the_hints_are()
-> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    repository(&source)?;
    let dataset = Dataset::memory()?;
    let observed = dataset.clone();
    ontology_family::collect_discovered_from(
        dataset,
        FamilySource::Directory(&source),
        None,
        &TargetSelection::All,
        2,
    )
    .await?;
    assert!(retains_figure_asset(&observed).await?);
    let (url, _) =
        family_repository::bare_copy(&source, &root.path().join("remote"))?;
    let prepared = remote_publication(
        &grapharch_core::network::Network::online(),
        &url,
        "HEAD",
        &root.path().join("cache"),
        None,
        &TargetSelection::All,
    )
    .await?;
    let built =
        ontology_family::collect_prepared(Dataset::memory()?, prepared, 2)
            .await?;
    assert!(retains_figure_asset(&built.dataset).await?);
    Ok(())
}

#[tokio::test]
async fn a_website_and_its_family_figure_publish_one_shared_image_file()
-> Result<()> {
    use grapharch::registry::renderers::{PublishOutcome, Publisher};
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    website_repository(&source)?;
    let (url, _) =
        family_repository::bare_copy(&source, &root.path().join("remote"))?;
    let prepared = remote_publication(
        &grapharch_core::network::Network::online(),
        &url,
        "HEAD",
        &root.path().join("cache"),
        None,
        &TargetSelection::All,
    )
    .await?;
    let built =
        ontology_family::collect_prepared(Dataset::memory()?, prepared, 2)
            .await?;
    let output = tempfile::tempdir()?;
    for plan in &built.plans {
        let PublishOutcome::Published(_) =
            Publisher::new(built.dataset.clone())
                .with_edition(grapharch_core::pdf_name::Edition::Default)
                .render(plan, output.path())
                .await?
        else {
            panic!("expected a publication")
        };
    }
    Ok(())
}

/// `grapharch build` of a repository that declares a paginated specification
/// and a PDF of its family, whose chapter has one authored figure.
struct FigureBuild {
    root:     tempfile::TempDir,
    messages: String,
}

impl FigureBuild {
    /// Build with `image` as the figure's image file, or without one.
    async fn run(image: Option<&str>) -> Result<Self> {
        Self::with_hints("publication", image).await
    }

    /// As [`Self::run`], with the definitions in the directory `hints`.
    async fn with_hints(hints: &str, image: Option<&str>) -> Result<Self> {
        Self::with(hints, FIGURES, image).await
    }

    /// As [`Self::run`], where the definitions name the image with `path`.
    async fn with_path(path: &str, image: Option<&str>) -> Result<Self> {
        let figures = FIGURES.replace(
            "ga:sourcePath \"publication/site/figures/idea.svg\"",
            &format!("ga:sourcePath \"{path}\""),
        );
        Self::with("publication", &figures, image).await
    }

    async fn with(
        hints: &str,
        figures: &str,
        image: Option<&str>,
    ) -> Result<Self> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        repository_with_hints(&source, hints, figures)?;
        let file = source.join("publication/site/figures/idea.svg");
        match image {
            Some(image) => std::fs::write(&file, image)?,
            None => std::fs::remove_file(&file)?,
        }
        std::fs::write(
            source.join(hints).join("grapharch.ttl"),
            PROJECT.replace(
                "ga:SpecificationRenderer",
                "ga:SpecificationPagesRenderer",
            ) + PDF,
        )?;
        std::fs::write(source.join("README.md"), "# Figures\n\nProse.\n")?;
        let result =
            tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
                // The log shows an image that any rendering, also one that
                // only outlines the specification, could not resolve.
                .env_remove("RUST_LOG")
                .args(["-v", "build", "--offline", "--output"])
                .arg(root.path().join("output"))
                .arg(&source)
                .output()
                .await?;
        let messages = String::from_utf8_lossy(&result.stdout).into_owned() +
            &String::from_utf8_lossy(&result.stderr);
        assert!(result.status.success(), "{messages}");
        Ok(Self { root, messages })
    }

    /// The published page of the ontology's chapter.
    fn chapter(&self) -> Result<String> {
        let specs = self.root.path().join("output");
        for entry in walkdir(&specs)? {
            if entry.ends_with("example/index.html") {
                return Ok(std::fs::read_to_string(entry)?);
            }
        }
        anyhow::bail!("no chapter page beneath {}", specs.display())
    }
}

fn walkdir(root: &Path) -> Result<Vec<std::path::PathBuf>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let path = entry?.path();
        if path.is_dir() {
            files.extend(walkdir(&path)?);
        } else {
            files.push(path);
        }
    }
    Ok(files)
}

const PDF: &str = r#"
<urn:example:project> ga:target <urn:example:pdf> .
<urn:example:pdf> a ga:Target; dct:title "Figure family"; dct:description "A repository-backed example.";
 <http://www.w3.org/2000/01/rdf-schema#comment> "Documentation preview.";
 ga:scope <urn:example:scope>; ga:profile <urn:example:profile>; ga:renderer ga:TypstRenderer ; ga:documentType ga:SpecificationDocument ; ga:slug "book"; ga:destination "site/pdf";
 ga:thisVersion <https://example.org/book.pdf>; ga:latestVersion <https://example.org/book.pdf>;
 ga:license <https://creativecommons.org/publicdomain/zero/1.0/>; ga:publicationStatus "Draft";
 ga:publicationDate "2026-10-25"^^<http://www.w3.org/2001/XMLSchema#date>; ga:publisher <urn:example:authority> .
"#;

#[tokio::test]
async fn a_build_shows_the_figures_of_its_paginated_specification() -> Result<()>
{
    // The path of an image is the same wherever the definitions are.
    for hints in ["", "publication", "docs", ".grapharch"] {
        let build = FigureBuild::with_hints(hints, Some(IMAGE)).await?;
        let chapter = build.chapter()?;
        assert!(
            chapter.contains("<figure class=\"ga-figure\"><img ") &&
                chapter.contains(
                    "<figcaption>One illustrated idea.</figcaption>"
                ),
            "{hints}: {chapter}"
        );
        assert!(
            !build.messages.contains("image-unresolved"),
            "{hints}: {}",
            build.messages
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_figure_without_a_usable_image_keeps_its_caption_and_the_site()
-> Result<()> {
    let unsafe_image =
        r#"<svg xmlns="http://www.w3.org/2000/svg"><script/></svg>"#;
    for image in [None, Some(unsafe_image)] {
        let build = FigureBuild::run(image).await?;
        assert!(build.root.path().join("output/site/index.html").is_file());
        let chapter = build.chapter()?;
        assert!(
            chapter.contains("One illustrated idea."),
            "{chapter}"
        );
        assert!(
            !chapter.contains("<img src=\"figure-1"),
            "{chapter}"
        );
        assert!(
            build.messages.lines().any(|issue| {
                issue.contains("image-unresolved") &&
                    (image.is_some() ||
                        issue.contains(
                            "publication/site/figures/idea.svg",
                        )) &&
                    issue.contains("https://example.org/ontology#")
            }),
            "the issue names the ontology's chapter: {}",
            build.messages
        );
    }
    Ok(())
}

/// Before 0.3.38 the paths started at the definitions.
#[tokio::test]
async fn a_path_from_the_definitions_names_the_one_from_the_source_root()
-> Result<()> {
    let build =
        FigureBuild::with_path("site/figures/idea.svg", Some(IMAGE)).await?;
    let expected = "ga:sourcePath \"publication/site/figures/idea.svg\"";
    assert!(
        build.messages.lines().any(|issue| {
            issue.starts_with("error: image-unresolved") &&
                issue.contains("image site/figures/idea.svg") &&
                issue.contains(expected)
        }),
        "{}",
        build.messages
    );
    Ok(())
}
