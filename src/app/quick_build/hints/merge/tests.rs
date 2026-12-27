use {super::*, grapharch_core::namespace::term, oxrdf::Literal};

fn stated(
    property: &str,
    value: &str,
    file: &str,
    place: HintPlace,
    specificity: Specificity,
) -> HintStatement {
    HintStatement {
        property: term(property),
        value: Literal::new_simple_literal(value).into(),
        node: NamedNode::new_unchecked(format!("urn:node:{file}")),
        specificity,
        file: file.to_owned(),
        place,
    }
}

fn values(merged: &Merged) -> Vec<String> {
    merged
        .statements
        .iter()
        .map(|statement| Merged::shown(&statement.value))
        .collect()
}

use {HintPlace::*, Specificity::*};

#[test]
fn a_conflict_names_both_files_and_both_values() {
    let merged = Merged::decide(
        vec![
            stated(
                "tagline",
                "Copied",
                "a/copy.ttl",
                Elsewhere,
                Project,
            ),
            stated(
                "tagline",
                "Mine",
                ".grapharch/x.ttl",
                Own,
                Project,
            ),
        ],
        false,
        None,
    );
    assert_eq!(values(&merged), ["\"Mine\""]);
    let [SiteIssue::UnusableHint { file, property, reason }] =
        merged.issues.as_slice()
    else {
        panic!("one issue, not {:?}", merged.issues)
    };
    assert_eq!(
        (file.as_str(), property.as_str()),
        ("a/copy.ttl", "ga:tagline")
    );
    for part in ["Copied", "Mine", ".grapharch/x.ttl"] {
        assert!(reason.contains(part), "{part} is not in {reason}");
    }
}

#[test]
fn equal_values_are_no_conflict_and_lists_add_up() {
    let merged = Merged::decide(
        vec![
            stated("tagline", "Same", "a.ttl", Own, Project),
            stated("tagline", "Same", "b.ttl", Own, Project),
            stated(
                "excludeSourcePath",
                "drafts",
                "a.ttl",
                Own,
                Project,
            ),
            stated("excludeSourcePath", "old", "b.ttl", Own, Project),
        ],
        false,
        None,
    );
    assert_eq!(merged.issues, []);
    assert_eq!(values(&merged), [
        "\"drafts\"",
        "\"old\"",
        "\"Same\""
    ]);
}

#[test]
fn a_target_replaces_what_its_project_states() {
    let merged = Merged::decide(
        vec![
            stated(
                "excludeSourcePath",
                "drafts",
                "a.ttl",
                Own,
                Project,
            ),
            stated("excludeSourcePath", "old", "a.ttl", Own, Target),
        ],
        true,
        None,
    );
    assert_eq!(merged.issues, []);
    assert_eq!(values(&merged), ["\"old\""]);
}

#[test]
fn a_file_elsewhere_cannot_configure_collectors() {
    let merged = Merged::decide(
        vec![stated("collector", "x", "a/copy.ttl", Elsewhere, Project)],
        false,
        None,
    );
    assert_eq!(values(&merged), Vec::<String>::new());
    assert_eq!(merged.issues.len(), 1);
}
