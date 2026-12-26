//! ORCID and GitHub person collectors against a local mock API; no network.
#[path = "support/family_repository.rs"]
#[allow(dead_code)]
mod family_repository;

use {
    anyhow::Result,
    grapharch::{
        app::ontology_family::{
            FamilySource,
            {self},
        },
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::{
        build_policy::BuildPolicy,
        dataset::Dataset,
        diagnostics::Severity,
        network::{Network, ResponseCache},
    },
    std::{
        collections::BTreeMap,
        path::Path,
        sync::{Arc, Mutex},
    },
    tokio::io::{AsyncReadExt, AsyncWriteExt},
};

type Requests = Arc<Mutex<Vec<String>>>;
type Routes = Arc<Mutex<BTreeMap<String, String>>>;

/// When the rate limit of the mock resets: 2100-01-01T00:00:00Z.
const RESET: i64 = 4_102_444_800;

/// Serve fixed JSON bodies by request target; anything else is a 404. A route
/// that is a prefix ending in `*` answers that the rate limit is used up.
async fn mock(routes: BTreeMap<String, String>) -> Result<(String, Requests)> {
    let (base, requests, _) = changeable(routes).await?;
    Ok((base, requests))
}

/// [`mock`] whose routes a test changes between builds.
async fn changeable(
    routes: BTreeMap<String, String>,
) -> Result<(String, Requests, Routes)> {
    let routes: Routes = Arc::new(Mutex::new(routes));
    let served = routes.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/", listener.local_addr()?);
    let requests: Requests = Arc::default();
    let seen = requests.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                return
            };
            let routes = served.clone();
            let seen = seen.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut byte = [0];
                while !head.ends_with(b"\r\n\r\n") && head.len() < 8192 {
                    if stream.read_exact(&mut byte).await.is_err() {
                        return;
                    }
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head);
                let target = head
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .to_owned();
                seen.lock().unwrap().push(target.clone());
                let limited = routes.lock().unwrap().keys().any(|route| {
                    route
                        .strip_suffix('*')
                        .is_some_and(|prefix| target.starts_with(prefix))
                });
                let known = routes.lock().unwrap().get(&target).cloned();
                let (status, body) = match known {
                    _ if limited => {
                        (
                            format!(
                                "403 Forbidden\r\nX-RateLimit-Remaining: \
                                 0\r\nX-RateLimit-Reset: {RESET}"
                            ),
                            "{}".to_owned(),
                        )
                    },
                    Some(body) => ("200 OK".to_owned(), body),
                    None => ("404 Not Found".to_owned(), "{}".to_owned()),
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: \
                     application/json\r\nContent-Length: {}\r\nConnection: \
                     close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    Ok((base, requests, routes))
}

const ORCID: &str = "0000-0003-2309-5068";

fn definitions(base: &str) -> String {
    let project = include_str!("../examples/ekg-ontologies/project.ttl");
    format!(
        "{project}
@prefix dc: <http://purl.org/dc/elements/1.1/> .
ex:project ga:collector \
         ex:orcid, ex:github .
ex:orcid a ga:CollectorUse ; dct:title \"ORCID people\" \
         ;
    ga:collectorType ga:OrcidPersonCollector ;
    ga:source \"{base}orcid/\" \
         ;
    ga:personPredicate dc:creator, dct:creator, dct:contributor .
ex:github \
         a ga:CollectorUse ; dct:title \"GitHub contributors\" ;
    ga:collectorType \
         ga:GitHubContributorCollector ;
    ga:source \"{base}github/\" .
ex:specification \
         ga:credit ex:editors, ex:contributors .
ex:editors a ga:Credit ; ga:creditRole \
         ga:editor ; ga:creditPredicate dc:creator .
ex:contributors a ga:Credit \
         ; ga:creditRole ga:contributor ;
    ga:creditPredicate <https://schema.org/contributor> \
         .
"
    )
}

fn routes(commit: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            format!("/orcid/{ORCID}/person"),
            format!(
                r#"{{"name":{{"given-names":{{"value":"Jacobus"}},"family-name":{{"value":"Geluk"}},"credit-name":null,"path":"{ORCID}","last-modified-date":{{"value":1478897088336}}}},
                "researcher-urls":{{"researcher-url":[{{"url":{{"value":"https://github.com/JGeluk"}}}}]}},
                "emails":{{"email":[{{"email":"hidden@example.org"}}]}}}}"#
            ),
        ),
        (
            format!(
                "/github/repos/EKGF/ekg-ontologies/commits?sha={commit}&per_page=100&page=1"
            ),
            r#"[{"author":{"login":"JGeluk","type":"User"}},{"author":{"login":"zoe-x","type":"User"}},
               {"author":{"login":"JGeluk","type":"User"}},{"author":{"login":"alice","type":"User"}},
               {"author":{"login":"alice","type":"User"}},{"author":{"login":"alice","type":"User"}},
               {"author":{"login":"dependabot[bot]","type":"Bot"}},{"author":null}]"#
                .into(),
        ),
        (
            "/github/users/alice".into(),
            r#"{"login":"alice","name":"Alice Example","type":"User","email":"alice@example.org"}"#.into(),
        ),
        (
            "/github/users/JGeluk".into(),
            r#"{"login":"JGeluk","name":"Jacobus Geluk","type":"User"}"#.into(),
        ),
        (
            "/github/users/zoe-x".into(),
            r#"{"login":"zoe-x","name":null,"type":"User"}"#.into(),
        ),
    ])
}

