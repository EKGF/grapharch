use {
    super::example::{
        APPLICATION,
        CAPABILITY,
        LENDING,
        LOAN_APPROVAL,
        USE_CASE,
        case,
        node,
        stereotype,
        stereotypes,
    },
    crate::packages::{
        decision::Decision,
        findings::{Contradiction, Finding, RuleOf},
        tree::{Case, Tree},
    },
    grapharch_core::package::Packaging::{
        self,
        Alone,
        WithParentAndAlone,
        WithParentOnly,
    },
};

const PART: &str = "urn:uuid:01942b6e-7c1a-70af-8f7c-fe52bdb7f370";
const AREA: &str = "https://example.org/Area";

/// A tree with a parent of the stereotype `above`, and how a part of it of
/// the stereotype `own` that states `stated` is packaged.
fn below(
    above: Option<&str>,
    own: Option<&str>,
    stated: Option<Packaging>,
) -> Decision {
    let mut tree = Tree { stereotypes: stereotypes(), ..Tree::default() };
    // A stereotype of the repository that states no rule at all.
    tree.stereotypes
        .0
        .insert(node(AREA), stereotype(&[], None, None));
    tree.cases.insert(
        node(LOAN_APPROVAL),
        case(Some(LENDING), above, None, "parent.ttl"),
    );
    let part = case(Some(LOAN_APPROVAL), own, stated, "part.ttl");
    tree.decide(&part)
}

fn decided(packaging: Packaging) -> Decision {
    Decision { packaging, findings: Vec::new() }
}

fn alone_with(finding: Finding) -> Decision {
    Decision { packaging: Alone, findings: vec![finding] }
}

fn contradiction(stated: Packaging, why: Contradiction) -> Decision {
    alone_with(Finding::Contradiction { stated, why })
}

#[test]
fn its_own_packaging_decides_in_each_of_the_three_ways() {
    for way in Packaging::ALL {
        assert_eq!(
            below(Some(USE_CASE), Some(USE_CASE), Some(way)),
            decided(way)
        );
    }
}

#[test]
fn without_its_own_the_default_of_its_stereotype_decides() {
    assert_eq!(
        below(Some(USE_CASE), Some(USE_CASE), None),
        decided(WithParentOnly)
    );
    assert_eq!(
        below(Some(USE_CASE), Some(APPLICATION), None),
        decided(Alone)
    );
    // Its own packaging wins over the default.
    assert_eq!(
        below(
            Some(USE_CASE),
            Some(APPLICATION),
            Some(WithParentAndAlone)
        ),
        decided(WithParentAndAlone)
    );
}

#[test]
fn a_root_is_packaged_alone() {
    let tree = Tree { stereotypes: stereotypes(), ..Tree::default() };
    // The default of a use case is to go with its parent: a default never
    // contradicts.
    assert_eq!(
        tree.decide(&case(None, Some(USE_CASE), None, "root.ttl")),
        decided(Alone)
    );
    assert_eq!(
        tree.decide(&case(
            None,
            Some(USE_CASE),
            Some(Alone),
            "root.ttl"
        )),
        decided(Alone)
    );
    for stated in [WithParentOnly, WithParentAndAlone] {
        assert_eq!(
            tree.decide(&case(
                None,
                Some(USE_CASE),
                Some(stated),
                "root.ttl"
            )),
            contradiction(stated, Contradiction::Root)
        );
    }
}

#[test]
fn a_part_of_a_parent_that_includes_no_parts_is_packaged_alone() {
    // Loan Approval under the capability Lending: its default does not
    // apply, and nothing is reported.
    assert_eq!(
        below(Some(CAPABILITY), Some(USE_CASE), None),
        decided(Alone)
    );
    assert_eq!(
        below(Some(CAPABILITY), Some(USE_CASE), Some(Alone)),
        decided(Alone)
    );
    for stated in [WithParentOnly, WithParentAndAlone] {
        assert_eq!(
            below(Some(CAPABILITY), Some(USE_CASE), Some(stated)),
            contradiction(
                stated,
                Contradiction::ParentIncludesNoParts(node(LOAN_APPROVAL))
            )
        );
    }
}

#[test]
fn a_parent_whose_stereotype_states_no_rule_can_include_parts() {
    for above in [Some(AREA), Some("https://example.org/Unknown"), None] {
        assert_eq!(
            below(above, Some(USE_CASE), None),
            decided(WithParentOnly),
            "{above:?}"
        );
        assert_eq!(
            below(above, Some(USE_CASE), Some(WithParentAndAlone)),
            decided(WithParentAndAlone),
            "{above:?}"
        );
    }
}

