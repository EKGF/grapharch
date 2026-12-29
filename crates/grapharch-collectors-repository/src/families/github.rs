//! The repositories of one owner, from GitHub's GraphQL API: one request for a
//! page of them returns their files too.
use {
    super::{
        super::forge_api::{Visibility, client::Client},
        Audience,
        Listing,
        OwnRepositories,
        Profile,
        Repository,
        readme_title::ReadmeTitle,
    },
    anyhow::{Context, Result, bail, ensure},
    serde::{Deserialize, Serialize, de::DeserializeOwned},
    std::collections::BTreeMap,
};

const PER_PAGE: usize = 50;
const MAX_PAGES: usize = 20;
/// Largest accepted page: every repository can hold three files.
const MAX_PAGE_BYTES: usize = 16 * 1024 * 1024;

const VISIBILITY: &str = "query($owner:String!,$name:String!\
                          ){repository(owner:$owner,name:$name){visibility}}";

/// `$visibility` keeps repositories that a public website may not name out of
/// the answer; [`Listing`] leaves the others out.
const REPOSITORIES: &str =
    "query($owner:String!,$after:String,$first:Int!,$visibility:\
     RepositoryVisibility){repositoryOwner(login:$owner){login ... on \
     Organization{name websiteUrl} ... on User{name websiteUrl} \
     repositories(first:$first,after:$after,visibility:$visibility,\
     ownerAffiliations:[OWNER],orderBy:{field:NAME,direction:\
     ASC}){pageInfo{hasNextPage endCursor} nodes{name description homepageUrl \
     visibility isFork isArchived \
     definitions:object(expression:\"HEAD:.grapharch/grapharch.ttl\"){... on \
     Blob{text isTruncated}} \
     families:object(expression:\"HEAD:.grapharch/families.ttl\"){... on \
     Blob{text isTruncated}} readme:object(expression:\"HEAD:README.md\"){... \
     on Blob{text isTruncated}}}}}}";

#[derive(Serialize)]
struct Request<'a> {
    query:     &'a str,
    // bounded: four variables.
    variables: BTreeMap<&'a str, Variable<'a>>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Variable<'a> {
    Text(&'a str),
    Number(usize),
    Absent(Option<()>),
}

#[derive(Deserialize)]
struct Answer<T> {
    data:   Option<T>,
    #[serde(default)]
    errors: Vec<Problem>,
}

/// GitHub's message can name a repository, so only the type is kept.
#[derive(Deserialize)]
struct Problem {
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Deserialize)]
struct OneRepository {
    repository: Option<VisibleTo>,
}

#[derive(Deserialize)]
struct VisibleTo {
    visibility: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Owned {
    repository_owner: Option<Owner>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Owner {
    login:        Option<String>,
    name:         Option<String>,
    website_url:  Option<String>,
    repositories: Page,
}

impl Owner {
    fn into_parts(self) -> (Profile, Page) {
        let profile = Profile {
            login:   Blob::stated(self.login),
            name:    Blob::stated(self.name),
            website: Blob::stated(self.website_url),
        };
        (profile, self.repositories)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    page_info: PageInfo,
    nodes:     Vec<Option<Node>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor:    Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    name:         String,
    description:  Option<String>,
    homepage_url: Option<String>,
    visibility:   String,
    is_fork:      bool,
    is_archived:  bool,
    definitions:  Option<Blob>,
    families:     Option<Blob>,
    readme:       Option<Blob>,
}

/// Empty when the path is not a file.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Blob {
    text:         Option<String>,
    is_truncated: Option<bool>,
}

impl Blob {
    /// Text with more than white space.
    fn stated(text: Option<String>) -> Option<String> {
        text.map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
    }

    /// Part of a file states nothing reliable.
    fn whole(self) -> Option<String> {
        self.text.filter(|_| self.is_truncated != Some(true))
    }
}

impl From<Node> for Repository {
    fn from(node: Node) -> Self {
        Self {
            name:        node.name,
            description: Blob::stated(node.description),
            homepage:    Blob::stated(node.homepage_url),
            visibility:  Visibility::parse(
                &node.visibility.to_ascii_lowercase(),
            ),
            fork:        node.is_fork,
            archived:    node.is_archived,
            definitions: node.definitions.and_then(Blob::whole),
            families:    node.families.and_then(Blob::whole),
            // Its start is enough.
            heading:     node
                .readme
                .and_then(|readme| ReadmeTitle::of(&readme.text?)),
        }
    }
}

/// The owner of a website's repository.
pub(super) struct GitHubOwner<'a> {
    client: &'a Client,
    url:    url::Url,
    own:    &'a OwnRepositories,
}

impl<'a> GitHubOwner<'a> {
    /// The most repositories that a listing holds.
    pub(super) const MAX_REPOSITORIES: usize = PER_PAGE * MAX_PAGES;