/// A Git checkout of the EKGF fixture whose origin is its GitHub repository.
fn checkout(
    root: &Path,
    extra: Option<&str>,
) -> Result<(std::path::PathBuf, String)> {
    let repository = root.join("ekg-ontologies");
    family_repository::copy_tree(
        Path::new("examples/ekg-ontologies/sources"),
        &repository,
    )?;
    if let Some(extra) = extra {
        std::fs::write(repository.join("extra.ttl"), extra)?;
    }
    // One reference uses the https spelling of the http IRIs in the sources.
    std::fs::write(
        repository.join("people.ttl"),
        format!(
            "<https://ekgf.org/ontology/use-case#UseCase> \
             <http://purl.org/dc/terms/creator> <https://orcid.org/{ORCID}> ."
        ),
    )?;
    family_repository::git(&repository, &["init", "-b", "main"])?;
    family_repository::git(&repository, &["add", "--all"])?;
    family_repository::git(&repository, &["commit", "-m", "fixture"])?;
    family_repository::git(&repository, &[
        "remote",
        "add",
        "origin",
        "https://github.com/EKGF/ekg-ontologies.git",
    ])?;
    let commit = family_repository::git(&repository, &["rev-parse", "HEAD"])?;
    Ok((repository, commit))
}

fn people(html: &str, heading: &str) -> Vec<(String, Option<String>)> {
    let doc = scraper::Html::parse_document(html);
    let terms = scraper::Selector::parse("header dt").unwrap();
    let link = scraper::Selector::parse("a").unwrap();
    let Some(term) = doc
        .select(&terms)
        .find(|term| term.text().collect::<String>() == heading)
    else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for node in term.next_siblings() {
        let Some(element) = scraper::ElementRef::wrap(node) else {
            continue
        };
        match element.value().name() {
            "dt" => break,
            "dd" => {
                names.push((
                    element.text().collect::<String>().trim().to_owned(),
                    element.select(&link).next().and_then(|a| {
                        a.value().attr("href").map(str::to_owned)
                    }),
                ))
            },
            _ => {},
        }
    }
    names
}