#[test]
fn without_packaging_and_without_a_default_it_is_packaged_alone() {
    for own in [Some(AREA), Some("https://example.org/Unknown"), None] {
        assert_eq!(
            below(Some(USE_CASE), own, None),
            alone_with(Finding::Undecided),
            "{own:?}"
        );
    }
    // Under a parent that includes no parts there is nothing to decide.
    assert_eq!(
        below(Some(CAPABILITY), Some(AREA), None),
        decided(Alone)
    );
}

#[test]
fn a_packaging_that_is_not_one_of_the_three_ways_is_reported() {
    let mut twice = case(
        Some(LOAN_APPROVAL),
        Some(USE_CASE),
        Some(Alone),
        "part.ttl",
    );
    twice.stated.insert(Some(WithParentOnly));
    let mut wrong = case(
        Some(LOAN_APPROVAL),
        Some(USE_CASE),
        None,
        "part.ttl",
    );
    wrong.stated.insert(None);
    let tree = Tree { stereotypes: stereotypes(), ..Tree::default() };
    for case in [twice, wrong] {
        assert_eq!(
            tree.decide(&case),
            alone_with(Finding::InvalidPackaging)
        );
    }
}

#[test]
fn a_part_of_several_parents_is_included_by_none() {
    let several = |stated| {
        let mut case = case(
            Some(LOAN_APPROVAL),
            Some(USE_CASE),
            stated,
            "part.ttl",
        );
        case.parents.insert(node(LENDING));
        case
    };
    let tree = Tree { stereotypes: stereotypes(), ..Tree::default() };
    assert_eq!(tree.decide(&several(None)), decided(Alone));
    assert_eq!(
        tree.decide(&several(Some(WithParentOnly))),
        contradiction(WithParentOnly, Contradiction::SeveralParents)
    );
}

#[test]
fn an_included_part_must_be_in_the_repository_of_its_parent() {
    let tree = Tree { stereotypes: stereotypes(), ..Tree::default() };
    let elsewhere = |packaging| {
        alone_with(Finding::ParentElsewhere {
            parent: node(LOAN_APPROVAL),
            packaging,
        })
    };
    let part = |own, stated| -> Case {
        case(Some(LOAN_APPROVAL), own, stated, "part.ttl")
    };
    // By default, and because it says so.
    assert_eq!(
        tree.decide(&part(Some(USE_CASE), None)),
        elsewhere(WithParentOnly)
    );
    assert_eq!(
        tree.decide(&part(Some(APPLICATION), Some(WithParentAndAlone))),
        elsewhere(WithParentAndAlone)
    );
    // A part that is packaged alone needs no parent here.
    assert_eq!(
        tree.decide(&part(Some(APPLICATION), None)),
        decided(Alone)
    );
    assert_eq!(
        tree.decide(&part(Some(USE_CASE), Some(Alone))),
        decided(Alone)
    );
    assert_eq!(
        tree.decide(&part(None, None)),
        alone_with(Finding::Undecided)
    );
}

#[test]
fn stereotypes_that_disagree_include_nothing_and_give_no_default() {
    let mut tree = Tree { stereotypes: stereotypes(), ..Tree::default() };
    tree.stereotypes.0.insert(
        node("https://example.org/SharedService"),
        stereotype(&[USE_CASE, CAPABILITY], None, None),
    );
    let shared = Some("https://example.org/SharedService");
    tree.cases.insert(
        node(LOAN_APPROVAL),
        case(Some(LENDING), shared, None, "parent.ttl"),
    );
    let disagree = Finding::RulesDisagree(RuleOf::Parent(node(LOAN_APPROVAL)));
    assert_eq!(
        tree.decide(&case(
            Some(LOAN_APPROVAL),
            Some(USE_CASE),
            None,
            "part.ttl"
        )),
        alone_with(disagree.clone())
    );
    assert_eq!(
        tree.decide(&case(
            Some(LOAN_APPROVAL),
            Some(USE_CASE),
            Some(WithParentOnly),
            "part.ttl"
        )),
        Decision {
            packaging: Alone,
            findings:  vec![
                Finding::Contradiction {
                    stated: WithParentOnly,
                    why:    Contradiction::ParentIncludesNoParts(node(
                        LOAN_APPROVAL
                    )),
                },
                disagree,
            ],
        }
    );
    // Its own stereotypes disagree about the default.
    tree.cases.insert(
        node(LOAN_APPROVAL),
        case(Some(LENDING), Some(USE_CASE), None, "parent.ttl"),
    );
    assert_eq!(
        tree.decide(&case(
            Some(LOAN_APPROVAL),
            shared,
            None,
            "part.ttl"
        )),
        alone_with(Finding::RulesDisagree(RuleOf::Itself))
    );
    let _ = PART;
}
