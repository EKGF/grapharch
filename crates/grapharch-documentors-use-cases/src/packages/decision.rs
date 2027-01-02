//! How one use case is packaged. The rules apply in this order: a root is
//! packaged alone; so is a use case whose parent cannot include parts;
//! otherwise its own packaging decides, and without one the default of its
//! stereotype.
use {
    super::{
        findings::{Contradiction, Finding, RuleOf},
        stereotypes::Rule,
        tree::{Case, Tree},
    },
    grapharch_core::package::Packaging,
    oxrdf::NamedNode,
};

/// How a use case is packaged, and what is wrong with what says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Decision {
    pub(super) packaging: Packaging,
    // bounded: at most two findings of one use case.
    pub(super) findings:  Vec<Finding>,
}

impl Decision {
    fn alone(findings: Vec<Finding>) -> Self {
        Self { packaging: Packaging::Alone, findings }
    }

    /// Alone, because a parent cannot include `case` as it asks.
    fn contradicted(stated: Option<Packaging>, why: Contradiction) -> Self {
        Self::alone(
            stated
                .filter(|stated| stated.with_parent())
                .map(|stated| Finding::Contradiction { stated, why })
                .into_iter()
                .collect(), // bounded: one finding.
        )
    }
}

impl Tree {
    /// How `case` is packaged.
    pub(super) fn decide(&self, case: &Case) -> Decision {
        let mut stated = case.stated.iter();
        let stated = match (stated.next(), stated.next()) {
            (None, _) => None,
            (Some(Some(stated)), None) => Some(*stated),
            _ => return Decision::alone(vec![Finding::InvalidPackaging]),
        };
        let mut parents = case.parents.iter();
        let parent = match (parents.next(), parents.next()) {
            (None, _) => {
                return Decision::contradicted(stated, Contradiction::Root);
            },
            (Some(parent), None) => parent,
            _ => {
                return Decision::contradicted(
                    stated,
                    Contradiction::SeveralParents,
                );
            },
        };
        let Some(above) = self.cases.get(parent) else {
            return self.below_unknown(case, stated, parent);
        };
        match self.stereotypes.can_include_parts(&above.stereotypes) {
            // A stereotype that states no rule can include parts.
            Rule::Stated(true) | Rule::Unstated => {},
            Rule::Stated(false) => {
                return Decision::contradicted(
                    stated,
                    Contradiction::ParentIncludesNoParts(parent.clone()),
                );
            },
            Rule::Disagree => {
                let mut decision = Decision::contradicted(
                    stated,
                    Contradiction::ParentIncludesNoParts(parent.clone()),
                );
                decision
                    .findings
                    .push(Finding::RulesDisagree(RuleOf::Parent(
                        parent.clone(),
                    )));
                return decision;
            },
        }
        match stated {
            Some(packaging) => Decision { packaging, findings: Vec::new() },
            None => self.by_default(case),
        }
    }

    /// The default of the stereotype of `case`. Without one the ontology
    /// does not say how the use case is packaged: it is then packaged
    /// alone, which never puts its files in a package of another use case.
    fn by_default(&self, case: &Case) -> Decision {
        match self.stereotypes.default_packaging(&case.stereotypes) {
            Rule::Stated(packaging) => {
                Decision { packaging, findings: Vec::new() }
            },
            Rule::Unstated => Decision::alone(vec![Finding::Undecided]),
            Rule::Disagree => {
                Decision::alone(vec![Finding::RulesDisagree(RuleOf::Itself)])
            },
        }
    }

    /// A use case whose parent no collected file defines: an included part
    /// must be in the repository of its parent, so it is packaged alone.
    fn below_unknown(
        &self,
        case: &Case,
        stated: Option<Packaging>,
        parent: &NamedNode,
    ) -> Decision {
        let wanted = match stated {
            Some(packaging) => Decision { packaging, findings: Vec::new() },
            None => self.by_default(case),
        };
        if wanted.packaging.with_parent() {
            Decision::alone(vec![Finding::ParentElsewhere {
                parent:    parent.clone(),
                packaging: wanted.packaging,
            }])
        } else {
            wanted
        }
    }
}
