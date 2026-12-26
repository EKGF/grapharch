//! The address of a website, from a platform's environment or a loopback
//! mock of the GitHub API; no network.
use {
    super::{GitHubPages, SiteAddressFinder, UnknownSiteAddress},
    crate::forge_api::{client::Client, tests::serve},
    grapharch_core::{network::Network, repository::forge::ForgeRepository},
    std::{collections::HashMap, sync::atomic::Ordering},
};

fn repository(remote: &str) -> ForgeRepository {
    ForgeRepository::from_remote(remote).unwrap().unwrap()
}

/// The address that an offline build finds with `variables` set.
async fn stated(
    variables: &[(&'static str, &'static str)],
) -> Result<String, UnknownSiteAddress> {
    let variables: HashMap<_, _> = variables.iter().copied().collect();
    SiteAddressFinder::with_environment(Network::offline(), move |name| {
        variables.get(name).map(|value| (*value).to_owned())
    })
    .of_repository(&repository("https://github.com/o/r"))
    .await
    .map(|url| url.to_string())
}

#[tokio::test]
async fn a_hosting_platform_states_the_address_without_a_network() {
    for (variables, address) in [
        (
            &[("NETLIFY", "true"), ("URL", "https://docs.example.org")][..],
            "https://docs.example.org/",
        ),
        (
            &[
                ("VERCEL", "1"),
                ("VERCEL_URL", "site-abc123.vercel.app"),
                (
                    "VERCEL_PROJECT_PRODUCTION_URL",
                    "docs.example.org",
                ),
            ],
            "https://docs.example.org/",
        ),
        (
            &[
                ("READTHEDOCS", "True"),
                (
                    "READTHEDOCS_CANONICAL_URL",
                    "https://docs.example.org/en/latest/",
                ),
            ],
            "https://docs.example.org/en/latest/",
        ),
        (
            &[
                ("CI_JOB_NAME", "pages"),
                ("CI_PAGES_URL", "https://group.gitlab.io/project"),
            ],
            "https://group.gitlab.io/project/",
        ),
        (
            &[
                (
                    "GRAPHARCH_SITE_URL",
                    "https://found.example.org/x/",
                ),
                ("NETLIFY", "true"),
                ("URL", "https://docs.example.org"),
            ],
            "https://found.example.org/x/",
        ),
    ] {
        assert_eq!(stated(variables).await.unwrap(), address);
    }
}

#[tokio::test]
async fn an_address_that_is_not_of_this_website_is_not_taken() {
    for variables in [
        // Any program may set URL.
        &[("URL", "https://docs.example.org")][..],
        // Another GitLab job does not deploy to Pages.
        &[
            ("CI_JOB_NAME", "test"),
            ("CI_PAGES_URL", "https://group.gitlab.io/project"),
        ],
        // The address of one deployment, not of the website.
        &[
            ("CF_PAGES", "1"),
            ("CF_PAGES_URL", "https://abc123.site.pages.dev"),
        ],
        // An unset GitHub Actions expression is an empty text.
        &[("GRAPHARCH_SITE_URL", "")],
    ] {
        assert_eq!(
            stated(variables).await,
            Err(UnknownSiteAddress::Offline)
        );
    }
    let invalid = stated(&[("GRAPHARCH_SITE_URL", "docs")]).await;
    assert!(
        invalid
            .unwrap_err()
            .to_string()
            .contains("GRAPHARCH_SITE_URL")
    );
}

/// What a mock GitHub API with `routes` says about the site of `o/r`.
async fn github(
    routes: &[(&'static str, &'static str)],
) -> Result<String, UnknownSiteAddress> {
    let (base, _) = serve(routes.iter().copied().collect()).await;
    SiteAddressFinder::with_environment(Network::online(), move |name| {
        (name == "GITHUB_API_URL").then(|| base.clone())
    })
    .of_repository(&repository("git@github.com:o/r.git"))
    .await
    .map(|url| url.to_string())
}

#[tokio::test]
async fn the_pages_api_gives_the_address_with_its_custom_domain() {
    assert_eq!(
        github(&[(
            "/api/repos/o/r/pages",
            r#"{"html_url":"https://example.org/r","cname":null}"#
        )])
        .await
        .unwrap(),
        "https://example.org/r/"
    );
}

#[tokio::test]
async fn a_repository_without_a_known_pages_site_has_no_address() {
    let repository = || "o/r".to_owned();
    assert_eq!(
        github(&[(
            "/api/repos/o/r",
            r#"{"has_pages":false,"visibility":"public"}"#
        )])
        .await,
        Err(UnknownSiteAddress::NoPages { repository: repository() })
    );
    // The name of a private repository does not tell the address.
    assert_eq!(
        github(&[(
            "/api/repos/o/r",
            r#"{"has_pages":true,"visibility":"private"}"#
        )])
        .await,
        Err(UnknownSiteAddress::PagesNotReadable { repository: repository() })
    );
    // Without a token, a private repository looks absent.
    assert_eq!(
        github(&[]).await,
        Err(UnknownSiteAddress::PagesNotReadable { repository: repository() })
    );
}

#[tokio::test]
async fn an_offline_build_asks_nobody() {
    let (base, count) = serve(HashMap::<&str, &str>::new()).await;
    let found =
        SiteAddressFinder::with_environment(Network::offline(), move |name| {
            (name == "GITHUB_API_URL").then(|| base.clone())
        })
        .of_repository(&repository("https://github.com/o/r"))
        .await;
    assert_eq!(found, Err(UnknownSiteAddress::Offline));
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

#[test]
fn a_public_site_has_an_address_from_its_repository_name() {
    for (remote, address) in [
        (
            "https://github.com/Owner/Repo",
            "https://owner.github.io/Repo/",
        ),
        (
            "https://github.com/Owner/owner.github.io",
            "https://owner.github.io/",
        ),
    ] {
        assert_eq!(
            GitHubPages::default_address(&repository(remote))
                .unwrap()
                .as_str(),
            address
        );
    }
}

/// Answer one request with a redirect to `location`, or without one.
async fn answer(location: Option<&'static str>) -> url::Url {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut buffer = [0; 4096];
        assert!(stream.read(&mut buffer).await.unwrap() > 0);
        let response = match location {
            Some(location) => {
                format!(
                    "HTTP/1.1 301 Moved Permanently\r\nlocation: \
                     {location}\r\ncontent-length: 0\r\nconnection: \
                     close\r\n\r\n"
                )
            },
            // A site that is not deployed yet.
            None => {
                "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: \
                 close\r\n\r\n"
                    .to_owned()
            },
        };
        stream.write_all(response.as_bytes()).await.unwrap();
    });
    url::Url::parse(&format!("http://{address}/r/")).unwrap()
}

#[tokio::test]
async fn a_redirect_gives_the_custom_domain_without_visiting_it() {
    let client = Client::new(&Network::online(), None).unwrap();
    // The custom domain does not exist: following it would fail.
    let moved = client
        .redirect(answer(Some("https://docs.invalid/r/")).await)
        .await
        .unwrap();
    assert_eq!(moved.unwrap().as_str(), "https://docs.invalid/r/");
    assert_eq!(
        client.redirect(answer(None).await).await.unwrap(),
        None
    );
}