#[tokio::test]
async fn orcid_editors_and_github_contributors_render_from_a_restored_kg()
-> Result<()> {
    let root = tempfile::tempdir()?;
    let (repository, commit) = checkout(root.path(), None)?;
    let (base, requests) = mock(routes(&commit)).await?;
    let project = root.path().join("project.ttl");
    std::fs::write(&project, definitions(&base))?;
    let kept = tempfile::tempdir()?;
    let built = ontology_family::collect_from(
        Dataset::memory()?.with_network(
            Network::online().recording(ResponseCache::at(kept.path())),
        ),
        FamilySource::LocalRepository(&repository),
        &project,
        "urn:ekgf-family:project",
        "urn:ekgf-family:specification",
        4,
    )
    .await?;
    let requests = requests.lock().unwrap().clone();
    assert_eq!(
        requests
            .iter()
            .filter(|target| target.starts_with("/orcid/"))
            .collect::<Vec<_>>(),
        [&format!("/orcid/{ORCID}/person")],
        "http and https spellings are one person, fetched once"
    );
    let archive = root.path().join("documentation.nq");
    built.dataset.export(archive.clone()).await?;
    let mut emails = built
        .dataset
        .select(
            "SELECT ?s WHERE { GRAPH ?g { ?s ?p ?o FILTER(CONTAINS(STR(?o), \
             \"hidden@\") || CONTAINS(STR(?o), \"alice@\")) } } LIMIT 1"
                .into(),
        )
        .await?;
    assert!(
        emails.next().await?.is_none(),
        "no API-supplied email is retained"
    );
    std::fs::remove_dir_all(&repository)?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("expected family publication")
    };
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    assert_eq!(people(&html, "Editor:"), [(
        "Jacobus Geluk".to_owned(),
        Some(format!("https://orcid.org/{ORCID}"))
    )]);
    // JGeluk is linked from the ORCID record, so the person is listed once.
    assert_eq!(people(&html, "Contributors:"), [
        (
            "Alice Example".to_owned(),
            Some("https://github.com/alice".to_owned())
        ),
        (
            "zoe-x".to_owned(),
            Some("https://github.com/zoe-x".to_owned())
        ),
    ]);
    let typst = std::fs::read_to_string(publication.typst_source())?;
    for text in ["Jacobus Geluk", "Alice Example", "https://orcid.org/"] {
        assert!(typst.contains(text), "PDF source misses {text}");
    }
    Ok(())
}

#[tokio::test]
async fn invalid_orcid_checksums_fail_with_a_kg_diagnostic() -> Result<()> {
    let root = tempfile::tempdir()?;
    let (repository, commit) = checkout(
        root.path(),
        Some(
            "<https://ekgf.org/ontology/use-case#UseCase> \
             <http://purl.org/dc/elements/1.1/creator> \
             <http://orcid.org/0000-0003-2309-5069> .",
        ),
    )?;
    let (base, requests) = mock(routes(&commit)).await?;
    let project = root.path().join("project.ttl");
    std::fs::write(&project, definitions(&base))?;
    let kept = tempfile::tempdir()?;
    let dataset = Dataset::memory()?.with_network(
        Network::online().recording(ResponseCache::at(kept.path())),
    );
    let error = match ontology_family::collect_from(
        dataset.clone(),
        FamilySource::LocalRepository(&repository),
        &project,
        "urn:ekgf-family:project",
        "urn:ekgf-family:specification",
        4,
    )
    .await
    {
        Ok(_) => panic!("an invalid ORCID iD must fail the build"),
        Err(error) => format!("{error:#}"),
    };
    assert!(error.contains("checksum"), "{error}");
    let mut rows = dataset
        .select(
            "PREFIX ga:<https://ekgf.org/ontology/grapharch#> SELECT ?m WHERE \
             { GRAPH ?g { ?d <http://www.w3.org/ns/shacl#sourceConstraintComponent> ga:CollectionFailed \
             ; ?p ?m FILTER(isLiteral(?m) && CONTAINS(STR(?m), \"checksum\")) \
             } } LIMIT 1"
                .into(),
        )
        .await?;
    assert!(
        rows.next().await?.is_some(),
        "diagnostic is recorded in the KG"
    );
    assert!(
        !requests
            .lock()
            .unwrap()
            .iter()
            .any(|target| target.contains("5069")),
        "an invalid iD is never requested"
    );
    Ok(())
}

/// What one build shows of its people, and says about their services.
#[derive(Debug, PartialEq, Eq)]
struct Credits {
    editors:      Vec<(String, Option<String>)>,
    contributors: Vec<(String, Option<String>)>,
    issues:       Vec<String>,
    strict_fails: bool,
}

