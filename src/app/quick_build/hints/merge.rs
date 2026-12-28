//! Which of the stated values count. The decision depends on the statements
//! alone, so the build that reads them first and the graph that records
//! them agree.
use {
    super::{
        super::imported::ToolRules,
        files::HintPlace,
        rules::{Rule, Subjects},
        statement::{HintStatement, Specificity},
        uncollected::Uncollected,
    },
    grapharch_core::site_issue::SiteIssue,
    oxrdf::{NamedNode, Quad, Term},
    std::collections::{BTreeMap, BTreeSet},
};

/// The statements that count, and what was wrong with the others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Merged {
    // bounded: the statements of the resources that refine one website.
    statements:        Vec<HintStatement>,
    pub(super) issues: Vec<SiteIssue>,
}

/// The resources of the inferred publication.
#[derive(Clone, Copy)]
pub(in crate::app::quick_build) struct Publication<'a> {
    pub(in crate::app::quick_build) project: &'a NamedNode,
    pub(in crate::app::quick_build) target:  &'a NamedNode,
    pub(in crate::app::quick_build) profile: &'a NamedNode,
}

impl Merged {
    /// Decide between `statements`. `targeted` says that one of them comes
    /// from a project with a website target, which may also say how that
    /// website is collected. `tool` says what another tool decides, when
    /// one configures the website.
    pub(super) fn decide(
        statements: Vec<HintStatement>,
        targeted: bool,
        tool: Option<&ToolRules>,
    ) -> Self {
        let mut merged = Self::default();
        let mut stated: BTreeMap<NamedNode, Vec<HintStatement>> =
            BTreeMap::new();
        for statement in statements {
            let rule = Rule::of(&statement.property);
            // What a resource of the specifications too states can be about
            // them, and is then no mistake.
            let shared = statement.shared && rule.is_shared();
            if !shared &&
                rule.needs_a_target() &&
                let Some(decided) = tool
                    .map(|tool| tool.content.as_str())
                    .or(targeted.then_some(
                        "the website is made from the whole directory; leave \
                         files out with ga:excludeSourcePath or \
                         ga:excludeSourcePattern",
                    ))
            {
                merged.refuse(&statement, decided);
                continue;
            }
            if rule.is_of_the_reference() &&
                let Some(tool) = tool
            {
                merged.refuse(&statement, &tool.generated);
                continue;
            }
            if statement.place == HintPlace::Elsewhere && !rule.describes() {
                // The definitions of a publication are read where they are
                // selected, and are no attempt to refine the website.
                if !rule.is_defining() && !shared {
                    merged.refuse(
                        &statement,
                        "it counts only in the project's own definitions: \
                         state it in .grapharch/grapharch.ttl, or name this \
                         file there with ga:definitions",
                    );
                }
                continue;
            }
            if rule.is_of_a_specification() {
                if !shared {
                    merged.refuse(
                        &statement,
                        "a website does not use it; it belongs on the \
                         ga:Target of a specification",
                    );
                }
                continue;
            }
            if rule.needs_a_target() {
                if !shared {
                    merged.refuse(
                        &statement,
                        "it needs a project with a website target; without \
                         one, the website is made from the whole directory",
                    );
                }
                continue;
            }
            stated
                .entry(statement.property.clone())
                .or_default()
                .push(statement);
        }
        for (_, values) in stated {
            merged.choose(values);
        }
        merged
    }

    /// Keep the values of one property that count.
    fn choose(&mut self, mut values: Vec<HintStatement>) {
        let most = values
            .iter()
            .map(|value| value.specificity)
            .max()
            .unwrap_or(Specificity::Project);
        values.retain(|value| value.specificity == most);
        values.sort_by(|a, b| {
            (a.place, &a.file, a.node.as_str()).cmp(&(
                b.place,
                &b.file,
                b.node.as_str(),
            ))
        });
        let rule = values.first().map(|value| Rule::of(&value.property));
        if rule.is_none_or(Rule::is_additive) {
            for value in values {
                if !self.statements.iter().any(|kept| {
                    kept.property == value.property && kept.value == value.value
                }) {
                    self.statements.push(value);
                }
            }
            return;
        }
        let first = (values[0].file.clone(), values[0].node.clone());
        let (kept, others): (Vec<_>, Vec<_>) =
            values.into_iter().partition(|value| {
                (&value.file, &value.node) == (&first.0, &first.1)
            });
        for other in others {
            if kept.iter().any(|value| value.value == other.value) {
                continue;
            }
            let chosen = &kept[0];
            self.refuse(
                &other,
                &format!(
                    "{} is used, which {} states",
                    Self::shown(&chosen.value),
                    chosen.file
                ),
            );
        }
        self.statements.extend(kept);
    }

