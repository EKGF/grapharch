//! The menu of repository families, built by the program itself against a
//! mock of GitHub. The mock answers everything that a token can read, so the
//! program must leave out what a website may not name.
use {
    anyhow::{Context, Result, ensure},
    std::path::{Path, PathBuf},
    tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
        process::Command,
    },
};

const ARTGOV: &str = "@prefix artgov: \
                      <https://ekgf.org/ontology/artifact-governance#> . \
                      @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> . ";

/// A repository in the owner's listing: its visibility, name, description and
/// family.
struct Listed(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

const REPOSITORIES: [Listed; 6] = [
    Listed("PUBLIC", "tool", "The harbour tool", "tools"),
    Listed("PUBLIC", "crane", "Lifts & lowers", "tools"),
    Listed("PUBLIC", "guide", "The harbour guide", "books"),
    Listed(
        "INTERNAL",
        "ledger-inside",
        "Internal ledger",
        "tools",
    ),
    Listed(
        "PRIVATE",
        "vault-hidden",
        "Private vault",
        "tools",
    ),
    Listed("PRIVATE", "safe-hidden", "Private safe", "books"),
];

fn node(
    visibility: &str,
    name: &str,
    description: &str,
    files: [Option<String>; 2],
) -> serde_json::Value {
    let [definitions, families] = files.map(|text| {
        text.map(
            |text| serde_json::json!({ "text": text, "isTruncated": false }),
        )
    });
    serde_json::json!({
        "name": name, "description": description, "homepageUrl": null,
        "visibility": visibility, "isFork": false, "isArchived": false,
        "definitions": definitions, "families": families,
    })
}

/// The owner `example` on the mock of GitHub.
#[derive(Clone, Copy)]
pub(super) struct Owner {
    /// The visibility of the repository `tool`.
    pub(super) own:      &'static str,
    /// More statements of the families file, or `None` without that file.
    pub(super) families: Option<&'static str>,
    pub(super) name:     Option<&'static str>,
    pub(super) website:  Option<&'static str>,
}

impl Owner {
    /// A public repository of an owner whose families file says `families`
    /// too.
    pub(super) fn stating(families: &'static str) -> Self {
        Self {
            own:      "PUBLIC",
            families: Some(families),
            name:     Some("Harbour & Co"),
            website:  Some("https://harbour.example"),
        }
    }
}

/// The answer to one request of `body`.
fn answer(body: &str, owner: &Owner) -> Result<String> {
    let Owner { own, families, name: called, website } = *owner;
    let request: serde_json::Value = serde_json::from_str(body)?;
    if request["variables"]["name"].is_string() {
        return Ok(serde_json::json!({
            "data": { "repository": { "visibility": own } }
        })
        .to_string());
    }
    let described = families.map(|more| {
        format!(
            "{ARTGOV} <urn:tools> a artgov:Family ; rdfs:label \"Tools\" . \
             <urn:books> a artgov:Family ; rdfs:label \"Books\" ; \
             rdfs:comment \"To read\" . {more}"
        )
    });
    let mut nodes = vec![node("PUBLIC", ".github", "", [None, described])];
    for Listed(visibility, name, description, family) in REPOSITORIES {
        let visibility = if name == "tool" { own } else { visibility };
        nodes.push(node(visibility, name, description, [
            Some(format!(
                "{ARTGOV} <https://github.com/example/{name}> artgov:inFamily \
                 <urn:{family}> ."
            )),
            None,
        ]));
    }
    Ok(serde_json::json!({"data": {"repositoryOwner": {
        "login": "Example", "name": called, "websiteUrl": website,
        "repositories": {
        "pageInfo": { "hasNextPage": false, "endCursor": null },
        "nodes": nodes,
    }}}})
    .to_string())
}

/// One request with its body.
async fn request(socket: &mut TcpStream) -> Result<String> {
    let mut bytes = Vec::new(); // bounded: the requests of this test.
    loop {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length: usize = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .map_or(Ok(0), |(_, length)| length.trim().parse())?;
            if body.len() >= length {
                return Ok(text);
            }
        }
        ensure!(
            socket.read_buf(&mut bytes).await? > 0,
            "truncated request"
        );
    }
}

/// Serve the API; other requests than GraphQL are not found.
async fn serve(owner: Owner) -> Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/", listener.local_addr()?);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let Ok(request) = request(&mut socket).await else {
                continue;
            };
            let (status, body) = match request.split_once("\r\n\r\n") {
                Some((head, body)) if head.starts_with("POST /graphql ") => {
                    ("200 OK", answer(body, &owner).unwrap())
                },
                _ => ("404 Not Found", "{}".to_owned()),
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: \
                 close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.ok();
        }
    });
    Ok(base)
}

