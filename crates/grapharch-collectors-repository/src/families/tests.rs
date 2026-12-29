//! What a website may name, against a loopback mock of GitHub; no network.
use {
    super::{
        super::forge_api::Visibility,
        Audience,
        FamiliesRoot,
        Groups,
        Listing,
        Menu,
        OwnRepositories,
        Repository,
        RepositoryFamilies,
        Statements,
        cache::ListingCache,
    },
    grapharch_core::{
        Collector,
        collect_all,
        dataset::Dataset,
        namespace::NAMESPACE,
        network::Network,
        repository::forge::ForgeRepository,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::NamedNode,
    std::sync::{
        Arc,
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    tokio::io::{AsyncReadExt, AsyncWriteExt},
};

const FAMILIES: &str = r#"
@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> .
@prefix annotation: <https://ekgf.org/ontology/annotation#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<urn:f:b> a artgov:Family ; rdfs:label "Beta" ; rdfs:comment "Second" .
<urn:f:z> a artgov:Family ; rdfs:label "Zeta" ; annotation:sortKey "01" .
<urn:f:a> a artgov:Family ; rdfs:label "Alpha" .
<urn:f:e> a artgov:Family ; rdfs:label "Empty" .
<urn:m:x> a artgov:Module ; rdfs:label "Extras" ; artgov:inFamily <urn:f:a> .
<urn:m:e> a artgov:Module ; rdfs:label "Nothing" ; artgov:inFamily <urn:f:a> .
"#;

pub(super) fn forge(name: &str) -> ForgeRepository {
    ForgeRepository::from_remote(&format!("https://github.com/{name}"))
        .unwrap()
        .unwrap()
}

pub(super) fn own(publishing: &[&str], listed: &[&str]) -> OwnRepositories {
    OwnRepositories {
        owner:      forge(publishing[0]),
        publishing: publishing.iter().map(|name| forge(name)).collect(),
        listed:     listed.iter().map(|name| forge(name)).collect(),
        root:       FamiliesRoot::of_owner(&forge(publishing[0])).unwrap(),
    }
}

/// A repository of `org` in the family `family`.
pub(super) fn repository(
    name: &str,
    visibility: Visibility,
    family: &str,
) -> Repository {
    Repository {
        name:        name.into(),
        description: Some(format!("About {name}")),
        homepage:    None,
        visibility:  Some(visibility),
        fork:        false,
        archived:    false,
        definitions: (!family.is_empty()).then(|| {
            format!(
                "@prefix artgov: \
                 <https://ekgf.org/ontology/artifact-governance#> . \
                 <https://github.com/org/{name}> artgov:inFamily <{family}> ."
            )
        }),
        families:    None,
        heading:     None,
    }
}

fn settings(visibility: Visibility) -> Repository {
    Repository {
        definitions: None,
        families: Some(FAMILIES.into()),
        ..repository(".github", visibility, "")
    }
}

/// An owner with a repository of each visibility.
fn organization() -> Vec<Repository> {
    vec![
        settings(Visibility::Public),
        repository("open", Visibility::Public, "urn:f:b"),
        repository("inside", Visibility::Internal, "urn:f:b"),
        repository("secret", Visibility::Private, "urn:f:b"),
        repository("hidden", Visibility::Private, "urn:f:z"),
        repository("plain-secret", Visibility::Private, ""),
        Repository {
            visibility: None,
            ..repository("odd", Visibility::Public, "urn:f:b")
        },
    ]
}

fn names(listing: &Listing) -> Vec<&str> {
    listing
        .repositories()
        .iter()
        .map(|repository| repository.name.as_str())
        .collect()
}

async fn menu(repositories: Vec<Repository>, own: &OwnRepositories) -> Menu {
    menu_of(FAMILIES, repositories, own).await
}

/// The menu for the families file `families`.
pub(super) async fn menu_of(
    families: &str,
    repositories: Vec<Repository>,
    own: &OwnRepositories,
) -> Menu {
    let file = Statements::parse(families, "https://example.org/")
        .await
        .unwrap();
    let listing = Listing::new(repositories, Audience::Private, own);
    Menu::new(&listing, &file, &Groups::read(&file), own).await
}

#[test]
fn the_widest_visibility_decides_and_an_unknown_one_is_public() {
    let (public, internal, private) = (
        Some(Visibility::Public),
        Some(Visibility::Internal),
        Some(Visibility::Private),
    );
    for (visibilities, audience) in [
        (vec![], Audience::Public),
        (vec![None], Audience::Public),
        (vec![public], Audience::Public),
        (vec![internal], Audience::Internal),
        (vec![private], Audience::Private),
        (vec![private, public], Audience::Public),
        (vec![private, None], Audience::Public),
        (vec![private, internal], Audience::Internal),
        (vec![private, private], Audience::Private),
    ] {
        assert_eq!(
            Audience::of(visibilities.clone()),
            audience,
            "{visibilities:?}"
        );
    }
}

#[test]
fn a_website_names_what_its_readers_may_know() {
    use Audience as A;
    for (audience, visibility, named, admitted) in [
        (A::Public, Some(Visibility::Public), false, true),
        (A::Public, Some(Visibility::Internal), true, false),
        (A::Public, Some(Visibility::Private), true, false),
        (
            A::Internal,
            Some(Visibility::Internal),
            false,
            true,
        ),
        (
            A::Internal,
            Some(Visibility::Private),
            true,
            false,
        ),
        (
            A::Private,
            Some(Visibility::Internal),
            false,
            true,
        ),
        (
            A::Private,
            Some(Visibility::Private),
            false,
            false,
        ),
        (A::Private, Some(Visibility::Private), true, true),
        (A::Private, None, true, false),
    ] {
        assert_eq!(
            audience.admits(visibility, named),
            admitted,
            "{audience:?} {visibility:?} {named}"
        );
    }
}

#[test]
fn a_listing_holds_only_what_may_be_named() {
    let listed = own(&["org/secret"], &["org/HIDDEN"]);
    let listing = |audience| Listing::new(organization(), audience, &listed);
    assert_eq!(names(&listing(Audience::Public)), [
        ".github", "open"
    ]);
    assert_eq!(names(&listing(Audience::Internal)), [
        ".github", "open", "inside"
    ]);
    // The website's own repository is private and on it already.
    assert_eq!(names(&listing(Audience::Private)), [
        ".github", "open", "inside", "secret", "hidden"
    ]);
    // Without a name, a private repository stays out.
    let unnamed = own(&["org/secret"], &[]);
    assert_eq!(
        names(&Listing::new(
            organization(),
            Audience::Private,
            &unnamed
        )),
        [".github", "open", "inside", "secret"]
    );
    // Another owner's repository of the same name names nothing here.
    let stranger = own(&["org/secret"], &["other/hidden"]);
    assert!(
        !names(&Listing::new(
            organization(),
            Audience::Private,
            &stranger
        ))
        .contains(&"hidden")
    );
    // A kept listing narrows with the audience.
    assert_eq!(
        names(&listing(Audience::Private).within(Audience::Public, &listed)),
        [".github", "open"]
    );
}

#[tokio::test]
async fn families_and_modules_are_in_order_without_empty_ones() {
    let module = Repository {
        definitions: Some(
            "@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> \
             . <https://github.com/Org/Extra/> artgov:inModule <urn:m:x> ."
                .into(),
        ),
        ..repository("extra", Visibility::Public, "")
    };
    let menu = menu(
        vec![
            repository("two", Visibility::Public, "urn:f:b"),
            repository("One", Visibility::Public, "urn:f:b"),
            repository("last", Visibility::Public, "urn:f:z"),
            repository("direct", Visibility::Public, "urn:f:a"),
            module,
            repository("lost", Visibility::Public, "urn:f:unknown"),
            repository("none", Visibility::Public, ""),
            settings(Visibility::Public),
            Repository {
                fork: true,
                ..repository("fork", Visibility::Public, "urn:f:e")
            },
            Repository {
                archived: true,
                ..repository("old", Visibility::Public, "urn:f:e")
            },
        ],
        &own(&["org/one"], &[]),
    )
    .await;
    let mut shown = Vec::new();
    for family in &menu.families {
        shown.push(family.group.label.as_str());
        shown.extend(family.entries.iter().map(|entry| entry.title.as_str()));
        for module in &family.modules {
            shown.push(module.group.label.as_str());
            shown.extend(
                module.entries.iter().map(|entry| entry.title.as_str()),
            );
        }
    }
    assert_eq!(shown, [
        "Zeta", "last", "Alpha", "direct", "Extras", "extra", "Beta", "One",
        "two"
    ]);
    let current: Vec<bool> = menu.families[2]
        .entries
        .iter()
        .map(|entry| entry.current)
        .collect();
    assert_eq!(current, [true, false]);
    assert_eq!(menu.unclassified, ["lost", "none"]);
}

#[tokio::test]
async fn the_name_is_what_the_repository_states_else_the_title_of_its_readme() {
    let repository = |name: &str, project: &str, heading: Option<&str>| {
        Repository {
            definitions: Some(format!(
                "@prefix artgov: \
                 <https://ekgf.org/ontology/artifact-governance#> . @prefix \
                 ga: <https://ekgf.org/ontology/grapharch#> . @prefix dct: \
                 <http://purl.org/dc/terms/> . <https://github.com/org/{name}> \
                 artgov:inFamily <urn:f:b> . {project}"
            )),
            heading: heading.map(str::to_owned),
            ..repository(name, Visibility::Public, "")
        }
    };
    let menu = menu(
        vec![
            repository(
                "a",
                "[] a ga:Project ; dct:title \"Own title\" ; \
                 ga:publicationUrl <https://a.example/> .",
                Some("Of the readme"),
            ),
            repository("b", "", Some("The readme")),
            repository("c", "[] a ga:Project .", None),
            repository(
                "d",
                "[] a ga:Project ; ga:target [ ga:renderer \
                 ga:WebsiteRenderer ; dct:title \"The website\" ] .",
                None,
            ),
            // Two projects: neither stands for the repository.
            repository(
                "e",
                "[] a ga:Project ; dct:title \"One\" . [] a ga:Project ; \
                 dct:title \"Two\" .",
                None,
            ),
        ],
        &own(&["org/x"], &[]),
    )
    .await;
    let entries = &menu.families[0].entries;
    let titles: Vec<&str> =
        entries.iter().map(|entry| entry.title.as_str()).collect();
    assert_eq!(titles, [
        "c",
        "e",
        "Own title",
        "The readme",
        "The website"
    ]);
    assert_eq!(entries[2].url.as_str(), "https://a.example/");
}

#[tokio::test]
async fn a_repository_describes_itself_over_what_github_says() {
    let stated = Repository {
        homepage: Some("https://old.example/".into()),
        definitions: Some(
            r#"@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> .
            @prefix ga: <https://ekgf.org/ontology/grapharch#> .
            @prefix dct: <http://purl.org/dc/terms/> .
            <https://github.com/org/stated> artgov:inFamily <urn:f:b> ;
                dct:description "Own words"@en .
            <urn:p> a ga:Project ; dct:title "Stated Name" ;
                dct:description "Of the project" ;
                ga:publicationUrl "https://new.example/" ."#
                .into(),
        ),
        ..repository("stated", Visibility::Public, "")
    };
    let homepage = Repository {
        homepage: Some("https://home.example/".into()),
        ..repository("homepage", Visibility::Public, "urn:f:b")
    };
    let unusable = Repository {
        homepage: Some("javascript:alert(1)".into()),
        ..repository("unusable", Visibility::Public, "urn:f:b")
    };
    let broken = Repository {
        definitions: Some("not turtle".into()),
        ..repository("broken", Visibility::Public, "")
    };
    let menu = menu(
        vec![stated, homepage, unusable, broken],
        &own(&["org/x"], &[]),
    )
    .await;
    let entries: Vec<(&str, Option<&str>, &str)> = menu.families[0]
        .entries
        .iter()
        .map(|entry| {
            (
                entry.title.as_str(),
                entry.description.as_deref(),
                entry.url.as_str(),
            )
        })
        .collect();
    assert_eq!(entries, [
        (
            "homepage",
            Some("About homepage"),
            "https://home.example/"
        ),
        (
            "Stated Name",
            Some("Own words"),
            "https://new.example/"
        ),
        (
            "unusable",
            Some("About unusable"),
            "https://github.com/org/unusable"
        ),
    ]);
    assert_eq!(menu.unclassified, ["broken"]);
}

/// GitHub's GraphQL API for the owner `org`. It answers everything that the
/// token can read, also what was not asked for.
pub(super) struct GitHub {
    base:                String,
    pub(super) requests: Arc<Mutex<Vec<String>>>,
    down:                Arc<AtomicBool>,
}

impl GitHub {
    pub(super) async fn serve(repositories: Vec<Repository>) -> Self {
        let listener =
            tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!(
            "http://{}/api/v3/",
            listener.local_addr().unwrap()
        );
        let requests = Arc::new(Mutex::new(Vec::new()));
        let down = Arc::new(AtomicBool::new(false));
        let (seen, stopped) = (requests.clone(), down.clone());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let request = Self::request(&mut stream).await;
                seen.lock().unwrap().push(request.clone());
                let (status, body) = if stopped.load(Ordering::SeqCst) {
                    ("502 Bad Gateway", String::new())
                } else {
                    ("200 OK", Self::answer(&request, &repositories))
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: \
                     close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.ok();
            }
        });
        Self { base, requests, down }
    }

    async fn request(stream: &mut tokio::net::TcpStream) -> String {
        let mut bytes = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let read = stream.read(&mut buffer).await.unwrap_or(0);
            bytes.extend_from_slice(&buffer[..read]);
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let complete =
                text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                    let length = head
                        .lines()
                        .filter_map(|line| line.split_once(':'))
                        .find(|(name, _)| {
                            name.eq_ignore_ascii_case("content-length")
                        })
                        .and_then(|(_, value)| value.trim().parse().ok())
                        .unwrap_or(0);
                    body.len() >= length
                });
            if read == 0 || complete {
                return text;
            }
        }
    }

    fn visibility(repository: &Repository) -> &'static str {
        match repository.visibility {
            Some(Visibility::Public) => "PUBLIC",
            Some(Visibility::Internal) => "INTERNAL",
            Some(Visibility::Private) => "PRIVATE",
            None => "UNHEARD_OF",
        }
    }

    /// A repository as a query for its fields answers.
    fn node(repository: &Repository) -> serde_json::Value {
        let blob = |text: &Option<String>| {
            text.as_ref().map(|text| {
                serde_json::json!({ "text": text, "isTruncated": false })
            })
        };
        serde_json::json!({
            "name": repository.name,
            "description": repository.description,
            "homepageUrl": repository.homepage,
            "visibility": Self::visibility(repository),
            "isFork": repository.fork,
            "isArchived": repository.archived,
            "definitions": blob(&repository.definitions),
            "families": blob(&repository.families),
            // A long file: only its start is needed.
            "readme": repository.heading.as_ref().map(|title| {
                serde_json::json!({
                    "text": format!("[![CI](a)](b)\n\n# {title}\n"),
                    "isTruncated": true,
                })
            }),
        })
    }

    fn answer(request: &str, repositories: &[Repository]) -> String {
        let (_, body) = request.split_once("\r\n\r\n").unwrap();
        let body: serde_json::Value = serde_json::from_str(body).unwrap();
        let variables = &body["variables"];
        if let Some(name) = variables["name"].as_str() {
            return repositories
                .iter()
                .find(|repository| {
                    variables["owner"] == "org" && repository.name == name
                })
                .map_or_else(
                    || {
                        r#"{"data":{"repository":null},"errors":[{"type":"NOT_FOUND","message":"no"}]}"#
                            .to_owned()
                    },
                    |repository| {
                        format!(
                            r#"{{"data":{{"repository":{{"visibility":"{}"}}}}}}"#,
                            Self::visibility(repository)
                        )
                    },
                );
        }
        let node = |name: &serde_json::Value| {
            repositories
                .iter()
                .find(|repository| *name == repository.name)
                .map(Self::node)
        };
        if !variables["root"].is_null() {
            return serde_json::json!({"data": {
                "repositoryOwner": { "login": "org" },
                "repository": node(&variables["root"]),
            }})
            .to_string();
        }
        if !variables["r0"].is_null() {
            let found: serde_json::Map<String, serde_json::Value> = variables
                .as_object()
                .unwrap()
                .iter()
                .filter(|(alias, _)| *alias != "owner")
                .map(|(alias, name)| (alias.clone(), node(name).into()))
                .collect();
            let errors: Vec<_> = found
                .values()
                .filter(|node| node.is_null())
                .map(|_| serde_json::json!({"type": "NOT_FOUND"}))
                .collect();
            return serde_json::json!({"data": found, "errors": errors})
                .to_string();
        }
        // Two repositories a page.
        let start: usize = variables["after"]
            .as_str()
            .map_or(0, |after| after.parse().unwrap());
        let nodes: Vec<serde_json::Value> = repositories
            .iter()
            .skip(start)
            .take(2)
            .map(Self::node)
            .collect();
        serde_json::json!({"data": {"repositoryOwner": {"repositories": {
            "pageInfo": {
                "hasNextPage": start + 2 < repositories.len(),
                "endCursor": (start + 2).to_string(),
            },
            "nodes": nodes,
        }}}})
        .to_string()
    }

    fn count(&self) -> usize { self.requests.lock().unwrap().len() }
}

