//! The packaging rules of the stereotypes. A stereotype that states no rule
//! has that of the stereotypes it is a kind of: the nearest stated value
//! counts.
use {
    grapharch_core::package::Packaging,
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// What one stereotype states itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Stereotype {
    /// The stereotypes it is a kind of.
    pub(super) kinds_of:          BTreeSet<NamedNode>,
    /// Whether a use case with it can include parts. A value that is no
    /// boolean is `None`.
    pub(super) can_include_parts: BTreeSet<Option<bool>>,
    /// How a use case with it is packaged when it does not say so. A value
    /// that is none of the three ways is `None`.
    pub(super) default_packaging: BTreeSet<Option<Packaging>>,
}

/// The value of a rule for some stereotypes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rule<T> {
    /// No stereotype states it, nor one that they are a kind of.
    Unstated,
    /// The one nearest value.
    Stated(T),
    /// The nearest values differ, or one is no value of the rule.
    Disagree,
}

/// The stereotypes that the collected files describe.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Stereotypes(
    // bounded: the stereotypes of the facts one build reads.
    pub(super) BTreeMap<NamedNode, Stereotype>,
);

impl Stereotypes {
    /// Whether a use case with `stereotypes` can include parts.
    pub(super) fn can_include_parts(
        &self,
        stereotypes: &BTreeSet<NamedNode>,
    ) -> Rule<bool> {
        self.nearest(stereotypes, |stereotype| {
            stereotype.can_include_parts.clone()
        })
    }

    /// How a use case with `stereotypes` is packaged when it does not say so
    /// itself.
    pub(super) fn default_packaging(
        &self,
        stereotypes: &BTreeSet<NamedNode>,
    ) -> Rule<Packaging> {
        self.nearest(stereotypes, |stereotype| {
            stereotype.default_packaging.clone()
        })
    }

    /// The stereotypes from `starts` upwards, each with those above it.
    fn above(&self, starts: &BTreeSet<NamedNode>) -> BTreeSet<NamedNode> {
        let mut found = BTreeSet::new(); // bounded: the stereotypes.
        let mut waiting: Vec<&NamedNode> = starts.iter().collect(); // bounded: the stereotypes.
        while let Some(stereotype) = waiting.pop() {
            if found.insert(stereotype.clone()) &&
                let Some(stated) = self.0.get(stereotype)
            {
                waiting.extend(&stated.kinds_of);
            }
        }
        found
    }

    /// The nearest stated value of a rule, which `values` reads from one
    /// stereotype: a value that is no value of the rule is `None`.
    fn nearest<T: Copy + Ord>(
        &self,
        stereotypes: &BTreeSet<NamedNode>,
        values: impl Fn(&Stereotype) -> BTreeSet<Option<T>>,
    ) -> Rule<T> {
        // bounded: the stereotypes, here and below.
        let stating: BTreeMap<NamedNode, BTreeSet<Option<T>>> = self
            .above(stereotypes)
            .into_iter()
            .filter_map(|stereotype| {
                let stated = values(self.0.get(&stereotype)?);
                (!stated.is_empty()).then_some((stereotype, stated))
            })
            .collect();
        // A stereotype that states the rule hides every one above it.
        let hidden: BTreeSet<NamedNode> = stating
            .keys()
            .flat_map(|stereotype| {
                let own = self
                    .0
                    .get(stereotype)
                    .map(|stated| stated.kinds_of.clone())
                    .unwrap_or_default();
                let mut above = self.above(&own);
                above.remove(stereotype);
                above
            })
            .collect();
        let nearest: BTreeSet<Option<T>> = stating
            .iter()
            .filter(|(stereotype, _)| !hidden.contains(*stereotype))
            .flat_map(|(_, stated)| stated.iter().copied())
            .collect();
        let mut nearest = nearest.into_iter();
        match (nearest.next(), nearest.next()) {
            (None, _) if stating.is_empty() => Rule::Unstated,
            (Some(Some(value)), None) => Rule::Stated(value),
            // Several values, a value that is none, or stereotypes that
            // are kinds of each other and so hide each other.
            _ => Rule::Disagree,
        }
    }
}