pub(super) struct Built {
    root:  tempfile::TempDir,
    pages: PathBuf,
}

impl Built {
    /// Build a website of the repository `example/tool` with `profile`.
    async fn new(
        own: &'static str,
        families: Option<&'static str>,
        project: &str,
        profile: &str,
    ) -> Result<Self> {
        let owner = Owner { own, families, ..Owner::stating("") };
        Self::of(owner, project, profile, &[]).await
    }

    /// Build it for `owner` with more `arguments`.
    pub(super) async fn of(
        owner: Owner,
        project: &str,
        profile: &str,
        arguments: &[&str],
    ) -> Result<Self> {
        let api = serve(owner).await?;
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        tokio::fs::create_dir_all(source.join("guide")).await?;
        tokio::fs::write(
            source.join("index.md"),
            "---\ntitle: Home\npermalink: /\n---\n# Tool\n\nHome.\n",
        )
        .await?;
        tokio::fs::write(source.join("guide/start.md"), "# Start\n\nGo.\n")
            .await?;
        tokio::fs::write(
            source.join("grapharch.ttl"),
            format!(
                "@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: \
                 <http://purl.org/dc/terms/> .
<urn:project> a ga:Project ; dct:title \
                 \"Tool\" ; ga:scope <urn:scope> ;
    ga:target <urn:target> ; \
                 ga:repository <https://github.com/example/tool> {project} .
<urn:scope> a ga:Scope .
<urn:target> a ga:Target ; ga:scope <urn:scope> ; ga:profile <urn:profile> ;
    ga:renderer ga:WebsiteRenderer ; ga:destination \"site\" .
<urn:profile> a ga:Profile {profile} .
"
            ),
        )
        .await?;
        let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .arg("build")
            .arg(&source)
            .arg("--output")
            .arg(root.path().join("output"))
            .args(arguments)
            .env("GITHUB_API_URL", api)
            .env("GITHUB_TOKEN", "token")
            .env("XDG_CACHE_HOME", root.path().join("cache"))
            .env("GRAPHARCH_CACHE_DIR", root.path().join("cache"))
            .output()
            .await?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let pages = files(root.path().join("output"))
            .await?
            .into_iter()
            .find(|file| {
                file.ends_with("index.html") &&
                    file.with_file_name("style.css").is_file()
            })
            .and_then(|file| file.parent().map(Path::to_owned))
            .context("no website")?;
        Ok(Self { root, pages })
    }

    pub(super) async fn page(&self, route: &str) -> Result<scraper::Html> {
        Ok(scraper::Html::parse_document(
            &tokio::fs::read_to_string(self.pages.join(route)).await?,
        ))
    }

    /// The files that the build published or kept and that contain `text`.
    pub(super) async fn holding(&self, text: &str) -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for part in ["output", "cache"] {
            for file in files(self.root.path().join(part)).await? {
                let bytes = tokio::fs::read(&file).await?;
                if String::from_utf8_lossy(&bytes).contains(text) {
                    found.push(file);
                }
            }
        }
        Ok(found)
    }
}

