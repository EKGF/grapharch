//! `--offline` makes no network request: the build runs behind a proxy that
//! records and refuses every connection, on a site that uses each kind of
//! remote source.
use {
    anyhow::{Context, Result, ensure},
    std::{
        io::Read,
        net::TcpListener,
        path::{Path, PathBuf},
        process::{Command, Output},
        sync::{Arc, Mutex},
    },
};

/// A proxy that answers nothing. It records what it was asked for.
struct Trap {
    address: String,
    asked:   Arc<Mutex<Vec<String>>>,
}

impl Trap {
    fn set() -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}", listener.local_addr()?);
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut head = [0; 256];
                let read = stream.read(&mut head).unwrap_or(0);
                seen.lock().unwrap().push(
                    String::from_utf8_lossy(&head[..read])
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                );
            }
        });
        Ok(Self { address, asked })
    }

    fn asked(&self) -> Vec<String> { self.asked.lock().unwrap().clone() }

    /// Run GraphArch with every request led into the trap and no answers of
    /// earlier builds.
    fn run(&self, site: &Path, arguments: &[&str]) -> Result<Output> {
        let cache = tempfile::tempdir()?;
        let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
        for variable in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
            command
                .env(variable, &self.address)
                .env(variable.to_lowercase(), &self.address);
        }
        Ok(command
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .env_remove("GITHUB_TOKEN")
            .env("GRAPHARCH_CACHE_DIR", cache.path())
            .env("XDG_CACHE_HOME", cache.path())
            .current_dir(site)
            .args(arguments)
            .output()?)
    }
}

fn git(root: &Path, arguments: &[&str]) -> Result<()> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Harbour Author",
            "-c",
            "user.email=author@example.org",
        ])
        .args(arguments)
        .output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

const PAGE: &str = "---\ntitle: Home\npermalink: /\n---\n# Home\n\n\
                    ![A crane](https://images.example.org/crane.png)\n";

/// A checkout of a GitHub repository whose definitions, in `definitions`,
/// name each kind of remote source.
fn site(definitions: &str) -> Result<(tempfile::TempDir, PathBuf)> {
    let root = tempfile::tempdir()?;
    let site = root.path().join("site");
    std::fs::create_dir(&site)?;
    std::fs::write(site.join("index.md"), PAGE)?;
    std::fs::write(
        site.join(definitions),
        r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <urn:example:> .
ex:project a ga:Project ; dct:title "Harbour" ; dct:creator <https://orcid.org/0000-0002-1825-0097> ;
    ga:scope ex:scope ; ga:target ex:site ;
    ga:collector ex:orcid, ex:github, ex:url, ex:git .
ex:images a ga:RemoteImageSource ; ga:hostPattern "images.example.org" .
ex:scope a ga:Scope . ex:profile a ga:Profile ; ga:remoteImageSource ex:images ; ga:umbrellaSource ex:family .
ex:site a ga:Target ; dct:title "Harbour" ; ga:scope ex:scope ; ga:profile ex:profile ;
    ga:renderer ga:WebsiteRenderer ; ga:destination "site" .
ex:family a ga:UmbrellaSource ; ga:source "https://hub.example.org/family.ttl" .
ex:orcid a ga:CollectorUse ; dct:title "ORCID" ; ga:collectorType ga:OrcidPersonCollector ;
    ga:source "https://pub.orcid.org/v3.0/" ; ga:personPredicate dct:creator .
ex:github a ga:CollectorUse ; dct:title "GitHub" ; ga:collectorType ga:GitHubContributorCollector ;
    ga:source "https://api.github.com/" .
ex:url a ga:CollectorUse ; dct:title "Terms" ; ga:collectorType ga:RdfUrlCollector ;
    ga:source "https://terms.example.org/terms.ttl" ; ga:format "text/turtle" .
ex:git a ga:CollectorUse ; dct:title "Ontology" ; ga:collectorType ga:GitRdfFileCollector ;
    ga:source "https://git.example.org/ontology.git" ; ga:gitRef "main" ; ga:sourcePath "ontology.ttl" .
"#,
    )?;
    git(&site, &["init", "-b", "main"])?;
    git(&site, &["add", "--all"])?;
    git(&site, &["commit", "-m", "site"])?;
    git(&site, &[
        "remote",
        "add",
        "origin",
        "https://github.com/example/harbour.git",
    ])?;
    Ok((root, site))
}

