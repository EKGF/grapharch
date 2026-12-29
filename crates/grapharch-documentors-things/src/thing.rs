//! Instances that are stated to be the same are one thing.
use {
    super::instance::Instance,
    grapharch_core::limits::THING_NAMES,
    oxrdf::NamedNode,
    std::{
        cmp::Reverse,
        collections::{BTreeMap, HashMap},
    },
};

/// One thing, whatever the number of its IRIs.
#[derive(Clone, Debug)]
pub(crate) struct Thing {
    /// The instance that states the most, which gives the page its address.
    pub(crate) main:   Instance,
    /// The other instances that state something `main` does not.
    // bounded: THING_NAMES.
    pub(crate) others: Vec<Instance>,
    /// The other IRIs, which only name the thing.
    // bounded: THING_NAMES.
    pub(crate) names: Vec<NamedNode>,
}

impl Thing {
    /// The things that `instances`, which are in IRI order, are together.
    /// More than [`THING_NAMES`] instances of one thing stay apart: no page
    /// has room for them.
    pub(crate) fn group(instances: Vec<Instance>) -> Vec<Self> {
        let places: HashMap<NamedNode, usize> = instances
            .iter()
            .enumerate()
            .map(|(place, instance)| (instance.iri.clone(), place))
            .collect(); // bounded: the instances.
        let mut same = Same((0..instances.len()).collect());
        for (place, instance) in instances.iter().enumerate() {
            for other in &instance.same {
                if let Some(other) = places.get(other) {
                    same.unite(place, *other);
                }
            }
        }
        // bounded: the instances.
        let mut groups: BTreeMap<usize, Vec<Instance>> = BTreeMap::new();
        for (place, instance) in instances.into_iter().enumerate() {
            groups.entry(same.first(place)).or_default().push(instance);
        }
        groups
            .into_values()
            .flat_map(|group| {
                if group.len() > THING_NAMES {
                    group.into_iter().map(|one| Self::of(vec![one])).collect()
                } else {
                    vec![Self::of(group)]
                }
            })
            .collect()
    }

    fn of(mut group: Vec<Instance>) -> Self {
        let main = group
            .iter()
            .enumerate()
            .max_by_key(|(place, instance)| {
                (instance.weight(), Reverse(*place))
            })
            .map(|(place, _)| place)
            .expect("a group has an instance");
        let main = group.remove(main);
        let (names, others): (Vec<_>, Vec<_>) = group
            .into_iter()
            .partition(|instance| instance.only_names(&main));
        Self {
            main,
            others,
            names: names.into_iter().map(|name| name.iri).collect(),
        }
    }

    /// Every IRI of the thing, the one of its page first.
    pub(crate) fn iris(&self) -> impl Iterator<Item = &NamedNode> {
        std::iter::once(&self.main.iri)
            .chain(self.others.iter().map(|other| &other.iri))
            .chain(&self.names)
    }

    /// The instances that state something, the main one first.
    pub(crate) fn instances(&self) -> impl Iterator<Item = &Instance> {
        std::iter::once(&self.main).chain(&self.others)
    }

    /// The instance at `order`.
    pub(crate) fn instance(&self, order: usize) -> &Instance {
        self.instances()
            .nth(order)
            .expect("the thing has the instance")
    }

    /// The label that any of its instances has, the main one first.
    pub(crate) fn label(&self) -> Option<&str> {
        self.instances().find_map(|instance| instance.name.label())
    }

    /// The label, or else what the main instance is best known by.
    pub(crate) fn name(&self) -> Option<String> {
        self.label()
            .map(str::to_owned)
            .or_else(|| self.main.name.of(&self.main.iri))
    }

    /// The classes of all its instances, which may repeat.
    pub(crate) fn classes(&self) -> impl Iterator<Item = &NamedNode> {
        self.main
            .classes
            .iter()
            .chain(self.others.iter().flat_map(|other| &other.classes))
    }
}

/// Which instances are the same, each leading to an earlier one.
struct Same(Vec<usize>); // bounded: the instances.

impl Same {
    /// The first instance that is the same as the one at `place`.
    fn first(&mut self, mut place: usize) -> usize {
        while self.0[place] != place {
            self.0[place] = self.0[self.0[place]];
            place = self.0[place];
        }
        place
    }

    fn unite(&mut self, left: usize, right: usize) {
        let (left, right) = (self.first(left), self.first(right));
        self.0[left.max(right)] = left.min(right);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use {super::*, grapharch_core::resource_name::ResourceName};

    pub(crate) fn instance(
        name: &str,
        class: &str,
        facts: usize,
        same: &[&str],
    ) -> Instance {
        let node = |name: &str| {
            NamedNode::new_unchecked(format!("https://harbour.example/{name}"))
        };
        Instance {
            iri: node(name),
            classes: (!class.is_empty())
                .then(|| node(class))
                .into_iter()
                .collect(),
            name: ResourceName::default(),
            same: same.iter().map(|name| node(name)).collect(),
            facts,
            files: vec!["ships.ttl".into()],
        }
    }

    #[test]
    fn what_only_names_a_thing_shares_its_page() {
        let things = Thing::group(vec![
            instance("anna", "Ship", 0, &["imo-1"]),
            instance("bo", "Ship", 1, &[]),
            instance("callsign-a", "", 1, &["anna"]),
            instance("imo-1", "Ship", 3, &["elsewhere"]),
            instance("mmsi-1", "Vessel", 0, &["imo-1"]),
        ]);
        assert_eq!(things.len(), 2);
        let anna = &things[0];
        assert!(anna.main.iri.as_str().ends_with("imo-1"));
        assert_eq!(anna.names.len(), 1);
        assert!(anna.names[0].as_str().ends_with("anna"));
        // Another label or class is something of its own.
        assert_eq!(anna.others.len(), 2);
        assert_eq!(anna.iris().count(), 4);
        assert_eq!(things[1].iris().count(), 1);
    }

    #[test]
    fn too_many_names_stay_apart() {
        let hub = "n0000";
        let many = (0..=THING_NAMES)
            .map(|number| instance(&format!("n{number:04}"), "Ship", 0, &[hub]))
            .collect();
        assert_eq!(Thing::group(many).len(), THING_NAMES + 1);
    }
}
