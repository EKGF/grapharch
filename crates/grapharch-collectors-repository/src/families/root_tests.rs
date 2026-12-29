//! Families that a root repository describes, which the website's own
//! repository names, against the mock of GitHub and from a local checkout.
use {
    super::{
        super::forge_api::Visibility,
        FamiliesRoot,
        Members,
        Repository,
        Statements,
        tests::{GitHub, Website, forge, repository, repository_statement},
    },
    grapharch_core::network::Network,
    std::path::Path,
};

const PREFIXES: &str = "@prefix artgov: \
                        <https://ekgf.org/ontology/artifact-governance#> . \
                        @prefix ga: <https://ekgf.org/ontology/grapharch#> . \
                        @prefix rdfs: \
                        <http://www.w3.org/2000/01/rdf-schema#> . @prefix \
                        dct: <http://purl.org/dc/terms/> . @prefix o: \
                        <https://github.com/org/> . ";

const FAMILIES: &str = "<urn:f:b> a artgov:Family ; rdfs:label \"Beta\" . \
                        o:root ga:memberRepository o:tool , o:crane , \
                        o:stranger , o:inside , o:gone . o:tool dct:title \
                        \"Tool by root\" ; artgov:inFamily <urn:f:b> . \
                        o:crane dct:title \"Crane by root\" ; \
                        dct:description \"Lifts\" ; ga:publicationUrl \
                        \"https://crane.example/\" ; artgov:inFamily \
                        <urn:f:b> . <https://github.com/org> ga:umbrella \
                        <urn:u:org> . <urn:u:org> a ga:Umbrella ; dct:title \
                        \"Of the owner\" . ";

/// A repository in the family Beta that names `root`.
fn member(name: &str, visibility: Visibility, root: &str) -> Repository {
    Repository {
        definitions: Some(definitions(name, root)),
        ..repository(name, visibility, "")
    }
}

fn definitions(name: &str, root: &str) -> String {
    format!(
        "{PREFIXES} o:{name} artgov:inFamily <urn:f:b> ; \
         ga:familiesRepository o:{root} ."
    )
}

fn root(visibility: Visibility) -> Repository {
    Repository {
        definitions: None,
        families: Some(format!("{PREFIXES}{FAMILIES}")),
        ..repository("root", visibility, "")
    }
}

fn organization() -> Vec<Repository> {
    vec![
        root(Visibility::Public),
        member("tool", Visibility::Public, "root"),
        member("crane", Visibility::Public, "root"),
        member("stranger", Visibility::Public, "other"),
        member("inside", Visibility::Internal, "root"),
        member("unlisted", Visibility::Public, "root"),
    ]
}

async fn write(directory: &Path, name: &str, text: &str) {
    let path = directory.join(".grapharch");
    tokio::fs::create_dir_all(&path).await.unwrap();
    tokio::fs::write(path.join(name), text).await.unwrap();
}

/// The website of `name`, whose own definitions name the root.
async fn website(github: &GitHub, name: &str) -> Website {
    let website = Website::new(github, &repository_statement(name));
    let text = definitions(name, "root");
    write(website.source.path(), "grapharch.ttl", &text).await;
    website
}

/// A checkout of the root with `families`.
async fn checkout(families: &str) -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    let text = format!("{PREFIXES}{families}");
    write(directory.path(), "families.ttl", &text).await;
    directory
}

