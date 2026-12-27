//! Only the file that defines a family's project ends the build when a
//! GraphArch statement in it is wrong. In the other files, whether of a
//! directory or fetched from Git, the mistake is a quality issue and the rest
//! of the file is published.
use {
    anyhow::{Context, Result, ensure},
    grapharch::app::ontology_family::{
        CollectedFamily,
        FamilySource,
        collect,
        collect_discovered_from,
        collect_remote,
    },
    grapharch_collectors_git::git::TargetSelection,
    grapharch_core::{dataset::Dataset, network::Network},
    std::path::Path,
};

const PROJECT: &str = "urn:harbour:project";
const TARGET: &str = "urn:harbour:specification";
const PREFIXES: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix gov: <https://ekgf.org/ontology/artifact-governance#> .
@prefix pub: <https://ekgf.org/ontology/artifact-publication#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
"#;
const DEFINITIONS: &str = r#"
<urn:harbour:project> a ga:Project ; dct:title "Harbour" ; ga:target <urn:harbour:specification> .
<urn:harbour:scope> a ga:Scope .
<urn:harbour:profile> a ga:Profile ; pub:publishesFamily <urn:harbour:family> .
<urn:harbour:family> a gov:Family ; rdfs:label "Harbour" .
<urn:harbour:specification> a ga:Target ; dct:title "Harbour" ; dct:description "One ontology." ; rdfs:comment "One ontology." ;
    ga:scope <urn:harbour:scope> ; ga:profile <urn:harbour:profile> ;
    ga:renderer ga:SpecificationPagesRenderer ; ga:destination "specification" .
<https://example.org/berth/> gov:inFamily <urn:harbour:family> .
"#;
const ONTOLOGY: &str = r#"
<https://example.org/berth/> a owl:Ontology ; rdfs:label "berth"@en ;
    rdfs:comment "About a berth."@en ;
    sh:declare [ sh:prefix "berth" ; sh:namespace "https://example.org/berth/" ] .
<https://example.org/berth/Quay> a owl:Class ; rdfs:label "Quay"@en ;
    rdfs:isDefinedBy <https://example.org/berth/> .
"#;
/// What is wrong, and the kind of issue that reports it in data.
const MISTAKES: [(&str, &str); 3] = [
    (
        "<https://example.org/berth/Quay> ga:invented \"x\" .",
        "UnknownGrapharchTerm",
    ),
    (
        "<https://example.org/berth/a> a ga:Placement .",
        "UnusableGrapharchResource",
    ),
    (
        "<https://example.org/berth/a> a ga:Showcase ; ga:gitCommit \"abc\" .",
        "UnusableGrapharchResource",
    ),
];

/// Where a family is read from, and how its definitions are found.
#[derive(Clone, Copy, Debug)]
enum Origin {
    DirectoryAndFile,
    Directory,
    Git,
    GitAndFile,
}

const ORIGINS: [Origin; 4] = [
    Origin::DirectoryAndFile,
    Origin::Directory,
    Origin::Git,
    Origin::GitAndFile,
];

impl Origin {
    /// The family of these two files.
    async fn build(
        self,
        definitions: &str,
        ontology: &str,
    ) -> Result<CollectedFamily> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        std::fs::create_dir(&source)?;
        let beside = root.path().join("definitions.ttl");
        let discovered = match self {
            Self::DirectoryAndFile | Self::GitAndFile => &beside,
            Self::Directory | Self::Git => &source.join("project.ttl"),
        };
        std::fs::write(discovered, format!("{PREFIXES}{definitions}"))?;
        std::fs::write(
            source.join("berth.ttl"),
            format!("{PREFIXES}{ontology}"),
        )?;
        let cache = root.path().join("cache");
        let network = Network::online();
        let discover = |url: Option<String>| {
            let (source, cache, network) =
                (source.clone(), cache.clone(), network.clone());
            async move {
                collect_discovered_from(
                    Dataset::memory()?.with_network(network),
                    match &url {
                        Some(url) => {
                            FamilySource::RemoteRepository {
                                url,
                                reference: "main",
                                cache: &cache,
                            }
                        },
                        None => FamilySource::Directory(&source),
                    },
                    None,
                    &TargetSelection::All,
                    2,
                )
                .await
            }
        };
        match self {
            Self::DirectoryAndFile => {
                collect(&source, &beside, PROJECT, TARGET, 2).await
            },
            Self::Directory => discover(None).await,
            Self::Git => discover(Some(commit(&source)?)).await,
            Self::GitAndFile => {
                collect_remote(
                    &network,
                    &commit(&source)?,
                    "main",
                    &cache,
                    &beside,
                    PROJECT,
                    TARGET,
                    2,
                )
                .await
            },
        }
    }
}

/// The address of a repository that holds the files of `source`.
fn commit(source: &Path) -> Result<String> {
    for arguments in [&["init", "-q", "-b", "main"][..], &["add", "."], &[
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=fixture@example.org",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "-m",
        "Harbour",
    ]] {
        ensure!(
            std::process::Command::new("git")
                .args(arguments)
                .current_dir(source)
                .status()?
                .success()
        );
    }
    Ok(url::Url::from_directory_path(source)
        .ok()
        .context("an absolute path")?
        .to_string())
}

/// The files with an issue of `kind`.
async fn reported(family: &CollectedFamily, kind: &str) -> Result<Vec<String>> {
    let mut rows = family
        .dataset
        .select(format!(
            "PREFIX ga: <https://ekgf.org/ontology/grapharch#> SELECT \
             DISTINCT ?file WHERE {{ GRAPH ?g {{ ?issue \
             <http://www.w3.org/ns/shacl#sourceConstraintComponent> ga:{kind} \
             ; ga:sourceFile ?file }} }}"
        ))
        .await?;
    let mut files = Vec::new(); // bounded: the issues of two files.
    while let Some(row) = rows.next().await? {
        files.push(row["file"].to_string());
    }
    Ok(files)
}

#[tokio::test]
async fn a_mistake_in_an_ontology_is_an_issue() -> Result<()> {
    for origin in ORIGINS {
        for (mistake, kind) in MISTAKES {
            let family = origin
                .build(DEFINITIONS, &format!("{ONTOLOGY}{mistake}"))
                .await
                .with_context(|| format!("{origin:?}: {mistake}"))?;
            let files = reported(&family, kind).await?;
            ensure!(
                files.len() == 1 && files[0].contains("berth.ttl"),
                "{origin:?}: {mistake}: {files:?}"
            );
            ensure!(
                family.ontology_count == 1 && family.term_count == 1,
                "{origin:?}: {mistake}: the rest of the file is published"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_mistake_in_the_definitions_ends_the_build() -> Result<()> {
    for origin in ORIGINS {
        origin.build(DEFINITIONS, ONTOLOGY).await?;
        for (mistake, _) in MISTAKES {
            let error = origin
                .build(&format!("{DEFINITIONS}{mistake}"), ONTOLOGY)
                .await
                .err()
                .with_context(|| format!("{origin:?}: {mistake}"))?;
            let error = format!("{error:#}");
            ensure!(
                ["invented", "ga:Placement", "ga:Showcase"].into_iter().any(
                    |named| {
                        mistake.contains(named) && error.contains(named)
                    }
                ),
                "{origin:?}: {mistake}: {error}"
            );
            ensure!(
                !error.contains("urn:grapharch:git-file:"),
                "{origin:?}: {mistake}: the file has no name: {error}"
            );
        }
    }
    Ok(())
}
