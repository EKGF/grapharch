//! The menu of one website: the families of its owner with the repositories
//! that the website may name.
use {
    super::{
        Basis,
        Group,
        Groups,
        Listing,
        OwnRepositories,
        Repository,
        Statements,
        statements::ARTGOV,
    },
    grapharch_core::{
        namespace::NAMESPACE,
        repository::forge::ForgeRepository,
    },
    oxrdf::{NamedNode, NamedOrBlankNode},
    url::Url,
};

const TITLE: &str = "http://purl.org/dc/terms/title";
const DESCRIPTION: &str = "http://purl.org/dc/terms/description";

/// One repository of the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) repository:  NamedNode,
    pub(super) title:       String,
    pub(super) description: Option<String>,
    pub(super) url:         Url,
    /// Whether the website is built from it.
    pub(super) current:     bool,
}

impl Entry {
    /// A web address without credentials, which any reader can open.
    pub(super) fn web_address(text: &str) -> Option<Url> {
        let url = Url::parse(text).ok()?;
        (matches!(url.scheme(), "https" | "http") &&
            url.has_host() &&
            url.username().is_empty() &&
            url.password().is_none())
        .then_some(url)
    }
}

/// A family or module with its repositories.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Section {
    pub(super) group:   Group,
    // bounded: the repositories of a listing.
    pub(super) entries: Vec<Entry>,
    /// The modules of a family; a module has none.
    // bounded: the modules of one families file.
    pub(super) modules: Vec<Self>,
    /// The authority that a family is listed under, when the menu has several.
    pub(super) heading: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Menu {
    // bounded: the families of one families file.
    pub(super) families:     Vec<Section>,
    /// The repositories that the website may name and that state no family of
    /// the owner.
    // bounded: the repositories of a listing.
    pub(super) unclassified: Vec<String>,
    /// The authorities of the families that have no name to show.
    // bounded: the authorities of one families file.
    pub(super) unnamed: Vec<NamedNode>,
    /// The repositories that the root lists and that do not name it.
    // bounded: the repositories of a listing.
    pub(super) strangers: Vec<String>,
}

/// A repository with the groups that it states.
struct Member {
    entry:      Entry,
    // bounded: the statements of one file.
    families:   Vec<NamedNode>,
    module:     Option<NamedNode>,
    /// Whether its own statements name the root of the families.
    names_root: bool,
}

impl Member {
    fn belongs_to(&self, section: &Group) -> bool {
        self.families.contains(&section.iri)
    }

    async fn read(
        repository: &Repository,
        own: &OwnRepositories,
        groups: &Groups,
        root: Option<&Statements>,
    ) -> Option<Self> {
        let address = ForgeRepository::from_remote(&format!(
            "https://{}/{}/{}",
            own.owner.host(),
            own.owner.namespace(),
            repository.name
        ))
        .ok()
        .flatten()?;
        let page = address.web_url();
        // A file that cannot be read states nothing.
        let file = match &repository.definitions {
            Some(text) => {
                Statements::parse(text, page.as_str())
                    .await
                    .unwrap_or_default()
            },
            None => Statements::default(),
        };
        let spellings = file.spellings(&address);
        let names_root = own.root.is_named_by(&file, &address);
        let of_root = root
            .map(|root| root.spellings(&address))
            .unwrap_or_default();
        // The root places a repository that does not place itself.
        let (placing, places) = match root {
            Some(root) if !Self::is_placed(&file, &spellings) => {
                (root, &of_root)
            },
            _ => (&file, &spellings),
        };
        let stated = |property| Self::stated(placing, places, property);
        let module = stated("inModule").into_iter().find_map(|iri| {
            groups.modules.iter().find(|(_, module)| module.iri == iri)
        });
        let mut families = stated("inFamily");
        families.extend(module.map(|(family, _)| family.clone()));
        families.retain(|iri| {
            groups.families.iter().any(|family| family.iri == *iri)
        });
        let subjects = Self::subjects(
            &file,
            spellings.into_iter().map(Into::into).collect(), /* bounded: as
                                                              * above. */
        );
        // What the repository says of itself comes before what the root says.
        let text = |property: &str| {
            subjects
                .iter()
                .find_map(|node| file.text(node, property))
                .or_else(|| {
                    of_root.iter().find_map(|node| root?.text(node, property))
                })
        };
        let title = text(TITLE);
        let description = text(DESCRIPTION);
        let website = format!("{NAMESPACE}publicationUrl");
        let stated_url = subjects
            .iter()
            .find_map(|node| Entry::web_address(&file.address(node, &website)?))
            .or_else(|| {
                of_root.iter().find_map(|node| {
                    Entry::web_address(&root?.address(node, &website)?)
                })
            });
        Some(Self {
            entry: Entry {
                title:       title
                    .or_else(|| repository.heading.clone())
                    .unwrap_or_else(|| repository.name.clone()),
                description: description
                    .or_else(|| repository.description.clone()),
                url:         stated_url
                    .or_else(|| {
                        Entry::web_address(repository.homepage.as_deref()?)
                    })
                    .unwrap_or_else(|| page.clone()),
                current:     own.publishes(repository),
                repository:  NamedNode::new(page.as_str().to_owned()).ok()?,
            },
            families,
            module: module.map(|(_, module)| module.iri.clone()),
            names_root,
        })
    }

