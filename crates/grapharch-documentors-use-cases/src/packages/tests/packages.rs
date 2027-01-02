use {
    super::example::{
        AFFORDABILITY_RULES,
        CREDIT_CHECK,
        DEVICE_CHECK,
        FRAUD_SCREENING,
        LENDING,
        LOAN_APPROVAL,
        USE_CASE,
        case,
        example,
        kept,
        node,
    },
    crate::packages::{findings::Finding, plan::Plan},
    grapharch_core::{
        ekgid::Ekgid,
        package::{
            FileRule,
            MAX_PACKAGE_BYTES,
            Package,
            PackageRefusal,
            Packaging,
        },
    },
};

fn package<'a>(plan: &'a Plan, root: &str) -> &'a Package {
    plan.packages
        .of(&Ekgid::try_new(root).unwrap())
        .unwrap_or_else(|| panic!("{root} has a package"))
}

fn roots(plan: &Plan) -> Vec<&str> {
    plan.packages
        .iter()
        .map(|package| package.use_case().as_str())
        .collect()
}

fn included(package: &Package) -> Vec<String> {
    package
        .included_parts()
        .map(|part| part.as_str().to_owned())
        .collect()
}

fn separate(package: &Package) -> Vec<&str> {
    package
        .separate_parts()
        .map(oxrdf::NamedNode::as_str)
        .collect()
}

fn paths(package: &Package) -> Vec<&str> {
    package
        .files()
        .iter()
        .map(|file| file.path.as_str())
        .collect()
}