/// Build and publish the family with the answers of earlier builds in
/// `kept`.
async fn credits(
    root: &Path,
    base: &str,
    network: Network,
    kept: &Path,
) -> Result<Credits> {
    let project = root.join("project.ttl");
    std::fs::write(&project, definitions(base))?;
    let built = ontology_family::collect_from(
        Dataset::memory()?
            .with_network(network.recording(ResponseCache::at(kept))),
        FamilySource::LocalRepository(&root.join("ekg-ontologies")),
        &project,
        "urn:ekgf-family:project",
        "urn:ekgf-family:specification",
        4,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) =
        Publisher::new(built.dataset.clone())
            .with_edition(grapharch_core::pdf_name::Edition::Default)
            .with_policy(BuildPolicy::from_flags(
                Some(Severity::Error),
                false,
            ))
            .render(&built.plan, output.path())
            .await?
    else {
        panic!("expected family publication")
    };
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    let issues = publication
        .manifest
        .diagnostics
        .iter()
        .filter(|issue| issue.code == "person-service-unavailable")
        .map(|issue| {
            format!(
                "{} {}",
                issue.message,
                issue.suggestion.as_deref().unwrap_or_default()
            )
        })
        .collect();
    Ok(Credits {
        editors: people(&html, "Editor:")
            .into_iter()
            .chain(people(&html, "Editors:"))
            .collect(),
        contributors: people(&html, "Contributors:")
            .into_iter()
            .chain(people(&html, "Contributor:"))
            .collect(),
        issues,
        strict_fails: publication.conclude(Default::default()).is_err(),
    })
}

fn linked(name: &str, url: &str) -> (String, Option<String>) {
    (name.to_owned(), Some(url.to_owned()))
}

/// GitHub's limit is used up: the contributors come from the Git history,
/// one issue gives the reason, and GitHub is asked once.
#[tokio::test]
async fn a_used_up_rate_limit_shows_the_people_the_repository_names()
-> Result<()> {
    let root = tempfile::tempdir()?;
    let (repository, _) = checkout(root.path(), None)?;
    family_repository::git(&repository, &[
        "commit",
        "--allow-empty",
        "--author",
        "Zoe Example <7+zoe-x@users.noreply.github.com>",
        "-m",
        "another author",
    ])?;
    let commit = family_repository::git(&repository, &["rev-parse", "HEAD"])?;
    let mut answers = routes(&commit);
    answers.retain(|route, _| route.starts_with("/orcid/"));
    answers.insert("/github/*".into(), String::new());
    let (base, requests) = mock(answers).await?;
    let kept = tempfile::tempdir()?;
    let shown =
        credits(root.path(), &base, Network::online(), kept.path()).await?;
    assert_eq!(shown.editors, [linked(
        "Jacobus Geluk",
        &format!("https://orcid.org/{ORCID}")
    )]);
    assert_eq!(
        shown
            .contributors
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["Zoe Example", "Family fixture"]
    );
    assert_eq!(
        shown.contributors[0].1.as_deref(),
        Some("https://github.com/zoe-x")
    );
    let [issue] = shown.issues.as_slice() else {
        panic!("one issue, not {:?}", shown.issues)
    };
    for text in ["rate limit", "2100-01-01T00:00:00", "GITHUB_TOKEN"] {
        assert!(issue.contains(text), "{issue} misses {text}");
    }
    assert!(!issue.contains("fixture@example.org"));
    assert!(shown.strict_fails, "--strict fails on the issue");
    assert_eq!(
        requests
            .lock()
            .unwrap()
            .iter()
            .filter(|target| target.starts_with("/github/"))
            .count(),
        1,
        "no request follows the first refusal"
    );
    Ok(())
}

/// The limit runs out between the history and the profiles: the accounts are
/// known, and the ones the repository names keep their names.
#[tokio::test]
async fn a_rate_limit_reached_later_keeps_the_accounts() -> Result<()> {
    let root = tempfile::tempdir()?;
    let (_, commit) = checkout(root.path(), None)?;
    let mut answers = routes(&commit);
    answers.insert("/github/users/*".into(), String::new());
    let (base, requests) = mock(answers).await?;
    let kept = tempfile::tempdir()?;
    let shown =
        credits(root.path(), &base, Network::online(), kept.path()).await?;
    assert_eq!(shown.contributors, [
        linked("alice", "https://github.com/alice"),
        linked("zoe-x", "https://github.com/zoe-x"),
    ]);
    assert_eq!(shown.issues.len(), 1, "{:?}", shown.issues);
    assert_eq!(
        requests
            .lock()
            .unwrap()
            .iter()
            .filter(|target| target.starts_with("/github/users/"))
            .count(),
        1
    );
    Ok(())
}

