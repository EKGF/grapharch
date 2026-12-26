//! The addresses of a website's pages. When two files have the same address,
//! one of them is published and the other is reported. A page that GraphArch
//! makes moves to another address when a file has its own.
use {
    anyhow::{Context, Result, bail},
    grapharch_core::{
        namespace::{RDF_TYPE, term},
        page::{PageFormat, is_generated, route},
        site_issue::SiteIssue,
        view::RevisionView,
    },
    grapharch_renderers_website::WebsiteFile,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::collections::{BTreeMap, BTreeSet, btree_map::Entry},
};

/// A page and its address. The first in order keeps the address.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct AddressedPage {
    /// Whether GraphArch makes the page, such as the overview of a chapter.
    generated: bool,
    /// Whether another part of the website needs this page.
    optional:  bool,
    /// Whether the address follows from the file's name, and is not one that
    /// the page or the build states.
    by_name:   bool,
    format:    PageFormat,
    /// Whether it is the README of a folder, which often has an index page
    /// for its website.
    readme:    bool,
    path:      String,
    route:     String,
    page:      NamedNode,
}

impl AddressedPage {
    fn new(
        page: NamedNode,
        path: String,
        address: String,
        needed: Option<&str>,
    ) -> Option<Self> {
        let generated = is_generated(&page);
        let format = match PageFormat::of(path.as_ref()) {
            // The page of a model has the path of its RDF file.
            None if generated => PageFormat::Markdown,
            format => format?,
        };
        Some(Self {
            generated,
            optional: needed != Some(path.as_str()),
            by_name: route(&path, None).is_ok_and(|own| own == address),
            format,
            readme: PageFormat::stem(&path)
                .is_some_and(|stem| stem.rsplit('/').next() == Some("README")),
            path,
            route: address,
            page,
        })
    }

    /// The website address as every file system tells it apart: some hold no
    /// two names that differ only in upper and lower case.
    fn key(&self) -> String { self.route.to_ascii_lowercase() }

    /// A digest of the title and the text.
    async fn content(&self, view: &RevisionView) -> Result<[u8; 32]> {
        let mut digest = Sha256::new();
        digest.update(
            grapharch_render_engine::page_title(view, &self.page).await?,
        );
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?body WHERE {{ {} }} ORDER BY ?order",
                view.pattern(
                    &format!(
                        "?part <{RDF_TYPE}> {} ; {} {} ; {} ?order ; {} ?body",
                        term("Fragment"),
                        term("partOf"),
                        self.page,
                        term("order"),
                        term("body")
                    ),
                    0
                )
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let Term::Literal(body) = &row["body"] else {
                bail!("fragment body must be a literal")
            };
            digest.update([0]);
            digest.update(body.value());
        }
        Ok(digest.finalize().into())
    }
}

/// The pages of a website by address, and those that want an address that
/// another page has.
#[derive(Default)]
struct Assigned {
    // bounded: the pages of the website.
    kept:     BTreeMap<String, AddressedPage>,
    /// Authored pages that are not published.
    // bounded: the discovery source budget.
    dropped: Vec<AddressedPage>,
    /// Generated pages that are published at another address.
    // bounded: the pages of the website.
    moved: BTreeMap<AddressedPage, String>,
    /// Authored pages that are not published, because the website writes a
    /// file at their address, each with that file.
    // bounded: the discovery source budget.
    reserved: Vec<(AddressedPage, String)>,
}

impl Assigned {
    /// Most addresses to try for one page.
    const ALTERNATIVES: usize = 1000;

    fn add(&mut self, mut page: AddressedPage) {
        if let Some(file) = WebsiteFile::at(&page.route) &&
            !page.generated
        {
            self.reserved.push((page, file.path().to_owned()));
            return;
        }
        match self.kept.entry(page.key()) {
            Entry::Vacant(free) => {
                free.insert(page);
            },
            Entry::Occupied(mut holder) => {
                if page < *holder.get() {
                    std::mem::swap(holder.get_mut(), &mut page);
                }
                if page.generated {
                    self.moved.insert(page, String::new());
                } else {
                    self.dropped.push(page);
                }
            },
        }
    }

    /// Leave out the pages that have the address of one of `files`, or of a
    /// file that one of `ontologies`, which are pages with downloads,
    /// publishes beside itself.
    fn reserve_files(
        &mut self,
        ontologies: &BTreeSet<NamedNode>,
        files: impl IntoIterator<Item = String>,
    ) {
        // bounded: the formats of each ontology page.
        let files: BTreeSet<String> = self
            .kept
            .iter()
            .filter(|(_, page)| ontologies.contains(&page.page))
            .flat_map(|(address, page)| {
                WebsiteFile::downloads(address, &page.path)
            })
            .chain(files)
            .collect();
        let file_of = |page: &AddressedPage| {
            let key = page.key();
            key.match_indices('/')
                .map(|(end, _)| &key[..end])
                .find_map(|path| files.get(path).cloned())
        };
        let mut reserved = std::mem::take(&mut self.reserved);
        self.kept.retain(|_, page| {
            match file_of(page) {
                Some(file) if !page.generated => {
                    reserved.push((page.clone(), file));
                    false
                },
                _ => true,
            }
        });
        self.dropped.retain(|page| {
            match file_of(page) {
                Some(file) => {
                    reserved.push((page.clone(), file));
                    false
                },
                None => true,
            }
        });
        self.reserved = reserved;
    }