async fn files(directory: PathBuf) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut directories = vec![directory];
    while let Some(directory) = directories.pop() {
        let mut entries = tokio::fs::read_dir(&directory).await?;
        while let Some(entry) = entries.next_entry().await? {
            if entry.file_type().await?.is_dir() {
                directories.push(entry.path());
            } else {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    Ok(found)
}

pub(super) fn texts(document: &scraper::Html, selector: &str) -> Vec<String> {
    document
        .select(&scraper::Selector::parse(selector).unwrap())
        .map(|element| element.text().collect::<String>().trim().to_owned())
        .collect()
}

const THEMES: [&str; 6] = [
    "",
    "; ga:theme ga:RepositoryTheme",
    "; ga:theme ga:ReaderTheme",
    "; ga:theme ga:EkgfProjectTheme",
    "; ga:theme ga:EkgfDocumentationTheme",
    "; ga:theme ga:EkgfSiteTheme",
];

#[tokio::test]
async fn every_theme_has_the_menu_in_the_top_row_or_beside_the_title()
-> Result<()> {
    for theme in THEMES {
        let built = Built::new("PUBLIC", Some(""), "", theme).await?;
        for route in ["index.html", "guide/start/index.html"] {
            let page = built.page(route).await?;
            assert_eq!(
                texts(
                    &page,
                    "header .family-brand .family-menu li summary"
                ),
                ["Books", "Tools"],
                "{theme} {route}"
            );
            assert_eq!(
                texts(&page, ".family-menu .family-repository-title"),
                ["guide", "crane", "tool"],
                "{theme} {route}"
            );
            // With a row above the header the menu belongs to the name in
            // it, and the website's own title has none.
            let row = !["Documentation", "Site"]
                .iter()
                .any(|skin| theme.contains(skin));
            assert_eq!(
                texts(
                    &page,
                    ".umbrella-bar :is(.brand-identity, .umbrella-name) + \
                     .family-menu > summary"
                )
                .len(),
                usize::from(row),
                "{theme} {route}"
            );
            assert_eq!(
                texts(&page, ".family-menu > summary").len(),
                1,
                "{theme} {route}"
            );
            // The website's own repository is marked, and its family open.
            assert_eq!(
                texts(
                    &page,
                    ".family-menu details[open] a[aria-current=true] \
                     .family-repository-title"
                ),
                ["tool"]
            );
            for own in [
                ".family-menu li > details[open] > summary",
                ".family-menu summary[aria-current=true]",
            ] {
                assert_eq!(texts(&page, own), ["Tools"]);
            }
            assert_eq!(
                texts(
                    &page,
                    ".family-menu .family-repository-description"
                )[1],
                "Lifts & lowers"
            );
            let link = page
                .select(
                    &scraper::Selector::parse(".family-repositories a")
                        .unwrap(),
                )
                .next()
                .and_then(|link| link.value().attr("href"));
            assert_eq!(link, Some("https://github.com/example/guide"));
        }
    }
    Ok(())
}

#[tokio::test]
async fn nothing_that_a_public_website_publishes_names_a_hidden_repository()
-> Result<()> {
    // Naming a repository does not help: the website is public.
    let built = Built::new("PUBLIC", Some(""), "", "").await?;
    assert!(!built.holding("Lifts & lowers").await?.is_empty());
    for name in ["ledger-inside", "vault-hidden", "safe-hidden"] {
        assert_eq!(
            built.holding(name).await?,
            Vec::<PathBuf>::new(),
            "{name}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_private_website_shows_the_private_repository_it_names() -> Result<()>
{
    let built = Built::new(
        "PRIVATE",
        Some(""),
        "; ga:listedRepository <https://github.com/example/vault-hidden>",
        "",
    )
    .await?;
    assert_eq!(
        texts(
            &built.page("index.html").await?,
            ".family-menu .family-repository-title"
        ),
        ["guide", "crane", "ledger-inside", "tool", "vault-hidden"]
    );
    assert_eq!(
        built.holding("safe-hidden").await?,
        Vec::<PathBuf>::new()
    );
    Ok(())
}

#[tokio::test]
async fn an_owner_without_families_leaves_the_header_as_it_is() -> Result<()> {
    for theme in THEMES {
        let built = Built::new("PUBLIC", None, "", theme).await?;
        let page = built.page("index.html").await?;
        for absent in [".family-menu", ".family-brand"] {
            assert!(
                texts(&page, absent).is_empty(),
                "{theme}: {absent}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn several_authorities_have_a_heading_each() -> Result<()> {
    let built = Built::new(
        "PUBLIC",
        Some(
            "<urn:tools> artgov:governedBy <urn:harbour-board> . <urn:books> \
             artgov:governedBy <urn:library-without-name> . \
             <urn:harbour-board> rdfs:label \"Harbour <Board>\" .",
        ),
        "",
        "",
    )
    .await?;
    let page = built.page("index.html").await?;
    assert_eq!(texts(&page, ".family-menu .family-authority"), [
        "Harbour <Board>",
        "Unnamed authority"
    ]);
    // The own authority is first, although its family sorts last.
    assert_eq!(
        texts(
            &page,
            ".family-menu .family-authority + ul > li summary"
        ),
        ["Tools", "Books"]
    );
    assert_eq!(
        texts(&page, ".family-menu details[open] > summary"),
        ["Tools"]
    );
    assert!(!built.holding("urn:library-without-name").await?.is_empty());
    let issues =
        tokio::fs::read_to_string(built.pages.join("quality-issues.html"))
            .await?;
    assert!(
        issues.contains("urn:library-without-name"),
        "{issues}"
    );
    Ok(())
}

#[tokio::test]
async fn one_authority_has_no_heading() -> Result<()> {
    let built = Built::new(
        "PUBLIC",
        Some(
            "<urn:tools> artgov:governedBy <urn:harbour-board> . <urn:books> \
             artgov:governedBy <urn:harbour-board> . <urn:harbour-board> \
             rdfs:label \"Harbour Board\" .",
        ),
        "",
        "",
    )
    .await?;
    let page = built.page("index.html").await?;
    assert!(texts(&page, ".family-authority").is_empty());
    assert_eq!(
        texts(
            &page,
            ".family-menu .family-menu-panel > ul > li summary"
        ),
        ["Books", "Tools"]
    );
    Ok(())
}