    /// `base` is the base of the REST API. On GitHub Enterprise Server it ends
    /// in `/api/v3/` and GraphQL is beside it.
    pub(super) fn new(
        client: &'a Client,
        base: &url::Url,
        own: &'a OwnRepositories,
    ) -> Self {
        let mut url = base.clone();
        let path = base
            .path()
            .strip_suffix("v3/")
            .unwrap_or(base.path())
            .to_owned();
        url.set_path(&format!("{path}graphql"));
        Self { client, url, own }
    }

    async fn ask<T: DeserializeOwned>(
        &self,
        query: &str,
        variables: BTreeMap<&str, Variable<'_>>,
    ) -> Result<Answer<T>> {
        let body = serde_json::to_vec(&Request { query, variables })?;
        let answer = self
            .client
            .post_json(self.url.clone(), body, MAX_PAGE_BYTES)
            .await?;
        // The error of a malformed answer can quote it.
        serde_json::from_slice(&answer)
            .ok()
            .context("GitHub's answer has another form than expected")
    }

    /// Who can read a website of this project.
    pub(super) async fn audience(&self) -> Result<Audience> {
        let mut visibilities = Vec::new(); // bounded: two repositories.
        for repository in &self.own.publishing {
            let answer: Answer<OneRepository> = self
                .ask(
                    VISIBILITY,
                    BTreeMap::from([
                        ("owner", Variable::Text(repository.namespace())),
                        ("name", Variable::Text(repository.name())),
                    ]),
                )
                .await?;
            // One that is not found has no known visibility.
            visibilities.push(
                answer.data.and_then(|data| data.repository).and_then(
                    |known| {
                        Visibility::parse(
                            &known.visibility.to_ascii_lowercase(),
                        )
                    },
                ),
            );
        }
        Ok(Audience::of(visibilities))
    }

    /// The owner's repositories that a website for `audience` may name.
    pub(super) async fn listing(&self, audience: Audience) -> Result<Listing> {
        let mut repositories = Vec::new(); // bounded: MAX_PAGES pages.
        let mut after: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let answer: Answer<Owned> = self
                .ask(
                    REPOSITORIES,
                    BTreeMap::from([
                        (
                            "owner",
                            Variable::Text(self.own.owner.namespace()),
                        ),
                        (
                            "after",
                            after
                                .as_deref()
                                .map_or(Variable::Absent(None), Variable::Text),
                        ),
                        ("first", Variable::Number(PER_PAGE)),
                        (
                            "visibility",
                            if audience == Audience::Public {
                                Variable::Text("PUBLIC")
                            } else {
                                Variable::Absent(None)
                            },
                        ),
                    ]),
                )
                .await?;
            ensure!(
                answer.errors.is_empty(),
                "GitHub reports {}",
                answer
                    .errors
                    .iter()
                    .map(|error| error.kind.as_deref().unwrap_or("an error"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let (profile, page) = answer
                .data
                .and_then(|data| data.repository_owner)
                .context("GitHub does not know the owner")?
                .into_parts();
            repositories.extend(
                page.nodes
                    .into_iter()
                    .flatten()
                    .take(PER_PAGE)
                    .map(Repository::from),
            );
            if !page.page_info.has_next_page {
                return Ok(Listing::new(repositories, audience, self.own)
                    .with_profile(profile));
            }
            after = Some(
                page.page_info
                    .end_cursor
                    .context("GitHub gives no next page")?,
            );
        }
        bail!(
            "the owner has more than {} repositories",
            Self::MAX_REPOSITORIES
        )
    }
}