    /// Give each generated page without an address the first of its own
    /// address numbered `-2`, `-3` and so on that is free, once all others
    /// have theirs.
    fn move_generated(&mut self) -> Result<()> {
        for (page, route) in &mut self.moved {
            let stem = match page.route.trim_end_matches('/') {
                "" => "index",
                stem => stem,
            };
            *route = (2..=Self::ALTERNATIVES)
                .map(|number| format!("{stem}-{number}/"))
                .find(|route| {
                    !self.kept.contains_key(&route.to_ascii_lowercase())
                })
                .with_context(|| {
                    format!("no free address beside {}", page.route)
                })?;
            self.kept.insert(route.to_ascii_lowercase(), page.clone());
        }
        Ok(())
    }
}

/// The addresses, in lower case, that the files of the author have.
#[derive(Clone)]
pub(super) struct TakenAddresses {
    // bounded: the pages of the website.
    pages: BTreeSet<String>,
    // bounded: the assets of the website.
    files: BTreeSet<String>,
}

impl TakenAddresses {
    #[cfg(test)]
    pub(super) fn new(pages: &[&str], files: &[&str]) -> Self {
        let all = |paths: &[&str]| {
            paths.iter().map(|path| (*path).to_owned()).collect()
        };
        Self { pages: all(pages), files: all(files) }
    }

    pub(super) fn len(&self) -> usize { self.pages.len() + self.files.len() }

    /// Whether the page at `route`, which ends with a slash, would replace a
    /// page or a file.
    pub(super) fn has_page(&self, route: &str) -> bool {
        self.pages.contains(route) ||
            self.files.contains(&format!("{route}index.html")) ||
            route
                .match_indices('/')
                .any(|(end, _)| self.files.contains(&route[..end]))
    }

    /// Whether the file `name`, in lower case and at the root of the website,
    /// would replace a page or a file.
    pub(super) fn has_file(&self, name: &str) -> bool {
        let folder = format!("{name}/");
        [&self.pages, &self.files].into_iter().any(|taken| {
            taken.contains(name) ||
                taken
                    .range(folder.clone()..)
                    .next()
                    .is_some_and(|path| path.starts_with(&folder))
        })
    }
}

/// A page that is not published, and the one that has its address.
struct Claim {
    dropped: AddressedPage,
    kept:    AddressedPage,
    /// Both files have the same title and text.
    same:    bool,
}

/// A former address that does not redirect to its page, because another page
/// has it, or a former address of another page.
struct ClaimedAlias {
    alias: String,
    path:  String,
}

/// A page that GraphArch makes and publishes at another address.
struct MovedPage {
    page:  NamedNode,
    issue: SiteIssue,
    route: String,
}

/// Which pages of a website have an address, and which lose theirs to another
/// page.
pub(crate) struct PageAddresses {
    // bounded: the pages of the website.
    moved:    Vec<MovedPage>,
    // bounded: the discovery source budget.
    claims:   BTreeMap<NamedNode, Claim>,
    /// Authored pages at the address of a file that the website writes.
    // bounded: the discovery source budget.
    reserved: BTreeMap<NamedNode, SiteIssue>,
    // bounded: the former addresses of the pages.
    aliases:  Vec<ClaimedAlias>,
    taken:    TakenAddresses,
}

