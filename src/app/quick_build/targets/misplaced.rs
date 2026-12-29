//! The settings of a project with targets that are on the wrong resource.
//! No renderer reads them there, so the website would be built as if they
//! were absent.
use {
    super::declared::DeclaredTarget,
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::{CONTROL, Dataset},
        namespace::{RDF_TYPE, term},
        setting_places::SettingPlaces,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::{collections::BTreeSet, fmt},
};

/// Most settings that one message lists.
const MAX_LISTED: usize = 20;

/// What a resource is to the project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Project,
    Target,
    Profile,
}

impl Role {
    const ALL: [Self; 3] = [Self::Project, Self::Target, Self::Profile];

    fn class(self) -> NamedNode {
        term(match self {
            Self::Project => "Project",
            Self::Target => "Target",
            Self::Profile => "Profile",
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Target => "target",
            Self::Profile => "profile",
        }
    }
}

/// The project, its targets and their profiles.
#[derive(Default)]
struct Resources {
    // bounded: three for each declared target.
    known: BTreeSet<(Role, NamedNode)>,
    /// Each target with its profile.
    // bounded: the declared targets.
    pairs: Vec<(NamedNode, NamedNode)>,
}

impl Resources {
    async fn of(
        view: &RevisionView,
        targets: &[DeclaredTarget],
    ) -> Result<Self> {
        let mut resources = Self::default();
        for target in targets {
            let known = &mut resources.known;
            known.insert((Role::Project, target.project.clone()));
            known.insert((Role::Target, target.iri.clone()));
            for owner in [&target.project, &target.iri] {
                if let Some(Term::NamedNode(profile)) =
                    view.optional(owner, "profile").await?
                {
                    known.insert((Role::Profile, profile.clone()));
                    if owner == &target.iri {
                        resources.pairs.push((owner.clone(), profile));
                    }
                }
            }
        }
        Ok(resources)
    }

    /// The member of `found` that has no others beside it.
    fn only(found: BTreeSet<&NamedNode>) -> Option<&NamedNode> {
        found.first().copied().filter(|_| found.len() == 1)
    }

    /// The resource of `role` that a setting on `node` is meant for, when
    /// there is only one: the profile of a target, the target of a profile,
    /// or the only one of the project.
    fn meant(&self, role: Role, node: &NamedNode) -> Option<&NamedNode> {
        Self::only(
            self.pairs
                .iter()
                .filter_map(|(target, profile)| {
                    match role {
                        Role::Profile if target == node => Some(profile),
                        Role::Target if profile == node => Some(target),
                        _ => None,
                    }
                })
                .collect(), // bounded: `self.pairs`.
        )
        .or_else(|| {
            Self::only(
                self.known
                    .iter()
                    .filter(|(of, _)| *of == role)
                    .map(|(_, iri)| iri)
                    .collect(), // bounded: `self.known`.
            )
        })
    }

    /// Where a setting on `node` belongs that is for resources of `classes`.
    fn place(
        &self,
        places: &SettingPlaces,
        classes: &[NamedNode],
        node: &NamedNode,
    ) -> String {
        let mut options: Vec<String> = Role::ALL
            .into_iter()
            .filter(|role| places.is_a(&role.class(), classes))
            .map(|role| {
                match self.meant(role, node) {
                    Some(iri) => format!("the {} {iri}", role.name()),
                    None => {
                        format!("a {}", SettingPlaces::name(&role.class()))
                    },
                }
            })
            .collect(); // bounded: the roles.
        if options.is_empty() {
            options = classes
                .iter()
                .map(|class| format!("a {}", SettingPlaces::name(class)))
                .collect(); // bounded: the classes of one domain.
        }
        options.join(" or ")
    }
}

/// A setting on a resource that it is not for.
struct MisplacedSetting {
    file:     String,
    property: NamedNode,
    role:     Role,
    node:     NamedNode,
    /// Where it belongs.
    place:    String,
}

impl fmt::Display for MisplacedSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {} is on the {} {}, but it belongs on {}",
            self.file,
            SettingPlaces::name(&self.property),
            self.role.name(),
            self.node,
            self.place
        )
    }
}

/// The settings of a project that are on the wrong resource.
pub(super) struct MisplacedSettings {
    // bounded: the statements of the budgeted definitions about the project,
    // its targets and their profiles.
    found: Vec<MisplacedSetting>,
}

impl MisplacedSettings {
    /// Those in `view`, which holds the definitions of the project of
    /// `targets`.
    pub(super) async fn of(
        view: &RevisionView,
        targets: &[DeclaredTarget],
    ) -> Result<Self> {
        let places = SettingPlaces::shipped().await?;
        let resources = Resources::of(view, targets).await?;
        let mut found = Vec::new();
        for (role, node) in &resources.known {
            let mut classes = vec![role.class()]; // bounded: its types.
            let mut rows = view
                .objects_by(node, &NamedNode::new_unchecked(RDF_TYPE))
                .await?;
            while let Some(row) = rows.next().await? {
                if let Term::NamedNode(class) = &row["value"] {
                    classes.push(class.clone());
                }
            }
            // One resource can be, for example, a target and its profile.
            classes.extend(
                resources
                    .known
                    .iter()
                    .filter(|(_, other)| other == node)
                    .map(|(role, _)| role.class()),
            );
            let mut rows = view
                .dataset()
                .select(format!(
                    "SELECT DISTINCT ?property ?file WHERE {{ {} GRAPH \
                     <{CONTROL}> {{ {} ?_attempt0 {} ?file }} }} ORDER BY \
                     ?file ?property",
                    view.pattern(&format!("{node} ?property ?value"), 0),
                    Dataset::logical_attempt(0),
                    term("source")
                ))
                .await?;
            while let Some(row) = rows.next().await? {
                let (Term::NamedNode(property), Term::Literal(file)) =
                    (&row["property"], &row["file"])
                else {
                    continue;
                };
                let Some(domain) = places.of(property) else {
                    continue;
                };
                if places.allow(property, &classes) {
                    continue;
                }
                found.push(MisplacedSetting {
                    file:     view.location_of(file.value()).await?,
                    property: property.clone(),
                    role:     *role,
                    node:     node.clone(),
                    place:    resources.place(places, domain, node),
                });
            }
        }
        Ok(Self { found })
    }

    /// End the build when there is one, and name them all.
    pub(super) fn refuse(self) -> Result<()> {
        let Some(first) = self.found.first() else {
            return Ok(());
        };
        if self.found.len() == 1 {
            bail!(
                "{first}. GraphArch doesn't read it where it is now, so move \
                 it"
            )
        }
        let mut lines: Vec<String> = self
            .found
            .iter()
            .take(MAX_LISTED)
            .map(|setting| format!("\n  {setting}"))
            .collect(); // bounded: MAX_LISTED.
        if self.found.len() > MAX_LISTED {
            lines.push(format!(
                "\n  and {} more",
                self.found.len() - MAX_LISTED
            ));
        }
        bail!(
            "{} settings are in a place where GraphArch doesn't read them, so \
             move them:{}",
            self.found.len(),
            lines.concat()
        )
    }
}