/// One project whose website is built several times.
pub(super) struct Website {
    pub(super) source:   tempfile::TempDir,
    pub(super) checkout: Option<std::path::PathBuf>,
    home:                tempfile::TempDir,
    base:                String,
    token:               bool,
    stated:              String,
}

impl Website {
    pub(super) fn new(github: &GitHub, statements: &str) -> Self {
        Self {
            source:   tempfile::tempdir().unwrap(),
            checkout: None,
            home:     tempfile::tempdir().unwrap(),
            base:     github.base.clone(),
            token:    true,
            stated:   statements.into(),
        }
    }

    /// Everything that a build records, as N-Quads.
    pub(super) async fn built(&self, network: Network) -> String {
        let dataset = Dataset::memory().unwrap().with_network(network);
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 16, 4 << 20).unwrap();
        let project = NamedNode::new("urn:project").unwrap();
        let mut stream = writer
            .begin(
                project.as_str(),
                "urn:definitions",
                "definitions",
                "1",
            )
            .await
            .unwrap();
        for quad in Statements::parse(
            &format!(
                "<urn:project> a <{NAMESPACE}Project> . {}",
                self.stated.replace("ga:", NAMESPACE)
            ),
            "https://example.org/",
        )
        .await
        .unwrap()
        .into_quads()
        {
            stream.write(quad).await.unwrap();
        }
        stream.complete().await.unwrap();
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project.as_str()).await.unwrap(),
        );
        let (base, token) = (self.base.clone(), self.token);
        let home = self.home.path().to_str().unwrap().to_owned();
        let environment = move |name: &str| {
            match name {
                "GITHUB_API_URL" => Some(base.clone()),
                "GITHUB_TOKEN" if token => Some("token".into()),
                "XDG_CACHE_HOME" => Some(home.clone()),
                _ => None,
            }
        };
        if let Some(families) = RepositoryFamilies::find(
            self.source.path(),
            &view,
            &project,
            self.checkout.as_deref(),
            environment,
        )
        .await
        .unwrap()
        {
            collect_all(
                [Arc::new(families) as Arc<dyn Collector>],
                &writer,
                1,
            )
            .await
            .unwrap();
        }
        drop(writer);
        worker.await.unwrap().unwrap();
        let file = self.home.path().join("dataset.nq");
        dataset.export(file.clone()).await.unwrap();
        let text = tokio::fs::read_to_string(&file).await.unwrap();
        tokio::fs::remove_file(&file).await.unwrap();
        text
    }

    /// Everything that the builds kept.
    pub(super) async fn kept(&self) -> String {
        let mut text = String::new();
        let directory = self.home.path().join("grapharch/families");
        let Ok(mut files) = tokio::fs::read_dir(directory).await else {
            return text;
        };
        while let Some(file) = files.next_entry().await.unwrap() {
            text += &tokio::fs::read_to_string(file.path()).await.unwrap();
        }
        text
    }
}

