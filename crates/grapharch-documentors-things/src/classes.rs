//! The classes of things: each has a page that lists its things.
use {
    super::{instance::NAMED_INDIVIDUAL, thing::Thing},
    anyhow::Result,
    grapharch_core::view::RevisionView,
    oxrdf::{NamedNode, Term},
    std::collections::{BTreeMap, HashMap, HashSet},
};

const SUBCLASS_OF: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";

/// The broader classes that the RDF files state for each class.
#[derive(Default)]
pub(crate) struct Broader(
    // bounded: the collected class hierarchy.
    HashMap<NamedNode, Vec<NamedNode>>,
);

impl Broader {
    pub(crate) async fn read(view: &RevisionView) -> Result<Self> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?class ?broader WHERE {{ {} \
                 FILTER(isIRI(?class) && isIRI(?broader)) }}",
                view.pattern(&format!("?class <{SUBCLASS_OF}> ?broader"), 0)
            ))
            .await?;
        let mut broader = Self::default();
        while let Some(row) = rows.next().await? {
            if let (Term::NamedNode(class), Term::NamedNode(above)) =
                (&row["class"], &row["broader"])
            {
                broader.add(class, above);
            }
        }
        Ok(broader)
    }

    fn add(&mut self, class: &NamedNode, above: &NamedNode) {
        self.0.entry(class.clone()).or_default().push(above.clone());
    }

    /// `class` and every class above it.
    pub(crate) fn with(&self, class: &NamedNode) -> HashSet<NamedNode> {
        // bounded: the class hierarchy.
        let mut found = HashSet::from([class.clone()]);
        let mut open = vec![class.clone()];
        while let Some(class) = open.pop() {
            for above in self.0.get(&class).into_iter().flatten() {
                if found.insert(above.clone()) {
                    open.push(above.clone());
                }
            }
        }
        found
    }

    /// The classes of `thing` in IRI order, without those that another of
    /// its classes is a kind of.
    fn narrowest(&self, thing: &Thing) -> Vec<NamedNode> {
        // bounded: the types one thing states.
        let mut classes: Vec<NamedNode> = thing.classes().cloned().collect();
        classes.sort();
        classes.dedup();
        if classes.len() < 2 {
            return classes;
        }
        let above: Vec<_> =
            classes.iter().map(|class| self.with(class)).collect();
        classes
            .iter()
            .enumerate()
            .filter(|(place, class)| {
                !classes.iter().zip(&above).any(|(other, above_other)| {
                    other != *class &&
                        above_other.contains(*class) &&
                        // Of classes that are the same, all count.
                        !above[*place].contains(other)
                })
            })
            .map(|(_, class)| class.clone())
            .collect()
    }
}

/// One class and its things, by their place among all things.
#[derive(Debug)]
pub(crate) struct Class {
    pub(crate) iri:    NamedNode,
    /// The things whose address is beneath that of the class.
    // bounded: the things.
    pub(crate) own: Vec<usize>,
    /// Those and the things that have another class as well.
    // bounded: the things.
    pub(crate) listed: Vec<usize>,
}

impl Class {
    /// The classes of `things`, in IRI order. A thing is beneath the first
    /// of its narrowest classes, and on the list of each of them.
    pub(crate) fn of(things: &[Thing], broader: &Broader) -> Vec<Self> {
        // bounded: the classes.
        let mut classes: BTreeMap<NamedNode, Self> = BTreeMap::new();
        for (place, thing) in things.iter().enumerate() {
            let mut narrowest = broader.narrowest(thing);
            if narrowest.is_empty() {
                narrowest.push(NamedNode::new_unchecked(NAMED_INDIVIDUAL));
            }
            for (rank, iri) in narrowest.into_iter().enumerate() {
                let class = classes.entry(iri).or_insert_with_key(|iri| {
                    Self {
                        iri:    iri.clone(),
                        own:    Vec::new(),
                        listed: Vec::new(),
                    }
                });
                class.listed.push(place);
                if rank == 0 {
                    class.own.push(place);
                }
            }
        }
        classes.into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use {
        super::{super::thing::tests::instance, *},
        std::slice,
    };

    fn class(name: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("https://harbour.example/{name}"))
    }

    #[test]
    fn a_thing_is_beneath_its_narrowest_class() {
        let mut broader = Broader::default();
        broader.add(&class("Tug"), &class("Ship"));
        broader.add(&class("Ship"), &class("Asset"));
        broader.add(&class("Asset"), &class("Asset"));
        let mut anna = instance("anna", "Asset", 1, &[]);
        anna.classes.extend([class("Prize"), class("Tug")]);
        let things = Thing::group(vec![anna, instance("loose", "", 1, &[])]);
        let classes = Class::of(&things, &broader);
        let found: Vec<_> = classes
            .iter()
            .map(|class| {
                (
                    class.iri.as_str().rsplit(['/', '#']).next().unwrap(),
                    class.own.len(),
                    class.listed.len(),
                )
            })
            .collect();
        assert_eq!(found, [
            ("NamedIndividual", 1, 1),
            ("Prize", 1, 1),
            ("Tug", 0, 1),
        ]);
    }

    #[test]
    fn classes_that_are_the_same_both_count() {
        let mut broader = Broader::default();
        broader.add(&class("Ship"), &class("Vessel"));
        broader.add(&class("Vessel"), &class("Ship"));
        let mut anna = instance("anna", "Ship", 1, &[]);
        anna.classes.push(class("Vessel"));
        let things = Thing::group(vec![anna]);
        assert_eq!(broader.narrowest(&things[0]).len(), 2);
        assert_eq!(
            Class::of(slice::from_ref(&things[0]), &broader).len(),
            2
        );
    }
}
