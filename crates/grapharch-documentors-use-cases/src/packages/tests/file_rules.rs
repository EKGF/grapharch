use {
    super::example::{
        AFFORDABILITY_RULES,
        LENDING,
        LOAN_APPROVAL,
        USE_CASE,
        case,
        example,
        node,
    },
    crate::packages::{files::FileFacts, plan::Facts},
    grapharch_core::package::{FileRule, PackagePath},
    oxrdf::NamedNode,
    std::collections::BTreeSet,
};

fn owners(facts: &FileFacts, path: &str) -> Option<(FileRule, Vec<String>)> {
    facts
        .owners(&PackagePath::try_new(path).unwrap())
        .map(|(rule, owners)| {
            (
                rule,
                owners
                    .iter()
                    .map(|owner| owner.as_str().to_owned())
                    .collect(),
            )
        })
}

fn set(use_cases: &[&str]) -> BTreeSet<NamedNode> {
    use_cases.iter().map(|iri| node(iri)).collect()
}

#[test]
fn a_file_that_defines_a_use_case_belongs_to_it() {
    let facts = example().files;
    assert_eq!(
        owners(&facts, "lending/loan-approval/loan-approval.ttl"),
        Some((FileRule::Defines, vec![LOAN_APPROVAL.to_owned()]))
    );
}

#[test]
fn what_a_file_says_decides_before_where_it_stands() {
    let mut facts = example().files;
    // A story of Lending, and its query, written in the directory of Loan
    // Approval.
    facts.defines.insert(
        "lending/loan-approval/story/report.ttl".to_owned(),
        set(&[LENDING]),
    );
    facts.accompanies.insert(
        "lending/loan-approval/story/report.rq".to_owned(),
        set(&[LENDING]),
    );
    assert_eq!(
        owners(&facts, "lending/loan-approval/story/report.ttl"),
        Some((FileRule::Defines, vec![LENDING.to_owned()]))
    );
    assert_eq!(
        owners(&facts, "lending/loan-approval/story/report.rq"),
        Some((FileRule::Accompanies, vec![LENDING.to_owned()]))
    );
    assert_eq!(
        owners(&facts, "lending/loan-approval/story/report.csv"),
        Some((FileRule::InDirectory, vec![
            LOAN_APPROVAL.to_owned()
        ]))
    );
}

#[test]
fn a_file_that_defines_several_use_cases_goes_whole_to_each() {
    let facts = Facts::default()
        .with(
            LENDING,
            case(None, Some(USE_CASE), None, "lending/all.ttl"),
        )
        .with(
            LOAN_APPROVAL,
            case(
                Some(LENDING),
                Some(USE_CASE),
                None,
                "lending/all.ttl",
            ),
        )
        .files;
    let both = vec![LENDING.to_owned(), LOAN_APPROVAL.to_owned()];
    assert_eq!(
        owners(&facts, "lending/all.ttl"),
        Some((FileRule::Defines, both.clone()))
    );
    // So does a file that stands in the directory of several use cases.
    assert_eq!(
        owners(&facts, "lending/data/limits.xlsx"),
        Some((FileRule::InDirectory, both))
    );
}

#[test]
fn any_other_file_goes_to_the_nearest_directory_at_or_above_it() {
    let facts = example().files;
    for (path, owner) in [
        ("lending/README.md", LENDING),
        ("lending/minutes/2026/q4.docx", LENDING),
        (
            "lending/loan-approval/approval-limits.xlsx",
            LOAN_APPROVAL,
        ),
        (
            "lending/loan-approval/story/approve-loan/sample.csv",
            LOAN_APPROVAL,
        ),
        (
            "lending/loan-approval/affordability-rules/rules.xlsx",
            AFFORDABILITY_RULES,
        ),
        (
            "lending/loan-approval/affordability-rules/deep/er/x.png",
            AFFORDABILITY_RULES,
        ),
    ] {
        assert_eq!(
            owners(&facts, path),
            Some((FileRule::InDirectory, vec![owner.to_owned()])),
            "{path}"
        );
    }
}

#[test]
fn a_file_without_a_use_case_at_or_above_it_belongs_to_none() {
    let facts = example().files;
    assert_eq!(owners(&facts, "reference/stereotypes.ttl"), None);
    assert_eq!(owners(&facts, "LICENSE"), None);
    // A directory beside that of a use case is not below it.
    assert_eq!(owners(&facts, "lending-old/notes.md"), None);
}

#[test]
fn a_use_case_at_the_top_of_the_sources_has_no_directory_of_its_own() {
    let facts = Facts::default()
        .with(
            LENDING,
            case(None, Some(USE_CASE), None, "use-cases.ttl"),
        )
        .files;
    assert_eq!(
        owners(&facts, "use-cases.ttl"),
        Some((FileRule::Defines, vec![LENDING.to_owned()]))
    );
    assert_eq!(owners(&facts, "stereotypes.ttl"), None);
    assert_eq!(owners(&facts, "data/limits.xlsx"), None);
}