/// Services that know nobody do not end the build either.
#[tokio::test]
async fn failed_person_requests_are_reported_per_service() -> Result<()> {
    let root = tempfile::tempdir()?;
    checkout(root.path(), None)?;
    let (base, _) = mock(BTreeMap::new()).await?;
    let kept = tempfile::tempdir()?;
    let shown =
        credits(root.path(), &base, Network::online(), kept.path()).await?;
    // The sources also credit the name, which nothing connects to the iD.
    assert_eq!(shown.editors, [
        linked(
            &format!("ORCID {ORCID}"),
            &format!("https://orcid.org/{ORCID}")
        ),
        ("Jacobus Geluk".to_owned(), None),
    ]);
    assert_eq!(shown.contributors.len(), 1);
    assert_eq!(shown.contributors[0].0, "Family fixture");
    assert_eq!(shown.issues.len(), 2, "{:?}", shown.issues);
    assert!(shown.issues.iter().all(|issue| issue.contains("404")));
    Ok(())
}

/// The name that the sources give a person is used without ORCID.
#[tokio::test]
async fn the_sources_name_a_person_that_orcid_does_not() -> Result<()> {
    let root = tempfile::tempdir()?;
    checkout(
        root.path(),
        Some(&format!(
            "<http://orcid.org/{ORCID}> <http://xmlns.com/foaf/0.1/name> \
             \"Jacobus Geluk\" ."
        )),
    )?;
    let (base, _) = mock(BTreeMap::new()).await?;
    let kept = tempfile::tempdir()?;
    let shown =
        credits(root.path(), &base, Network::online(), kept.path()).await?;
    assert_eq!(shown.editors, [linked(
        "Jacobus Geluk",
        &format!("https://orcid.org/{ORCID}")
    )]);
    Ok(())
}

/// Later builds use the answers of an earlier one: with an issue when the
/// service refuses, and without one when the build is offline.
#[tokio::test]
async fn answers_of_an_earlier_build_are_used() -> Result<()> {
    let root = tempfile::tempdir()?;
    let (_, commit) = checkout(root.path(), None)?;
    let (base, requests, answers) = changeable(routes(&commit)).await?;
    let kept = tempfile::tempdir()?;
    let first =
        credits(root.path(), &base, Network::online(), kept.path()).await?;
    assert_eq!(first.issues, Vec::<String>::new());
    assert_eq!(first.contributors[0].0, "Alice Example");

    *answers.lock().unwrap() = BTreeMap::from([("/*".into(), String::new())]);
    let refused =
        credits(root.path(), &base, Network::online(), kept.path()).await?;
    assert_eq!(refused.editors, first.editors);
    assert_eq!(refused.contributors, first.contributors);
    assert!(
        !refused.issues.is_empty(),
        "the refusal is reported"
    );

    requests.lock().unwrap().clear();
    let offline = credits(
        root.path(),
        &base,
        Network::offline(),
        kept.path(),
    )
    .await?;
    assert_eq!(offline, first);
    let empty = tempfile::tempdir()?;
    let missing = credits(
        root.path(),
        &base,
        Network::offline(),
        empty.path(),
    )
    .await?;
    assert_eq!(missing.contributors[0].0, "Family fixture");
    assert_eq!(missing.issues.len(), 2, "{:?}", missing.issues);
    assert!(
        missing
            .issues
            .iter()
            .all(|issue| issue.contains("--offline"))
    );
    assert!(
        requests.lock().unwrap().is_empty(),
        "an offline build asks nobody"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "contacts pub.orcid.org"]
async fn live_orcid_public_api_returns_the_ekgf_creator() -> Result<()> {
    let body = reqwest::Client::new()
        .get(format!(
            "https://pub.orcid.org/v3.0/{ORCID}/person"
        ))
        .header("Accept", "application/json")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(body.contains("\"family-name\""));
    Ok(())
}