#[test]
fn the_example_tree_gives_the_four_packages_of_the_drawing() {
    let plan = example().plan();
    assert_eq!(plan.findings, []);
    let mut expected =
        [LENDING, LOAN_APPROVAL, AFFORDABILITY_RULES, FRAUD_SCREENING];
    expected.sort_unstable();
    assert_eq!(roots(&plan), expected);

    let lending = package(&plan, LENDING);
    assert_eq!(included(lending), [""; 0]);
    assert_eq!(separate(lending), [LOAN_APPROVAL]);
    assert_eq!(paths(lending), [
        "lending/README.md",
        "lending/lending.ttl"
    ]);

    let loan_approval = package(&plan, LOAN_APPROVAL);
    let mut parts = [CREDIT_CHECK, AFFORDABILITY_RULES];
    parts.sort_unstable();
    assert_eq!(included(loan_approval), parts);
    // The package stops at Fraud Screening: Device Check is not in it.
    assert_eq!(separate(loan_approval), [FRAUD_SCREENING]);
    assert_eq!(paths(loan_approval), [
        "lending/loan-approval/affordability-rules/affordability-rules.ttl",
        "lending/loan-approval/affordability-rules/rules.xlsx",
        "lending/loan-approval/approval-limits.xlsx",
        "lending/loan-approval/credit-check/bureau-codes.csv",
        "lending/loan-approval/credit-check/credit-check.ttl",
        "lending/loan-approval/loan-approval.ttl",
    ]);

    // Affordability Rules is in the package of its parent and has its own.
    let affordability_rules = package(&plan, AFFORDABILITY_RULES);
    assert_eq!(included(affordability_rules), [""; 0]);
    assert_eq!(paths(affordability_rules), [
        "lending/loan-approval/affordability-rules/affordability-rules.ttl",
        "lending/loan-approval/affordability-rules/rules.xlsx",
    ]);

    let fraud_screening = package(&plan, FRAUD_SCREENING);
    assert_eq!(included(fraud_screening), [DEVICE_CHECK]);
    assert_eq!(paths(fraud_screening), [
        "lending/loan-approval/fraud-screening/device-check/device-check.ttl",
        "lending/loan-approval/fraud-screening/device-check/devices.csv",
        "lending/loan-approval/fraud-screening/fraud-screening.ttl",
        "lending/loan-approval/fraud-screening/signals.csv",
    ]);

    let packaging = |case: &str| plan.packages.packaging(&node(case));
    assert_eq!(packaging(LENDING), Some(Packaging::Alone));
    assert_eq!(packaging(LOAN_APPROVAL), Some(Packaging::Alone));
    assert_eq!(
        packaging(CREDIT_CHECK),
        Some(Packaging::WithParentOnly)
    );
    assert_eq!(
        packaging(AFFORDABILITY_RULES),
        Some(Packaging::WithParentAndAlone)
    );
    assert_eq!(packaging(FRAUD_SCREENING), Some(Packaging::Alone));
    assert_eq!(
        packaging(DEVICE_CHECK),
        Some(Packaging::WithParentOnly)
    );
    for case in plan.packages.use_cases().map(|(case, _)| case) {
        assert_eq!(plan.packages.refusal(case), None, "{case}");
    }
    // The pages of Credit Check and Device Check offer the package that
    // holds them.
    let holding = |case: &str| {
        plan.packages
            .holding(&node(case))
            .map(|package| package.use_case().as_str().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(holding(CREDIT_CHECK), [LOAN_APPROVAL]);
    assert_eq!(holding(DEVICE_CHECK), [FRAUD_SCREENING]);
    let mut both = [LOAN_APPROVAL, AFFORDABILITY_RULES];
    both.sort_unstable();
    assert_eq!(holding(AFFORDABILITY_RULES), both);
}

#[test]
fn each_file_has_the_rule_that_puts_it_in_the_package() {
    let plan = example().plan();
    let rules: Vec<_> = package(&plan, AFFORDABILITY_RULES)
        .files()
        .iter()
        .map(|file| file.rule)
        .collect();
    assert_eq!(rules, [FileRule::Defines, FileRule::InDirectory]);
}

#[test]
fn a_use_case_without_an_ekgid_has_no_package_and_is_in_none() {
    const DRAFT: &str = "https://example.org/id/draft";
    const BELOW: &str = "urn:uuid:01942b6e-7c1a-7aaa-8aaa-aaaaaaaaaaaa";
    let plan = example()
        .with(
            DRAFT,
            case(
                Some(LOAN_APPROVAL),
                Some(USE_CASE),
                None,
                "lending/loan-approval/draft/draft.ttl",
            ),
        )
        // A part of the draft that has an EKGID, and goes with its parent.
        .with(
            BELOW,
            case(
                Some(DRAFT),
                Some(USE_CASE),
                None,
                "lending/loan-approval/draft/below/below.ttl",
            ),
        )
        .with_files(&["lending/loan-approval/draft/notes.xlsx"])
        .plan();
    // The check of the EKGIDs reports the identifier: nothing is said
    // twice.
    assert_eq!(plan.findings, []);
    assert_eq!(roots(&plan).len(), 4);
    let loan_approval = package(&plan, LOAN_APPROVAL);
    assert_eq!(
        loan_approval.left_out_parts().collect::<Vec<_>>(),
        [&node(DRAFT)]
    );
    assert!(!loan_approval.holds(&node(DRAFT)));
    assert!(
        paths(loan_approval)
            .iter()
            .all(|path| !path.starts_with("lending/loan-approval/draft/"))
    );
    assert_eq!(
        plan.packages.refusal(&node(DRAFT)),
        Some(PackageRefusal::WithoutEkgid)
    );
    assert_eq!(
        plan.packages.refusal(&node(BELOW)),
        Some(PackageRefusal::WithoutContainer)
    );
}

#[test]
fn a_use_case_with_its_own_package_needs_no_parent_with_an_ekgid() {
    const DRAFT: &str = "https://example.org/id/draft";
    const BELOW: &str = "urn:uuid:01942b6e-7c1a-7aaa-8aaa-aaaaaaaaaaaa";
    let plan = example()
        .with(
            DRAFT,
            case(None, Some(USE_CASE), None, "draft/draft.ttl"),
        )
        .with(
            BELOW,
            case(
                Some(DRAFT),
                Some(USE_CASE),
                Some(Packaging::WithParentAndAlone),
                "draft/below/below.ttl",
            ),
        )
        .plan();
    assert_eq!(paths(package(&plan, BELOW)), [
        "draft/below/below.ttl"
    ]);
    assert_eq!(plan.packages.refusal(&node(BELOW)), None);
}

#[test]
fn an_ekgid_that_two_files_define_has_no_package() {
    let mut facts = example();
    facts
        .tree
        .cases
        .get_mut(&node(CREDIT_CHECK))
        .unwrap()
        .files
        .insert("lending/loan-approval/credit-check/again.ttl".to_owned());
    let plan = facts.plan();
    assert_eq!(
        plan.packages.refusal(&node(CREDIT_CHECK)),
        Some(PackageRefusal::EkgidUsedTwice)
    );
    let loan_approval = package(&plan, LOAN_APPROVAL);
    assert_eq!(included(loan_approval), [AFFORDABILITY_RULES]);
    assert_eq!(
        loan_approval.left_out_parts().collect::<Vec<_>>(),
        [&node(CREDIT_CHECK)]
    );
}

#[test]
fn a_package_above_the_size_of_one_package_is_not_built() {
    let mut facts = example();
    facts.kept.push(kept(
        "lending/loan-approval/credit-check/recordings.bin",
        MAX_PACKAGE_BYTES,
    ));
    let plan = facts.plan();
    // Credit Check is inside Loan Approval, which is too large with it.
    assert_eq!(roots(&plan).len(), 3);
    assert!(
        plan.packages
            .of(&Ekgid::try_new(LOAN_APPROVAL).unwrap())
            .is_none()
    );
    assert_eq!(
        plan.packages.refusal(&node(LOAN_APPROVAL)),
        Some(PackageRefusal::TooLarge)
    );
    let [(about, Finding::TooLarge { bytes })] = plan.findings.as_slice()
    else {
        panic!("{:?}", plan.findings)
    };
    assert_eq!(about, &node(LOAN_APPROVAL));
    assert!(*bytes > MAX_PACKAGE_BYTES);
    // Credit Check goes with its parent only, so no package holds it; the
    // part with its own package still has it.
    assert_eq!(
        plan.packages.refusal(&node(CREDIT_CHECK)),
        Some(PackageRefusal::WithoutContainer)
    );
    assert_eq!(
        plan.packages.refusal(&node(AFFORDABILITY_RULES)),
        None
    );
    assert!(
        plan.packages
            .of(&Ekgid::try_new(AFFORDABILITY_RULES).unwrap())
            .is_some()
    );
}

#[test]
fn a_file_of_exactly_the_size_of_one_package_still_fits() {
    let mut facts = example();
    let before = package(&facts.plan(), AFFORDABILITY_RULES).bytes();
    facts.kept.push(kept(
        "lending/loan-approval/affordability-rules/tables.bin",
        MAX_PACKAGE_BYTES - before,
    ));
    let plan = facts.plan();
    assert_eq!(
        package(&plan, AFFORDABILITY_RULES).bytes(),
        MAX_PACKAGE_BYTES
    );
}

#[test]
fn what_is_wrong_is_reported_only_for_a_use_case_with_an_ekgid() {
    const OTHER: &str = "urn:uuid:01942b6e-7c1a-7bbb-8bbb-bbbbbbbbbbbb";
    let wrong = |file: &str| {
        case(
            None,
            Some(USE_CASE),
            Some(Packaging::WithParentOnly),
            file,
        )
    };
    let plan = example()
        .with("https://example.org/id/root", wrong("a/a.ttl"))
        .with(OTHER, wrong("b/b.ttl"))
        .plan();
    let about: Vec<_> = plan
        .findings
        .iter()
        .map(|(about, finding)| (about.as_str(), finding.code()))
        .collect();
    assert_eq!(about, [(
        OTHER,
        "use-case-packaging-contradiction"
    )]);
    // It still has its package, alone.
    assert!(plan.packages.of(&Ekgid::try_new(OTHER).unwrap()).is_some());
}

#[test]
fn use_cases_that_are_parts_of_each_other_end() {
    const ONE: &str = "urn:uuid:01942b6e-7c1a-7ccc-8ccc-cccccccccccc";
    const OTHER: &str = "urn:uuid:01942b6e-7c1a-7ddd-8ddd-dddddddddddd";
    let plan = example()
        .with(
            ONE,
            case(Some(OTHER), Some(USE_CASE), None, "one/one.ttl"),
        )
        .with(
            OTHER,
            case(
                Some(ONE),
                Some(USE_CASE),
                Some(Packaging::WithParentAndAlone),
                "other/other.ttl",
            ),
        )
        .plan();
    assert_eq!(included(package(&plan, OTHER)), [ONE]);
    assert!(plan.packages.of(&Ekgid::try_new(ONE).unwrap()).is_none());
}
