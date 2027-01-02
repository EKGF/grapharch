use {
    super::example::{CAPABILITY, USE_CASE, node, stereotype, stereotypes},
    crate::packages::stereotypes::{Rule, Stereotype, Stereotypes},
    grapharch_core::package::Packaging,
    std::collections::BTreeSet,
};

const REPORT: &str = "https://example.org/RegulatoryReport";
const SHARED: &str = "https://example.org/SharedService";

fn of(stereotypes: &[&str]) -> BTreeSet<oxrdf::NamedNode> {
    stereotypes.iter().map(|iri| node(iri)).collect()
}

fn with(added: &[(&str, Stereotype)]) -> Stereotypes {
    let mut all = stereotypes();
    for (iri, rules) in added {
        all.0.insert(node(iri), rules.clone());
    }
    all
}

#[test]
fn a_stereotype_has_the_rules_it_states() {
    let all = stereotypes();
    assert_eq!(
        all.can_include_parts(&of(&[USE_CASE])),
        Rule::Stated(true)
    );
    assert_eq!(
        all.can_include_parts(&of(&[CAPABILITY])),
        Rule::Stated(false)
    );
    assert_eq!(
        all.default_packaging(&of(&[USE_CASE])),
        Rule::Stated(Packaging::WithParentOnly)
    );
}

#[test]
fn a_stereotype_that_states_no_rule_has_that_of_what_it_is_a_kind_of() {
    let all = with(&[(REPORT, stereotype(&[USE_CASE], None, None))]);
    assert_eq!(
        all.can_include_parts(&of(&[REPORT])),
        Rule::Stated(true)
    );
    assert_eq!(
        all.default_packaging(&of(&[REPORT])),
        Rule::Stated(Packaging::WithParentOnly)
    );
}

#[test]
fn its_own_value_hides_the_values_above_it() {
    let all = with(&[
        (
            REPORT,
            stereotype(&[USE_CASE], Some(false), Some(Packaging::Alone)),
        ),
        // Everything below the report has the rules of the report.
        (
            "https://example.org/QuarterlyReport",
            stereotype(&[REPORT], None, None),
        ),
    ]);
    for stereotype in [REPORT, "https://example.org/QuarterlyReport"] {
        assert_eq!(
            all.can_include_parts(&of(&[stereotype])),
            Rule::Stated(false)
        );
        assert_eq!(
            all.default_packaging(&of(&[stereotype])),
            Rule::Stated(Packaging::Alone)
        );
    }
}

#[test]
fn without_a_value_anywhere_a_rule_is_not_stated() {
    let all = with(&[
        (
            "https://example.org/Area",
            stereotype(&[], None, None),
        ),
        (
            "https://example.org/Zone",
            stereotype(&["https://example.org/Area"], None, None),
        ),
    ]);
    for stereotypes in [
        of(&["https://example.org/Zone"]),
        // A stereotype that no collected file describes, and none at all.
        of(&["https://example.org/Unknown"]),
        of(&[]),
    ] {
        assert_eq!(
            all.can_include_parts(&stereotypes),
            Rule::Unstated
        );
        assert_eq!(
            all.default_packaging(&stereotypes),
            Rule::Unstated
        );
    }
}

#[test]
fn two_parents_with_different_values_need_an_own_value() {
    let both = [USE_CASE, CAPABILITY];
    let all = with(&[(SHARED, stereotype(&both, None, None))]);
    assert_eq!(
        all.can_include_parts(&of(&[SHARED])),
        Rule::Disagree
    );
    assert_eq!(
        all.default_packaging(&of(&[SHARED])),
        Rule::Disagree
    );
    let all = with(&[(
        SHARED,
        stereotype(
            &both,
            Some(true),
            Some(Packaging::WithParentAndAlone),
        ),
    )]);
    assert_eq!(
        all.can_include_parts(&of(&[SHARED])),
        Rule::Stated(true)
    );
    assert_eq!(
        all.default_packaging(&of(&[SHARED])),
        Rule::Stated(Packaging::WithParentAndAlone)
    );
}

#[test]
fn a_parent_that_states_nothing_does_not_disagree() {
    let all = with(&[
        (
            "https://example.org/Plain",
            stereotype(&[], None, None),
        ),
        (
            SHARED,
            stereotype(
                &[USE_CASE, "https://example.org/Plain"],
                None,
                None,
            ),
        ),
    ]);
    assert_eq!(
        all.can_include_parts(&of(&[SHARED])),
        Rule::Stated(true)
    );
}

#[test]
fn of_two_parents_with_the_same_grandparent_the_one_that_states_counts() {
    let all = with(&[
        (
            "https://example.org/Strict",
            stereotype(&[USE_CASE], Some(false), None),
        ),
        (
            "https://example.org/Loose",
            stereotype(&[USE_CASE], None, None),
        ),
        (
            SHARED,
            stereotype(
                &["https://example.org/Strict", "https://example.org/Loose"],
                None,
                None,
            ),
        ),
    ]);
    // Use Case says true, but Strict is nearer on one of the two ways.
    assert_eq!(
        all.can_include_parts(&of(&[SHARED])),
        Rule::Stated(false)
    );
    // Nothing hides the default of Use Case.
    assert_eq!(
        all.default_packaging(&of(&[SHARED])),
        Rule::Stated(Packaging::WithParentOnly)
    );
}

#[test]
fn two_values_of_one_stereotype_and_a_value_that_is_none_disagree() {
    let mut twice = stereotype(&[], Some(true), None);
    twice.can_include_parts.insert(Some(false));
    let mut wrong = stereotype(&[], None, None);
    wrong.default_packaging.insert(None);
    let all = with(&[
        ("https://example.org/Twice", twice),
        ("https://example.org/Wrong", wrong),
    ]);
    assert_eq!(
        all.can_include_parts(&of(&["https://example.org/Twice"])),
        Rule::Disagree
    );
    assert_eq!(
        all.default_packaging(&of(&["https://example.org/Wrong"])),
        Rule::Disagree
    );
}

#[test]
fn stereotypes_that_are_kinds_of_each_other_end_and_disagree() {
    let all = with(&[
        (
            "https://example.org/One",
            stereotype(&["https://example.org/Other"], Some(true), None),
        ),
        (
            "https://example.org/Other",
            stereotype(&["https://example.org/One"], Some(false), None),
        ),
    ]);
    assert_eq!(
        all.can_include_parts(&of(&["https://example.org/One"])),
        Rule::Disagree
    );
}

#[test]
fn the_stereotypes_of_one_use_case_count_together() {
    let all = stereotypes();
    assert_eq!(
        all.can_include_parts(&of(&[USE_CASE, CAPABILITY])),
        Rule::Disagree
    );
}
