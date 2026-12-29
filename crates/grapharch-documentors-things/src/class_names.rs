//! What the classes of things are called.
use {
    super::{instance::NAMED_INDIVIDUAL, plan::title, thing::Thing},
    anyhow::Result,
    grapharch_core::{resource_name::ResourceName, view::RevisionView},
    grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
    oxrdf::NamedNode,
    std::collections::{BTreeMap, HashMap, hash_map::Entry},
};

/// The name of each class that a thing states.
#[derive(Default)]
pub(crate) struct ClassNames(
    // bounded: the classes of the things.
    HashMap<NamedNode, ResourceName>,
);

impl ClassNames {
    pub(crate) async fn read(
        view: &RevisionView,
        things: &[Thing],
    ) -> Result<Self> {
        let mut names = Self::default();
        for class in things.iter().flat_map(Thing::classes) {
            if let Entry::Vacant(name) = names.0.entry(class.clone()) {
                name.insert(ResourceName::read(view, class).await?);
            }
        }
        Ok(names)
    }

    /// The title of the page that lists the things of `class`.
    pub(crate) fn title(
        &self,
        class: &NamedNode,
        prefixes: &BTreeMap<String, String>,
    ) -> String {
        if class.as_str() == NAMED_INDIVIDUAL {
            return "Named individual".to_owned();
        }
        let label = self.0.get(class).and_then(ResourceName::label);
        title(label.map(str::to_owned), class, prefixes)
    }

    /// The text of links to each class: its label, or else its IRI with a
    /// prefix, or else, for an IRI without one, the name in it.
    pub(crate) fn links(
        &self,
        prefixes: &BTreeMap<String, String>,
    ) -> impl Iterator<Item = (NamedNode, String)> {
        self.0.iter().map(|(class, name)| {
            let known = name.label().is_some() ||
                AnnotatedTermDocumentor::compacted(prefixes, class) !=
                    class.as_str();
            let name = if known {
                name.label().map(str::to_owned)
            } else {
                name.of(class)
            };
            (class.clone(), title(name, class, prefixes))
        })
    }
}

#[cfg(test)]
mod tests {
    use {super::*, grapharch_core::resource_name::LABELS, oxrdf::Literal};

    #[test]
    fn a_link_to_a_class_has_a_name() {
        let class = NamedNode::new_unchecked;
        let mut tug = ResourceName::default();
        tug.observe(
            &class(LABELS[1]),
            &Literal::new_simple_literal("tug").into(),
        );
        let names = ClassNames(HashMap::from([
            (class("https://harbour.example/v#Tug"), tug),
            (
                class("https://harbour.example/v#Quay"),
                ResourceName::default(),
            ),
            (
                class("https://elsewhere.example/HarbourMaster"),
                ResourceName::default(),
            ),
        ]));
        let prefixes = BTreeMap::from([(
            "https://harbour.example/v#".to_owned(),
            "v".to_owned(),
        )]);
        let mut links: Vec<_> =
            names.links(&prefixes).map(|(_, name)| name).collect();
        links.sort();
        assert_eq!(links, ["Harbour Master", "tug", "v:Quay"]);
    }
}
