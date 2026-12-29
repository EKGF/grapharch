//! The repositories of one owner, from GitHub's GraphQL API: one request for a
//! page of them returns their files too.
use {
    super::{
        super::forge_api::{Visibility, client::Client},
        Audience,
        Listing,
        Members,
        OwnRepositories,
        Profile,
        Repository,
        readme_title::ReadmeTitle,
    },
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::repository::forge::ForgeRepository,
    serde::{Deserialize, Serialize, de::DeserializeOwned},
    std::collections::BTreeMap,
};

const PER_PAGE: usize = 50;
const MAX_PAGES: usize = 20;
/// Largest accepted page: every repository can hold three files.
const MAX_PAGE_BYTES: usize = 16 * 1024 * 1024;

const VISIBILITY: &str = "query($owner:String!,$name:String!\
                          ){repository(owner:$owner,name:$name){visibility}}";

/// What a listing holds of one repository.
const FIELDS: &str =
    "name description homepageUrl visibility isFork isArchived \
     definitions:object(expression:\"HEAD:.grapharch/grapharch.ttl\"){... on \
     Blob{text isTruncated}} \
     families:object(expression:\"HEAD:.grapharch/families.ttl\"){... on \
     Blob{text isTruncated}} readme:object(expression:\"HEAD:README.md\"){... \
     on Blob{text isTruncated}}";

/// The public profile of an owner.
const PROFILE: &str =
    "login ... on Organization{name websiteUrl} ... on User{name websiteUrl}";

#[derive(Serialize)]
struct Request<'a> {
    query:     &'a str,
    // bounded: four variables, or an owner and `PER_PAGE` names.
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

impl<T> Answer<T> {
    /// The answer, when it has no errors other than of the types `expected`.
    fn data(self, expected: &[&str]) -> Result<Option<T>> {
        let others: Vec<&str> = self
            .errors
            .iter()
            .map(|error| error.kind.as_deref().unwrap_or("an error"))
            .filter(|kind| !expected.contains(kind))
            .collect(); // bounded: the errors of one answer.
        ensure!(
            others.is_empty(),
            "GitHub reports {}",
            others.join(", ")
        );
        Ok(self.data)
    }
}

/// The types of error for a repository that a token cannot read.
const UNSEEN: [&str; 2] = ["NOT_FOUND", "FORBIDDEN"];

/// GitHub's message can name a repository, so only the type is kept.
#[derive(Deserialize)]
struct Problem {
    #[serde(rename = "type")]
    kind: Option<String>,
}

/// An owner without its repositories, and one of them.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnerAndRoot {
    repository_owner: Option<Owner<Option<Page>>>,
    repository:       Option<Node>,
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
    repository_owner: Option<Owner<Page>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Owner<P> {
    login:        Option<String>,
    name:         Option<String>,
    website_url:  Option<String>,
    repositories: P,
}

impl<P> Owner<P> {
    fn into_parts(self) -> (Profile, P) {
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
        // `$visibility` keeps repositories that a public website may not name
        // out of the answer; `Listing` leaves the others out.
        let query = format!(
            "query($owner:String!,$after:String,$first:Int!,$visibility:\
             RepositoryVisibility){{repositoryOwner(login:$owner){{{PROFILE} \
             repositories(first:$first,after:$after,visibility:$visibility,\
             ownerAffiliations:[OWNER],orderBy:{{field:NAME,direction:\
             ASC}}){{pageInfo{{hasNextPage endCursor}} nodes{{{FIELDS}}}}}}}}}"
        );
        let mut repositories = Vec::new(); // bounded: MAX_PAGES pages.
        let mut after: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let answer: Answer<Owned> = self
                .ask(
                    &query,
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
            let (profile, page) = answer
                .data(&[])?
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

    /// The root repository and those that it lists, as far as a website for
    /// `audience` may name them. Nothing else of the owner is asked for.
    /// `families` is a newer text of the families file than GitHub has.
    pub(super) async fn members(
        &self,
        audience: Audience,
        families: Option<String>,
    ) -> Result<Listing> {
        let root = &self.own.root;
        let answer: Answer<OwnerAndRoot> = self
            .ask(
                &format!(
                    "query($owner:String!,$root:String!\
                     ){{repositoryOwner(login:$owner){{{PROFILE}}} \
                     repository(owner:$owner,name:$root){{{FIELDS}}}}}"
                ),
                BTreeMap::from([
                    (
                        "owner",
                        Variable::Text(root.repository.namespace()),
                    ),
                    ("root", Variable::Text(root.repository.name())),
                ]),
            )
            .await?;
        let answer = answer.data(&UNSEEN)?.context("GitHub gives no data")?;
        let (profile, _) = answer
            .repository_owner
            .context("GitHub does not know the owner")?
            .into_parts();
        // Its name can be one that the website may not show.
        let mut described = Repository::from(answer.repository.context(
            "GitHub does not show the root repository to the token of this \
             build",
        )?);
        if families.is_some() {
            described.families = families;
        }
        let listing =
            Listing::new(vec![described], audience, self.own).of_members(0);
        // One that the website may not name is not in it.
        let Some(text) = listing.families(self.own) else {
            return Ok(listing.with_profile(profile));
        };
        let file = root.parse(text).await?;
        let members: Vec<_> = Members::read(&file, root)?
            .repositories
            .into_iter()
            .filter(|member| !root.is(member))
            .collect(); // bounded: `Members::MAX`.
        let mut repositories = listing.repositories().to_vec();
        let mut unseen = 0;
        for names in members.chunks(PER_PAGE) {
            for repository in self.named(names).await? {
                match repository {
                    Some(repository) => repositories.push(repository),
                    None => unseen += 1,
                }
            }
        }
        Ok(Listing::new(repositories, audience, self.own)
            .of_members(unseen)
            .with_profile(profile))
    }

    /// The repositories with these names, each `None` when the token cannot
    /// read it. One request asks for all of them.
    async fn named(
        &self,
        repositories: &[ForgeRepository],
    ) -> Result<Vec<Option<Repository>>> {
        let aliases: Vec<String> = (0..repositories.len())
            .map(|index| format!("r{index}"))
            .collect(); // bounded: PER_PAGE.
        let declared: String = aliases
            .iter()
            .map(|alias| format!(",${alias}:String!"))
            .collect();
        let selected: String = aliases
            .iter()
            .map(|alias| {
                format!(
                    "{alias}:repository(owner:$owner,name:\
                     ${alias}){{{FIELDS}}}"
                )
            })
            .collect();
        let mut variables = BTreeMap::from([(
            "owner",
            Variable::Text(self.own.owner.namespace()),
        )]);
        for (alias, repository) in aliases.iter().zip(repositories) {
            variables.insert(alias, Variable::Text(repository.name()));
        }
        let answer: Answer<BTreeMap<String, Option<Node>>> = self
            .ask(
                &format!("query($owner:String!{declared}){{{selected}}}"),
                variables,
            )
            .await?;
        let mut found =
            answer.data(&UNSEEN)?.context("GitHub gives no data")?;
        Ok(aliases
            .iter()
            .map(|alias| found.remove(alias).flatten().map(Repository::from))
            .collect()) // bounded: PER_PAGE.
    }
}
