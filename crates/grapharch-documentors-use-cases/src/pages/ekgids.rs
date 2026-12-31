//! The EKGID of every use case, story, persona, outcome and data element: a
//! UUID URN of version 7 in lower case, which the EKGF ontologies require.
//! One that is missing, wrong or used for two things is reported with its
//! file. Nothing is repaired: no source file changes, and no EKGID is made.
use {
    super::{
        facts::anonymous,
        issues::{Issues, Problem},
        kind::Kind,
        sources::Sources,
        vocabulary::RDF_TYPE,
    },
    anyhow::Result,
    grapharch_core::{dataset::is_identity, ekgid::Ekgid, view::RevisionView},
    oxrdf::{NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet},
};

const SUBCLASS_OF: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
/// Most classes whose instances are checked: the five of the EKGF ontologies
/// and their subclasses in the collected files.
const MAX_CLASSES: usize = 256;
/// Most statements of a type that are read.
const MAX_DEFINITIONS: usize = 1_000_000;
/// Most definitions that one finding names.
const MAX_NAMED: usize = 8;

/// A file that says that something is a thing of a kind.
type Definition = (Kind, String);

/// Which files define each use case, story, persona, outcome and data
/// element. A file defines a thing when it states its type.
pub(super) struct Definitions {
    // bounded: MAX_DEFINITIONS statements.
    things: BTreeMap<NamedNode, BTreeSet<Definition>>,
    /// Whether statements beyond [`MAX_DEFINITIONS`] were left out.
    full:   bool,
}

impl Definitions {
    pub(super) async fn read(
        view: &RevisionView,
        sources: &Sources,
    ) -> Result<Self> {
        let classes = Self::classes(view).await?;
        let values = classes
            .keys()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?thing ?class ?source WHERE {{ VALUES ?class \
                 {{ {values} }} {} {} }}",
                view.pattern(&format!("?thing <{RDF_TYPE}> ?class"), 0),
                Sources::collected()
            ))
            .await?;
        let mut definitions = Self { things: BTreeMap::new(), full: false };
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            let (
                Term::NamedNode(thing),
                Term::NamedNode(class),
                Term::Literal(source),
            ) = (&row["thing"], &row["class"], &row["source"])
            else {
                continue;
            };
            if count == MAX_DEFINITIONS {
                definitions.full = true;
                break;
            }
            count += 1;
            let file = sources.path(source.value());
            for kind in &classes[class] {
                definitions
                    .things
                    .entry(thing.clone())
                    .or_default()
                    .insert((*kind, file.to_owned()));
            }
        }
        Ok(definitions)
    }

    /// The kinds of thing that each class is: the five classes, and the
    /// classes that a collected file states to be below one of them.
    async fn classes(
        view: &RevisionView,
    ) -> Result<BTreeMap<NamedNode, BTreeSet<Kind>>> {
        // bounded: MAX_CLASSES.
        let mut classes: BTreeMap<NamedNode, BTreeSet<Kind>> = Kind::ORDER
            .into_iter()
            .map(|kind| {
                (
                    NamedNode::new_unchecked(kind.class()),
                    BTreeSet::from([kind]),
                )
            })
            .collect();
        let mut above: Vec<NamedNode> = classes.keys().cloned().collect(); // bounded: MAX_CLASSES.
        while !above.is_empty() {
            let values = above
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            let mut rows = view
                .dataset()
                .select(format!(
                    "SELECT DISTINCT ?below ?above WHERE {{ VALUES ?above {{ \
                     {values} }} {} }} ORDER BY ?below ?above",
                    view.pattern(&format!("?below <{SUBCLASS_OF}> ?above"), 0)
                ))
                .await?;
            above.clear();
            while let Some(row) = rows.next().await? {
                let (Term::NamedNode(below), Term::NamedNode(class)) =
                    (&row["below"], &row["above"])
                else {
                    continue;
                };
                if anonymous(below) ||
                    (!classes.contains_key(below) &&
                        classes.len() == MAX_CLASSES)
                {
                    continue;
                }
                let kinds = classes[class].clone();
                let known = classes.entry(below.clone()).or_default();
                let before = known.len();
                known.extend(kinds);
                // A class is read again only when it is a new kind of thing,
                // so a cycle of classes ends.
                if known.len() > before && !above.contains(below) {
                    above.push(below.clone());
                }
            }
        }
        Ok(classes)
    }

    /// Report every thing without a valid EKGID, and every EKGID that is
    /// used for two things.
    pub(super) fn check(&self, project: &NamedNode, issues: &mut Issues) {
        if self.full {
            issues.add(
                Problem::ThingsLeftOut,
                project,
                format!(
                    "the collected files state more than the \
                     {MAX_DEFINITIONS} types of use cases and what they share \
                     that are read; the EKGIDs of the others are not checked"
                ),
            );
        }
        for (thing, definitions) in &self.things {
            let Some((kind, file)) = definitions.first() else {
                continue;
            };
            if anonymous(thing) {
                issues.add_in(
                    Problem::EkgidMissing,
                    thing,
                    file,
                    format!(
                        "{} is a blank node, which has no identifier that \
                         others can use",
                        kind.one()
                    ),
                );
            } else if is_identity(thing) {
                // GraphArch made this identifier, and what made it reports
                // what its source lacks.
            } else if let Err(refusal) = Ekgid::try_new(thing.as_str()) {
                issues.add_in(
                    Problem::EkgidWrong,
                    thing,
                    file,
                    format!(
                        "the identifier {} of {} is no EKGID: {refusal}",
                        thing.as_str(),
                        kind.one()
                    ),
                );
            } else if definitions.len() > 1 {
                let message = Self::duplicate(thing, definitions);
                for (_, file) in definitions {
                    issues.add_in(
                        Problem::EkgidDuplicate,
                        thing,
                        file,
                        message.clone(),
                    );
                }
            }
        }
    }

    /// What says that `ekgid` is used for each of `definitions`.
    fn duplicate(
        ekgid: &NamedNode,
        definitions: &BTreeSet<Definition>,
    ) -> String {
        let mut named: Vec<String> = definitions
            .iter()
            .take(MAX_NAMED)
            .map(|(kind, file)| format!("{} in {file}", kind.one()))
            .collect(); // bounded: MAX_NAMED.
        if definitions.len() > MAX_NAMED {
            named.push(format!("{} more", definitions.len() - MAX_NAMED));
        }
        let last = named.pop().unwrap_or_default();
        format!(
            "the EKGID {} identifies {} things: {} and {last}",
            ekgid.as_str(),
            definitions.len(),
            named.join(", ")
        )
    }
}
