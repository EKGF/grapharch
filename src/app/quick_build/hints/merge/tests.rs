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
        shared: false,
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

/// What the issues of `merged` say, one for each refused statement.
fn refused(merged: &Merged) -> Vec<(&str, &str)> {
    merged
        .issues
        .iter()
        .map(|issue| {
            match issue {
                SiteIssue::UnusableHint { property, reason, .. } => {
                    (property.as_str(), reason.as_str())
                },
                other => panic!("{other:?}"),
            }
        })
        .collect()
}

#[test]
fn a_setting_that_a_website_does_not_use_is_reported() {
    for place in [Own, Named] {
        let merged = Merged::decide(
            vec![
                stated("conformanceLanguage", "x", "a.ttl", place, Target),
                stated(
                    "showcaseArtifactsUrl",
                    "x",
                    "a.ttl",
                    place,
                    Project,
                ),
                stated("tagLine", "x", "a.ttl", place, Target),
                stated("editor", "x", "a.ttl", place, Target),
            ],
            true,
            None,
        );
        assert_eq!(values(&merged), ["\"x\""]);
        assert!(merged.states(&term("editor")));
        let refused = refused(&merged);
        for (found, (property, reason)) in refused.iter().zip([
            (
                "ga:conformanceLanguage",
                "ga:Target of a specification",
            ),
            ("ga:showcaseArtifactsUrl", "whole directory"),
            // In two parts, because every whole name must be declared.
            (concat!("ga:", "tagLine"), "no such property"),
        ]) {
            assert_eq!(found.0, property);
            assert!(found.1.contains(reason), "{found:?}");
        }
        assert_eq!(refused.len(), 3);
    }
}

/// A file that nothing names can only describe the website. Whatever else it
/// states about a website target is reported.
#[test]
fn settings_of_a_target_in_a_file_that_nothing_names_are_reported() {
    let shared = |mut statement: HintStatement| {
        statement.shared = true;
        statement
    };
    let file = "publication/site.ttl";
    let merged = Merged::decide(
        vec![
            shared(stated(
                "contentSource",
                "x",
                file,
                Elsewhere,
                Project,
            )),
            shared(stated(
                "sourceLinkBase",
                "x",
                file,
                Elsewhere,
                Project,
            )),
            shared(stated(
                "documentor",
                "x",
                file,
                Elsewhere,
                Project,
            )),
            stated("releaseVersion", "x", file, Elsewhere, Target),
            stated("destination", "x", file, Elsewhere, Target),
            stated("theme", "x", file, Elsewhere, Target),
        ],
        true,
        None,
    );
    assert_eq!(values(&merged), ["\"x\""]);
    assert!(merged.states(&term("theme")));
    let refused = refused(&merged);
    assert_eq!(refused.len(), 2, "{refused:?}");
    assert_eq!(refused[0].0, "ga:contentSource");
    assert!(refused[0].1.contains("ga:excludeSourcePath"));
    assert_eq!(refused[1].0, "ga:releaseVersion");
    assert!(refused[1].1.contains("ga:definitions"));
}