fn graph(output: &Path) -> Result<String> {
    let path = output.join("documentation.nq");
    std::fs::read_to_string(&path)
        .with_context(|| format!("{}", path.display()))
}

/// Run one command offline and then online: the first asks nobody and
/// publishes, the second shows that the trap sees requests.
fn asks_nobody(
    site: &Path,
    arguments: &[&str],
    output: &Path,
    issues: &[&str],
) -> Result<()> {
    let trap = Trap::set()?;
    let mut offline = arguments.to_vec();
    offline.push("--offline");
    let built = trap.run(site, &offline)?;
    let errors = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{errors}");
    assert_eq!(trap.asked(), Vec::<String>::new(), "{errors}");
    let graph = graph(output)?;
    for issue in issues {
        assert!(graph.contains(issue), "no {issue} issue");
    }
    trap.run(site, arguments)?;
    assert!(
        !trap.asked().is_empty(),
        "the trap must see what an online build requests"
    );
    Ok(())
}

const ISSUES: &[&str] = &[
    "person-service-unavailable",
    "remote-rdf-unavailable",
    "remote-image-not-cached",
];

#[test]
fn an_offline_build_of_a_project_asks_nobody() -> Result<()> {
    let (root, site) = site("grapharch.ttl")?;
    let output = root.path().join("output");
    asks_nobody(
        &site,
        &["build", ".", "--output", output.to_str().unwrap()],
        &output,
        ISSUES,
    )
}

#[test]
fn an_offline_publication_asks_nobody() -> Result<()> {
    let (root, site) = site("project.ttl")?;
    let output = root.path().join("output");
    asks_nobody(
        &site,
        &[
            "publication",
            "build-site",
            "--source",
            ".",
            "--definitions",
            "project.ttl",
            "--project",
            "urn:example:project",
            "--target",
            "urn:example:site",
            "--output-root",
            output.to_str().unwrap(),
        ],
        &output,
        ISSUES,
    )
}

/// Without definitions, the forge of the repository is what a build asks.
#[test]
fn an_offline_build_of_plain_sources_asks_nobody() -> Result<()> {
    let root = tempfile::tempdir()?;
    let site = root.path().join("site");
    std::fs::create_dir(&site)?;
    std::fs::write(
        site.join("README.md"),
        "# Harbour\n\nA harbour.\n",
    )?;
    git(&site, &["init", "-b", "main"])?;
    git(&site, &["add", "--all"])?;
    git(&site, &["commit", "-m", "site"])?;
    git(&site, &[
        "remote",
        "add",
        "origin",
        "https://github.com/example/harbour.git",
    ])?;
    let output = root.path().join("output");
    asks_nobody(
        &site,
        &["build", ".", "--output", output.to_str().unwrap()],
        &output,
        &["repository-forge-offline"],
    )
}