    fn refuse(&mut self, statement: &HintStatement, reason: &str) {
        self.issues.push(SiteIssue::UnusableHint {
            file:     statement.file.clone(),
            property: Rule::of(&statement.property).name(),
            reason:   format!(
                "{reason} (its value is {})",
                Self::shown(&statement.value)
            ),
        });
    }

    /// `value` as a message shows it.
    pub(super) fn shown(value: &Term) -> String {
        match value {
            Term::NamedNode(node)
                if node.as_str().starts_with("urn:grapharch:skolem:") =>
            {
                "a resource without an IRI".to_owned()
            },
            Term::Literal(literal) => format!("{:?}", literal.value()),
            other => other.to_string(),
        }
    }

    /// The files that a statement in use comes from, in order.
    pub(super) fn files(&self) -> impl Iterator<Item = &str> {
        let files: BTreeSet<&str> = self
            .statements
            .iter()
            .map(|statement| statement.file.as_str())
            .collect(); // bounded: `self.statements`.
        files.into_iter()
    }

    /// The file of a statement in use that has `property`.
    pub(super) fn file(&self, property: &NamedNode) -> Option<&str> {
        self.statements
            .iter()
            .find(|statement| statement.property == *property)
            .map(|statement| statement.file.as_str())
    }

    /// Whether one of the statements in use has `property`.
    pub(super) fn states(&self, property: &NamedNode) -> bool {
        self.file(property).is_some()
    }

    /// Whether a statement in use gives `property` the value `value`.
    pub(super) fn has(&self, property: &NamedNode, value: &Term) -> bool {
        self.values(property).any(|(stated, _)| stated == value)
    }

    /// The values that the statements in use give `property`, each with its
    /// file.
    pub(super) fn values(
        &self,
        property: &NamedNode,
    ) -> impl Iterator<Item = (&Term, &str)> {
        self.statements
            .iter()
            .filter(move |statement| statement.property == *property)
            .map(|statement| (&statement.value, statement.file.as_str()))
    }

    /// The properties that hints decide alone, so that no value of the tool
    /// that configures the website counts beside theirs.
    pub(super) fn replaced(&self) -> BTreeSet<NamedNode> {
        self.statements
            .iter()
            .filter(|statement| {
                let rule = Rule::of(&statement.property);
                !rule.is_additive() &&
                    (!rule.is_defining() || rule.is_address())
            })
            .map(|statement| statement.property.clone())
            .collect() // bounded: `self.statements`.
    }

    /// The statements in use that leave out sources.
    pub(super) fn exclusions(&self) -> Vec<HintStatement> {
        self.statements
            .iter()
            .filter(|statement| {
                Rule::of(&statement.property).exclusion().is_some()
            })
            .cloned()
            .collect() // bounded: `self.statements`.
    }

    /// The value of `property` in use, of a property that has one.
    pub(super) fn value(&self, property: &NamedNode) -> Option<&Term> {
        self.statements
            .iter()
            .find(|statement| statement.property == *property)
            .map(|statement| &statement.value)
    }

    /// Every statement in use, about the one resource `node`.
    pub(super) fn about(&self, node: &NamedNode) -> Vec<Quad> {
        self.statements
            .iter()
            .map(|statement| Self::quad(node, statement))
            .collect() // bounded: `self.statements`.
    }

    /// The statements in use, each about the resource of `publication` that
    /// a renderer reads it from.
    pub(super) fn refining(
        &self,
        publication: Publication<'_>,
        uncollected: &Uncollected,
    ) -> Vec<Quad> {
        let mut quads = Vec::new(); // bounded: two for each statement.
        for statement in &self.statements {
            let rule = Rule::of(&statement.property);
            if rule.is_defining() ||
                rule.is_title() ||
                uncollected.contains(&statement.value)
            {
                continue;
            }
            let Subjects { project, target, profile } = rule.subjects();
            for (applies, subject) in [
                (project, publication.project),
                (target, publication.target),
                (profile, publication.profile),
            ] {
                if applies {
                    quads.push(Self::quad(subject, statement));
                }
            }
        }
        quads
    }

    fn quad(subject: &NamedNode, statement: &HintStatement) -> Quad {
        Quad::new(
            subject.clone(),
            statement.property.clone(),
            statement.value.clone(),
            oxrdf::GraphName::DefaultGraph,
        )
    }
}

#[cfg(test)]
mod tests;