#[tokio::test]
async fn a_named_root_is_read_without_listing_the_owner() {
    let github = GitHub::serve(organization()).await;
    let website = website(&github, "tool").await;
    let built = website.built(Network::online()).await;
    for shown in ["Beta", "About tool", "Crane by root", "crane.example"] {
        assert!(built.contains(shown), "{shown}: {built}");
    }
    assert!(built.contains("currentEntry"));
    let requests = github.requests.lock().unwrap().join("\n");
    assert!(
        !requests.contains("repositories("),
        "the owner is listed: {requests}"
    );
    assert_eq!(github.requests.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn a_listed_repository_that_names_another_root_is_left_out() {
    let github = GitHub::serve(organization()).await;
    let built = website(&github, "tool")
        .await
        .built(Network::online())
        .await;
    assert!(built.contains("family-members-mismatch"));
    assert!(
        built.contains("do not name it as their root: stranger"),
        "{built}"
    );
    assert!(!built.contains("About stranger"));
    // One that GitHub does not show is counted, and has no name.
    assert!(built.contains("some repositories (1)"), "{built}");
    assert!(!built.contains("gone"), "{built}");
}

#[tokio::test]
async fn a_public_website_never_holds_an_internal_member() {
    let github = GitHub::serve(organization()).await;
    let website = website(&github, "tool").await;
    let built = website.built(Network::online()).await;
    assert!(!built.contains("inside"), "{built}");
    assert!(!website.kept().await.contains("About inside"));
}

#[tokio::test]
async fn a_root_that_readers_may_not_know_gives_no_menu_and_no_name() {
    let mut repositories = organization();
    repositories[0] = root(Visibility::Internal);
    let github = GitHub::serve(repositories).await;
    let website = website(&github, "tool").await;
    let built = website.built(Network::online()).await;
    assert!(built.contains("repository-families-unavailable"));
    for absent in ["familyMenu", "Beta", "org/root", "About root"] {
        assert!(!built.contains(absent), "{absent}: {built}");
    }
    assert!(!website.kept().await.contains("Beta"));
}

#[tokio::test]
async fn a_repository_that_its_root_does_not_list_hears_so() {
    let github = GitHub::serve(organization()).await;
    let built = website(&github, "unlisted")
        .await
        .built(Network::online())
        .await;
    assert!(built.contains("Beta"));
    assert!(!built.contains("currentEntry"));
    assert!(
        built.contains("org/root does not list it"),
        "{built}"
    );
}

#[tokio::test]
async fn a_checkout_of_the_root_gives_the_menu_without_any_request() {
    let github = GitHub::serve(organization()).await;
    let mut website = website(&github, "tool").await;
    let root = checkout(FAMILIES).await;
    website.checkout = Some(root.path().to_owned());
    for network in [Network::offline(), Network::online()] {
        let built = website.built(network).await;
        for shown in [
            "Beta",
            "Tool by root",
            "Crane by root",
            "\"Lifts\"",
            "crane.example",
            "currentEntry",
            "Of the owner",
        ] {
            assert!(built.contains(shown), "{shown}: {built}");
        }
        // The root says nothing of the family of these.
        assert!(built.contains("repositories-without-family"));
        assert!(!built.contains("family-members-mismatch"));
    }
    assert!(github.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unusable_checkout_is_reported_and_ends_nothing() {
    let github = GitHub::serve(organization()).await;
    let mut website = website(&github, "tool").await;
    let other = checkout("o:other ga:memberRepository o:tool .").await;
    let empty = tempfile::tempdir().unwrap();
    for (directory, reason) in [
        (
            other.path(),
            "lists no ga:memberRepository of org/root",
        ),
        (empty.path(), "has no .grapharch/families.ttl"),
    ] {
        website.checkout = Some(directory.to_owned());
        let built = website.built(Network::offline()).await;
        assert!(built.contains("repository-families-unavailable"));
        assert!(built.contains(reason), "{reason}: {built}");
        assert!(!built.contains("familyMenu"));
    }
}

#[tokio::test]
async fn the_root_itself_needs_the_option_when_it_does_not_ask() {
    let github = GitHub::serve(organization()).await;
    let mut website = Website::new(&github, &repository_statement("root"));
    let text = format!(
        "{PREFIXES}{FAMILIES} o:root artgov:inFamily <urn:f:b> ; dct:title \
         \"The root\" ."
    );
    write(website.source.path(), "families.ttl", &text).await;
    // Nobody said that the website may name them all.
    let built = website.built(Network::offline()).await;
    assert!(built.contains("--families-checkout"), "{built}");
    assert!(!built.contains("familyMenu") && !built.contains("crane"));
    // Its own copy is used, and GitHub says what may be named.
    let built = website.built(Network::online()).await;
    assert!(built.contains("The root") && built.contains("Crane by root"));
    assert!(!built.contains("inside"), "{built}");
    website.checkout = Some(website.source.path().to_owned());
    let built = website.built(Network::offline()).await;
    for shown in ["The root", "Crane by root", "currentEntry"] {
        assert!(built.contains(shown), "{shown}: {built}");
    }
}

#[tokio::test]
async fn the_file_of_a_root_that_is_not_public_is_not_kept() {
    let mut repositories = organization();
    repositories[0] = root(Visibility::Internal);
    repositories[1] = member("tool", Visibility::Internal, "root");
    repositories[4] = member("inside", Visibility::Private, "root");
    let github = GitHub::serve(repositories).await;
    let website = website(&github, "tool").await;
    let built = website.built(Network::online()).await;
    assert!(built.contains("Crane by root"), "{built}");
    assert!(!built.contains("inside"), "{built}");
    assert_eq!(website.kept().await, "");
}

#[tokio::test]
async fn an_unreadable_checkout_gives_no_path_of_this_machine() {
    let github = GitHub::serve(organization()).await;
    let mut website = website(&github, "tool").await;
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join(".grapharch/families.ttl");
    tokio::fs::create_dir_all(&file).await.unwrap();
    website.checkout = Some(directory.path().to_owned());
    let built = website.built(Network::offline()).await;
    assert!(built.contains("repository-families-unavailable"));
    let path = directory.path().file_name().unwrap().to_str().unwrap();
    assert!(!built.contains(path), "{built}");
}

#[tokio::test]
async fn the_umbrella_of_the_root_comes_before_that_of_the_owner() {
    let github = GitHub::serve(organization()).await;
    let mut website = website(&github, "tool").await;
    let root = checkout(&format!(
        "{FAMILIES} o:root ga:umbrella <urn:u:root> . <urn:u:root> a \
         ga:Umbrella ; dct:title \"Of the root\" ."
    ))
    .await;
    website.checkout = Some(root.path().to_owned());
    let built = website.built(Network::offline()).await;
    assert!(built.contains("Of the root"), "{built}");
    assert!(!built.contains("Of the owner"));
}

#[tokio::test]
async fn a_root_of_another_owner_is_reported() {
    let github = GitHub::serve(organization()).await;
    for value in [
        "<https://github.com/elsewhere/root>",
        "<urn:root>",
        "o:root , o:other",
    ] {
        let website = Website::new(&github, &repository_statement("tool"));
        let text = format!("{PREFIXES} o:tool ga:familiesRepository {value} .");
        write(website.source.path(), "grapharch.ttl", &text).await;
        let built = website.built(Network::online()).await;
        assert!(
            built.contains("repository-families-unavailable"),
            "{value}"
        );
        assert!(built.contains("ga:familiesRepository"), "{built}");
    }
    assert!(github.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn many_members_take_one_request_for_fifty() {
    let mut names = String::new();
    let mut repositories: Vec<Repository> = (0..120)
        .map(|index| {
            let name = format!("m{index}");
            names += &format!("o:root ga:memberRepository o:{name} . ");
            member(&name, Visibility::Public, "root")
        })
        .collect();
    repositories.push(Repository {
        families: Some(format!("{PREFIXES}{FAMILIES}{names}")),
        ..root(Visibility::Public)
    });
    let github = GitHub::serve(repositories).await;
    let built = website(&github, "m7").await.built(Network::online()).await;
    assert!(built.contains("About m0\"") && built.contains("About m119"));
    // Who can read it, the root, and 125 members.
    assert_eq!(github.requests.lock().unwrap().len(), 5);
}

#[tokio::test]
async fn a_member_list_has_usable_addresses_once() {
    let file = Statements::parse(
        &format!(
            "{PREFIXES} o:root ga:memberRepository o:a , \
             <https://github.com/ORG/A> , <https://github.com/x/b> , <urn:c> \
             . o:else ga:memberRepository o:d ."
        ),
        "https://example.org/",
    )
    .await
    .unwrap();
    let root = FamiliesRoot { repository: forge("org/root"), named: true };
    let members = Members::read(&file, &root).unwrap();
    assert_eq!(members.repositories.len(), 1);
    assert_eq!(members.unusable, 2);
    assert!(members.hold(&forge("Org/a")) && !members.hold(&forge("org/d")));
}