impl PageAddresses {
    /// Give each address of `view` to one page. An authored page goes before
    /// a page that GraphArch makes; then the page at the path `needed`, one
    /// that states its address, a Markdown page before an MDX page, another
    /// page before a README, and the first in path order.
    async fn assign(
        view: &RevisionView,
        needed: Option<&str>,
    ) -> Result<Assigned> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?page ?path ?route WHERE {{ {} }}",
                view.pattern(
                    &format!(
                        "?page <{RDF_TYPE}> {} ; {} ?path ; {} ?route",
                        term("Page"),
                        term("sourcePath"),
                        term("route")
                    ),
                    0
                )
            ))
            .await?;
        let mut assigned = Assigned::default();
        while let Some(row) = rows.next().await? {
            let (
                Term::NamedNode(page),
                Term::Literal(path),
                Term::Literal(address),
            ) = (&row["page"], &row["path"], &row["route"])
            else {
                bail!("a page has an IRI, a source path and a route")
            };
            if let Some(page) = AddressedPage::new(
                page.clone(),
                path.value().to_owned(),
                address.value().to_owned(),
                needed,
            ) {
                assigned.add(page);
            }
        }
        assigned.move_generated()?;
        assigned.reserve_files(
            &Self::ontologies(view).await?,
            Self::files(view).await?,
        );
        Ok(assigned)
    }

    /// The pages that publish the files of an ontology.
    async fn ontologies(view: &RevisionView) -> Result<BTreeSet<NamedNode>> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?page WHERE {{ {} }}",
                view.pattern(
                    &format!(
                        "?page {} ?source",
                        term("ontologyDownloadSource")
                    ),
                    0
                )
            ))
            .await?;
        let mut pages = BTreeSet::new(); // bounded: the pages of the website.
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(page) = &row["page"] else {
                bail!("a page has an IRI")
            };
            pages.insert(page.clone());
        }
        Ok(pages)
    }

    /// The addresses, in lower case, of the images and other files that the
    /// website publishes as they are, and of its grouped PDFs.
    async fn files(view: &RevisionView) -> Result<Vec<String>> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?route WHERE {{ VALUES ?kind {{ {} {} }} {} \
                 }}",
                term("BinaryAsset"),
                term("TextAsset"),
                view.pattern(
                    &format!(
                        "?file <{RDF_TYPE}> ?kind ; {} ?route",
                        term("route")
                    ),
                    0
                )
            ))
            .await?;
        let mut files = Vec::new(); // bounded: the assets of the website.
        while let Some(row) = rows.next().await? {
            let Term::Literal(route) = &row["route"] else {
                bail!("the route of a file is a literal")
            };
            files.push(route.value().to_ascii_lowercase());
        }
        Ok(files)
    }

    /// The page at the root of the website, if there is one.
    pub(crate) async fn home(view: &RevisionView) -> Result<Option<NamedNode>> {
        let mut assigned = Self::assign(view, None).await?;
        Ok(assigned.kept.remove("").map(|home| home.page))
    }

    /// The paths of the pages that are not published.
    pub(crate) async fn left_out(
        view: &RevisionView,
    ) -> Result<BTreeSet<String>> {
        let assigned = Self::assign(view, None).await?;
        Ok(assigned
            .dropped
            .into_iter()
            .chain(assigned.reserved.into_iter().map(|(page, _)| page))
            .map(|page| page.path)
            .collect())
    }

    /// Give each address to one page.
    pub(super) async fn read(
        view: &RevisionView,
        needed: Option<&str>,
    ) -> Result<Self> {
        let Assigned { kept, dropped, moved: generated, reserved } =
            Self::assign(view, needed).await?;
        let mut moved = Vec::new(); // bounded: as `generated`.
        for (page, route) in generated {
            moved.push(MovedPage {
                issue: SiteIssue::MovedPage {
                    title: grapharch_render_engine::page_title(
                        view, &page.page,
                    )
                    .await?,
                    route: page.route.clone(),
                    moved: route.clone(),
                    kept:  kept[&page.key()].path.clone(),
                },
                page: page.page,
                route,
            });
        }
        let mut claims = BTreeMap::new(); // bounded: as `dropped`.
        for dropped in dropped {
            let kept = kept[&dropped.key()].clone();
            let same =
                dropped.content(view).await? == kept.content(view).await?;
            claims.insert(dropped.page.clone(), Claim {
                dropped,
                kept,
                same,
            });
        }
        // bounded: as `reserved` before.
        let reserved: BTreeMap<_, _> = reserved
            .into_iter()
            .map(|(page, file)| {
                (page.page, SiteIssue::ReservedPageAddress {
                    path: page.path,
                    file,
                })
            })
            .collect();
        let taken = TakenAddresses {
            pages: kept.into_keys().collect(),
            files: Self::files(view).await?.into_iter().collect(),
        };
        let aliases =
            Self::claimed_aliases(view, taken.pages.clone(), |page| {
                claims.contains_key(page) || reserved.contains_key(page)
            })
            .await?;
        Ok(Self { moved, claims, reserved, aliases, taken })
    }

    /// The addresses that the website cannot give to anything else.
    pub(super) fn taken(&self) -> &TakenAddresses { &self.taken }

    /// The former addresses that are in `taken`, or that an earlier page has.
    /// Those of a part of a page come first, as in the website's redirects.
    async fn claimed_aliases(
        view: &RevisionView,
        mut taken: BTreeSet<String>,
        dropped: impl Fn(&NamedNode) -> bool,
    ) -> Result<Vec<ClaimedAlias>> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?owner ?alias ?path WHERE {{ {} OPTIONAL {{ \
                 {} }} }} ORDER BY BOUND(?path) ?path ?alias",
                view.pattern(
                    &format!("?owner {} ?alias", term("routeAlias")),
                    0
                ),
                view.pattern(
                    &format!(
                        "?owner <{RDF_TYPE}> {} ; {} ?path",
                        term("Page"),
                        term("sourcePath")
                    ),
                    1
                )
            ))
            .await?;
        let mut claimed = Vec::new(); // bounded: the former addresses of the pages.
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(owner), Term::Literal(alias)) =
                (&row["owner"], &row["alias"])
            else {
                bail!("a former address is a literal of a page")
            };
            if dropped(owner) ||
                WebsiteFile::at(alias.value()).is_none() &&
                    taken.insert(alias.value().to_ascii_lowercase())
            {
                continue;
            }
            if let Some(Term::Literal(path)) = row.get("path") {
                claimed.push(ClaimedAlias {
                    alias: alias.value().to_owned(),
                    path:  path.value().to_owned(),
                });
            }
        }
        Ok(claimed)
    }

    /// Whether `page` is not published.
    pub(super) fn drops(&self, page: &NamedNode) -> bool {
        self.claims.contains_key(page) || self.reserved.contains_key(page)
    }

    /// The files that have the same content as the page at their address. A
    /// link to such a file leads to that page.
    fn copies(&self) -> impl Iterator<Item = Quad> {
        self.claims
            .values()
            .filter(|claim| claim.same)
            .map(|claim| {
                Quad::new(
                    claim.kept.page.clone(),
                    term("copySourcePath"),
                    Literal::new_simple_literal(&claim.dropped.path),
                    GraphName::DefaultGraph,
                )
            })
    }

    /// What the website needs to know of these addresses.
    pub(super) fn quads(&self) -> impl Iterator<Item = Quad> {
        self.copies().chain(self.moved.iter().map(|moved| {
            Quad::new(
                moved.page.clone(),
                term("movedRoute"),
                Literal::new_simple_literal(&moved.route),
                GraphName::DefaultGraph,
            )
        }))
    }

    pub(super) fn issues(self) -> impl Iterator<Item = SiteIssue> {
        let aliases =
            self.aliases
                .into_iter()
                .map(|ClaimedAlias { alias, path }| {
                    SiteIssue::ClaimedPageAlias { alias, path }
                });
        self.claims
            .into_values()
            .map(|Claim { dropped, kept, .. }| {
                SiteIssue::ClaimedPageAddress {
                    same_case: dropped.route == kept.route,
                    route:     kept.route,
                    kept:      kept.path,
                    dropped:   dropped.path,
                }
            })
            .chain(self.reserved.into_values())
            .chain(aliases)
            .chain(self.moved.into_iter().map(|moved| moved.issue))
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{AddressedPage, Assigned},
        grapharch_core::dataset::identity,
        oxrdf::NamedNode,
    };

    #[test]
    fn a_generated_page_moves_to_the_first_free_number() {
        let mut assigned = Assigned::default();
        for (page, path, route) in [
            (
                identity("section-landing", &[]),
                "code/index.md",
                "code/",
            ),
            (identity("fragment", &["1"]), "Code.md", "Code/"),
            (
                identity("fragment", &["2"]),
                "code-2.md",
                "code-2/",
            ),
            (
                NamedNode::new_unchecked("urn:x"),
                "code/index.md",
                "code/",
            ),
        ] {
            assigned.add(
                AddressedPage::new(page, path.into(), route.into(), None)
                    .unwrap(),
            );
        }
        assigned.move_generated().unwrap();
        assert_eq!(assigned.kept["code/"].path, "Code.md");
        assert_eq!(assigned.dropped.len(), 1);
        assert_eq!(assigned.moved.values().collect::<Vec<_>>(), [
            "code-3/"
        ]);
    }

    #[test]
    fn a_stated_address_goes_before_a_name_and_markdown_before_mdx() {
        let order = |needed: Option<&str>| {
            let mut pages = [
                ("a/index.md", "a/"),
                ("a.mdx", "a/"),
                ("a/README.md", "a/"),
                ("A.md", "A/"),
                ("z.md", "a/"),
                ("a.md", "a/"),
            ]
            .map(|(path, route)| {
                AddressedPage::new(
                    NamedNode::new_unchecked("urn:page"),
                    path.into(),
                    route.into(),
                    needed,
                )
                .unwrap()
            });
            assert!(pages.iter().all(|page| page.key() == "a/"));
            pages.sort();
            pages.map(|page| page.path)
        };
        assert_eq!(order(None), [
            "z.md",
            "A.md",
            "a.md",
            "a/index.md",
            "a/README.md",
            "a.mdx"
        ]);
        assert_eq!(order(Some("a/index.md"))[0], "a/index.md");
    }
}