/// The versions that the sources declare are listed, and the gallery leaves
/// out the showcase whose repository was never fetched.
#[test]
fn an_offline_publication_leaves_out_only_what_is_missing() -> Result<()> {
    let root = tempfile::tempdir()?;
    let site = root.path().join("site");
    std::fs::create_dir_all(site.join(".showcases/remote"))?;
    std::fs::create_dir_all(site.join(".showcases/local"))?;
    std::fs::write(
        site.join("index.md"),
        "---\ntitle: Home\npermalink: /\ngrapharch:\n  subject: \
         urn:example:home\n---\n# Home\n",
    )?;
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    std::fs::copy(
        examples.join("showcase/project.ttl"),
        site.join(".showcases/local/project.ttl"),
    )?;
    std::fs::write(
        site.join(".showcases/showcases.ttl"),
        r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:example:project> ga:showcase <urn:example:local>, <urn:example:remote> .
<urn:example:local> a ga:Showcase ; ga:slug "local" ; dct:title "Local harbour" ;
    dct:description "Kept." ; ga:order 1 ; ga:showcaseRunner ga:AuthoredShowcaseRunner ;
    ga:source "local/project.ttl" ; ga:previewPath "reader/index.html" .
<urn:example:remote> a ga:Showcase ; ga:slug "remote" ; dct:title "Remote harbour" ;
    dct:description "Left out." ; ga:order 2 ; ga:showcaseRunner ga:RepositoryShowcaseRunner ;
    ga:source "remote/showcase.ttl" .
"#,
    )?;
    std::fs::write(
        site.join(".showcases/remote/showcase.ttl"),
        r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:example:remote> a ga:Showcase ;
    ga:gitRepository "https://git.example.org/harbour.git" ;
    ga:gitCommit "0123456789012345678901234567890123456789" ;
    ga:materializedPath "README.md", "LICENSE" ; ga:licensePath "LICENSE" .
"#,
    )?;
    std::fs::write(
        site.join("project.ttl"),
        r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix doap: <http://usefulinc.com/ns/doap#> .
@prefix dcat: <http://www.w3.org/ns/dcat#> .
@prefix ex: <urn:example:> .
ex:project a ga:Project ; dct:title "Harbour" ; ga:scope ex:scope ; ga:target ex:site ;
    ga:showcasesSource ".showcases" ; ga:collector ex:versions .
ex:scope a ga:Scope . ex:profile a ga:Profile .
ex:site a ga:Target ; dct:title "Harbour" ; ga:scope ex:scope ; ga:profile ex:profile ;
    ga:renderer ga:WebsiteRenderer ; ga:destination "site" .
ex:home ga:showcaseGallery true .
ex:versions a ga:CollectorUse ; dct:title "Versions" ;
    ga:collectorType ga:RepositoryPublicationsCollector ;
    ga:source "https://github.com/example/harbour" ;
    ga:subject ex:inventory ; ga:publicationPath "harbour/spec/" .
ex:inventory dct:hasPart ex:main .
ex:main a doap:Version ; ga:order 1 ; dct:title "Harbour 1.0" ; dct:identifier "main" ;
    doap:branch "main" ; ga:route "/harbour/spec/main/" ; ga:advertised true ;
    dcat:accessURL <https://example.org/harbour/spec/main/> .
ex:listing a ga:DocumentorUse ; ga:project ex:project ;
    ga:documentorType ga:PublicationInventoryDocumentor ; ga:subject ex:inventory ;
    ga:fragment ex:versions-page ; ga:route "versions/" ; ga:sourcePath "versions.md" ;
    ga:navigationOrder 6 ; dct:title "Versions" .
ex:versions-page dct:description "Every published version." .
"#,
    )?;
    let output = root.path().join("output");
    let trap = Trap::set()?;
    let built = trap.run(&site, &[
        "publication",
        "build-site",
        "--source",
        ".",
        "--definitions",
        "project.ttl",
        "--project",
        "urn:example:project",
        "--target",
        "urn:example:site",
        "--output-root",
        output.to_str().unwrap(),
        "--offline",
    ])?;
    let errors = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{errors}");
    assert_eq!(trap.asked(), Vec::<String>::new(), "{errors}");
    let graph = graph(&output)?;
    for issue in [
        "repository-publications-unavailable",
        "showcase-unavailable",
    ] {
        assert!(graph.contains(issue), "no {issue} issue");
    }
    let home = std::fs::read_to_string(output.join("site/index.html"))?;
    assert!(home.contains("showcase-local.html"));
    assert!(!home.contains("showcase-remote.html"));
    let versions =
        std::fs::read_to_string(output.join("site/versions/index.html"))?;
    assert!(versions.contains("Harbour 1.0"));
    Ok(())
}