pub(super) fn repository_statement(name: &str) -> String {
    format!("<urn:project> <ga:repository> <https://github.com/org/{name}> .")
}

const EXCLUDED: [&str; 4] = ["inside", "secret", "hidden", "odd"];

#[tokio::test]
async fn a_public_website_never_holds_the_name_of_another_repository() {
    let github = GitHub::serve(organization()).await;
    let website = Website::new(&github, &repository_statement("open"));
    let built = website.built(Network::online()).await;
    let kept = website.kept().await;
    assert!(built.contains("About open"), "{built}");
    assert!(kept.contains("About open"), "{kept}");
    for name in EXCLUDED {
        assert!(!built.contains(name), "{name} is in {built}");
        assert!(!kept.contains(name), "{name} is kept in {kept}");
    }
    // Nor did it ask for them.
    let requests = github.requests.lock().unwrap().join("\n");
    assert!(requests.contains(r#""visibility":"PUBLIC""#));
    assert!(requests.contains("POST /api/graphql "));
}

#[tokio::test]
async fn the_title_of_a_readme_is_in_the_menu_and_the_rest_is_not_kept() {
    let mut repositories = organization();
    for repository in &mut repositories {
        repository.heading = Some(format!("Title of {}", repository.name));
    }
    let github = GitHub::serve(repositories).await;
    let website = Website::new(&github, &repository_statement("open"));
    for network in [Network::online(), Network::offline()] {
        let built = website.built(network).await;
        assert!(built.contains("\"Title of open\""), "{built}");
        assert!(!built.contains("Title of secret"));
    }
    let kept = website.kept().await;
    assert!(
        !kept.contains("[![CI]") && !kept.contains("secret"),
        "{kept}"
    );
}

#[tokio::test]
async fn a_repository_that_github_does_not_know_makes_a_public_website() {
    let github = GitHub::serve(organization()).await;
    let website = Website::new(&github, &repository_statement("unknown"));
    let built = website.built(Network::online()).await;
    assert!(built.contains("About open"));
    for name in EXCLUDED {
        assert!(!built.contains(name), "{name}");
    }
}

#[tokio::test]
async fn a_private_website_holds_the_private_repositories_it_names() {
    let github = GitHub::serve(organization()).await;
    let website = Website::new(
        &github,
        &format!(
            "{} <urn:project> <ga:listedRepository> \
             <https://github.com/org/hidden> .",
            repository_statement("secret")
        ),
    );
    let built = website.built(Network::online()).await;
    let kept = website.kept().await;
    for shown in ["open", "inside", "secret", "hidden"] {
        assert!(
            built.contains(&format!("About {shown}")),
            "{shown}"
        );
    }
    for name in ["plain-secret", "odd"] {
        assert!(!built.contains(name), "{name}");
        assert!(!kept.contains(name), "{name} is kept");
    }
}

#[tokio::test]
async fn a_website_that_became_public_uses_nothing_that_was_kept_before() {
    let mut repositories = organization();
    let private = GitHub::serve(repositories.clone()).await;
    let mut website = Website::new(&private, &repository_statement("secret"));
    assert!(website.built(Network::online()).await.contains("inside"));
    // Without an answer about its own visibility the website is public.
    private.down.store(true, Ordering::SeqCst);
    let built = website.built(Network::online()).await;
    assert!(built.contains("About open"));
    assert!(!built.contains("inside"));
    let offline = website.built(Network::offline()).await;
    assert!(offline.contains("About open"));
    assert!(!offline.contains("inside"));
    // The same project at another address of the API, where it is public.
    repositories[3].visibility = Some(Visibility::Public);
    let public = GitHub::serve(repositories).await;
    website.base = public.base.clone();
    let built = website.built(Network::online()).await;
    assert!(built.contains("About secret"));
    assert!(!built.contains("inside"));
}

#[tokio::test]
async fn an_origin_that_is_public_makes_the_website_public() {
    let github = GitHub::serve(organization()).await;
    let website = Website::new(&github, &repository_statement("secret"));
    let repository = gix::init(website.source.path()).unwrap();
    let config = repository.path().join("config");
    let mut text = tokio::fs::read_to_string(&config).await.unwrap();
    text += "[remote \"origin\"]\n\turl = https://github.com/org/open.git\n";
    tokio::fs::write(&config, text).await.unwrap();
    let built = website.built(Network::online()).await;
    assert!(built.contains("About open"));
    assert!(!built.contains("inside"));
}

#[tokio::test]
async fn a_rebuild_asks_only_who_can_read_the_website() {
    let github = GitHub::serve(organization()).await;
    let website = Website::new(&github, &repository_statement("open"));
    let first = website.built(Network::online()).await;
    let asked = github.count();
    assert_eq!(asked, 5, "one visibility and four pages of two");
    let second = website.built(Network::online()).await;
    assert_eq!(github.count(), asked + 1);
    assert!(first.contains("familyMenu") && second.contains("familyMenu"));
}

#[tokio::test]
async fn without_an_answer_there_is_no_menu_and_no_failure() {
    let github = GitHub::serve(organization()).await;
    let mut website = Website::new(&github, &repository_statement("open"));
    let offline = website.built(Network::offline()).await;
    assert!(!offline.contains("familyMenu"));
    assert!(!offline.contains("repository-families-unavailable"));
    website.token = false;
    let anonymous = website.built(Network::online()).await;
    assert!(!anonymous.contains("familyMenu"));
    assert_eq!(github.count(), 0);
    // A project that states its family expects a menu, so it hears why not.
    let definitions = website.source.path().join(".grapharch");
    tokio::fs::create_dir_all(&definitions).await.unwrap();
    tokio::fs::write(
        definitions.join("grapharch.ttl"),
        repository("open", Visibility::Public, "urn:f:b")
            .definitions
            .unwrap(),
    )
    .await
    .unwrap();
    let anonymous = website.built(Network::online()).await;
    assert!(anonymous.contains("repository-families-unavailable"));
}

#[tokio::test]
async fn an_owner_without_families_changes_nothing() {
    let mut repositories = organization();
    repositories.remove(0);
    let github = GitHub::serve(repositories).await;
    let website = Website::new(&github, &repository_statement("open"));
    let built = website.built(Network::online()).await;
    assert!(!built.contains("familyMenu"));
    assert!(!built.contains("repositories-without-family"));
}

#[tokio::test]
async fn families_in_a_private_repository_stay_off_a_public_website() {
    let mut repositories = organization();
    repositories[0] = settings(Visibility::Private);
    let github = GitHub::serve(repositories).await;
    let website = Website::new(&github, &repository_statement("open"));
    let built = website.built(Network::online()).await;
    assert!(!built.contains("familyMenu"));
    assert!(!built.contains("Beta"));
}

#[tokio::test]
async fn the_definitions_on_this_machine_place_the_own_repository() {
    let mut repositories = organization();
    repositories.push(repository("new", Visibility::Public, ""));
    let github = GitHub::serve(repositories).await;
    let website = Website::new(&github, &repository_statement("new"));
    let before = website.built(Network::online()).await;
    assert!(before.contains("repositories-without-family"));
    let definitions = website.source.path().join(".grapharch");
    tokio::fs::create_dir_all(&definitions).await.unwrap();
    tokio::fs::write(
        definitions.join("grapharch.ttl"),
        repository("new", Visibility::Public, "urn:f:z")
            .definitions
            .unwrap(),
    )
    .await
    .unwrap();
    let after = website.built(Network::online()).await;
    assert!(after.contains("Zeta"));
    assert!(after.contains("currentEntry"));
    assert!(!after.contains("repositories-without-family"));
}

#[test]
fn websites_share_a_kept_listing_only_when_they_name_the_same() {
    let base = url::Url::parse("https://api.github.com/").unwrap();
    let key = |own: OwnRepositories| ListingCache::key(&base, &own);
    let one = key(own(&["org/a"], &[]));
    assert_eq!(one, key(own(&["Org/A"], &[])));
    assert_ne!(one, key(own(&["org/a"], &["org/b"])));
    assert_ne!(one, key(own(&["org/b"], &[])));
}