    /// The groups that `file` gives `subjects` with `property`.
    fn stated(
        file: &Statements,
        subjects: &[NamedNode],
        property: &str,
    ) -> Vec<NamedNode> {
        let property = format!("{ARTGOV}{property}");
        let mut nodes: Vec<NamedNode> = subjects
            .iter()
            .flat_map(|subject| {
                file.nodes(subject, &property).cloned().collect::<Vec<_>>()
            })
            .collect(); // bounded: the statements of one file.
        nodes.sort();
        nodes.dedup();
        nodes
    }

    fn is_placed(file: &Statements, subjects: &[NamedNode]) -> bool {
        ["inFamily", "inModule"]
            .iter()
            .any(|property| !Self::stated(file, subjects, property).is_empty())
    }

    /// What can describe the repository: its address, else the only project of
    /// the file and the website of that project.
    fn subjects(
        file: &Statements,
        mut subjects: Vec<NamedOrBlankNode>,
    ) -> Vec<NamedOrBlankNode> {
        let projects = file.of_type(&format!("{NAMESPACE}Project"));
        if let [project] = projects.as_slice() {
            subjects.push(project.clone());
            let website = format!("{NAMESPACE}WebsiteRenderer");
            let mut websites = file
                .resources(project, &format!("{NAMESPACE}target"))
                .filter(|target| {
                    file.nodes(target, &format!("{NAMESPACE}renderer"))
                        .any(|renderer| renderer.as_str() == website)
                })
                .collect::<Vec<_>>(); // bounded: the statements of one file.
            websites.dedup();
            if let [website] = websites.as_slice() {
                subjects.push(website.clone());
            }
        }
        subjects
    }
}

impl Menu {
    /// `file` is the families file that `groups` come from.
    pub(super) async fn new(
        listing: &Listing,
        file: &Statements,
        groups: &Groups,
        own: &OwnRepositories,
    ) -> Self {
        let basis = listing.basis();
        // An owner's listing has only what each repository says of itself.
        let root = (basis != Basis::Owner).then_some(file);
        let mut strangers = Vec::new(); // bounded: the repositories of a listing.
        let mut members = Vec::new(); // bounded: the repositories of a listing.
        let mut unclassified = Vec::new(); // bounded: as above.
        for repository in listing.repositories() {
            // What a root lists is offered because it lists it.
            if basis == Basis::Owner && !repository.is_offered() {
                continue;
            }
            let member = Member::read(repository, own, groups, root).await;
            let is_root = own.is_root(repository);
            if basis == Basis::Members &&
                !is_root &&
                !member.as_ref().is_some_and(|member| member.names_root)
            {
                strangers.push(repository.name.clone());
                continue;
            }
            match member {
                Some(member) if !member.families.is_empty() => {
                    members.push(member);
                },
                // A root can do nothing but describe the families.
                _ if basis != Basis::Owner && is_root => {},
                _ => unclassified.push(repository.name.clone()),
            }
        }
        members.sort_by_key(|member| {
            (
                member.entry.title.to_lowercase(),
                member.entry.repository.as_str().to_owned(),
            )
        });
        unclassified.sort_by_key(|name| name.to_lowercase());
        strangers.sort_by_key(|name| name.to_lowercase());
        let mut families: Vec<Section> = groups
            .families
            .iter()
            .map(|family| Section::family(family, &members, groups))
            .filter(|section| !section.is_empty())
            .collect(); // bounded: the families of one file.
        let unnamed = groups.authorities.arrange(&mut families);
        Self { families, unclassified, unnamed, strangers }
    }
}

impl Section {
    fn family(family: &Group, members: &[Member], groups: &Groups) -> Self {
        let modules: Vec<&Group> = groups
            .modules
            .iter()
            .filter(|(parent, _)| *parent == family.iri)
            .map(|(_, module)| module)
            .collect(); // bounded: the modules of one file.
        let of = |module: Option<&NamedNode>| {
            members
                .iter()
                .filter(|member| member.belongs_to(family))
                .filter(|member| {
                    member.module.as_ref().filter(|stated| {
                        modules.iter().any(|known| known.iri == **stated)
                    }) == module
                })
                .map(|member| member.entry.clone())
                .collect::<Vec<_>>() // bounded: the repositories of a listing.
        };
        Self {
            entries: of(None),
            modules: modules
                .iter()
                .map(|module| {
                    Self {
                        group:   (*module).clone(),
                        entries: of(Some(&module.iri)),
                        modules: Vec::new(),
                        heading: None,
                    }
                })
                .filter(|module| !module.is_empty())
                .collect(), // bounded: the modules of one file.
            group:   family.clone(),
            heading: None,
        }
    }

    /// Whether the website's own repository is in it.
    pub(super) fn holds_current(&self) -> bool {
        self.entries.iter().any(|entry| entry.current) ||
            self.modules.iter().any(Self::holds_current)
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.modules.is_empty()
    }
}
