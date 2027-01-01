use {
    super::*,
    crate::original_file::{OriginalContent, Retained},
    oxrdf::NamedNode,
};

const LOAN_APPROVAL: &str = "urn:uuid:01942b6e-7c1a-740d-8508-b33bd0a9425b";
const CREDIT_CHECK: &str = "urn:uuid:01942b6e-7c1a-70af-8f7c-fe52bdb7f370";
const FRAUD_SCREENING: &str = "urn:uuid:01942b6e-7c1a-718c-851c-12973501fcca";

fn node(iri: &str) -> NamedNode { NamedNode::new_unchecked(iri) }

fn file(path: &str, rule: FileRule, content: Retained) -> PackageFile {
    PackageFile {
        file: node(&format!("urn:example:file:{path}")),
        path: PackagePath::try_new(path).unwrap(),
        rule,
        content,
    }
}

fn kept(size: u64) -> Retained {
    Retained::Kept(OriginalContent {
        version: node("urn:example:version"),
        size,
        digest: "0".repeat(64),
    })
}

#[test]
fn only_a_lower_case_uuid_urn_of_version_7_is_an_ekgid() {
    let ekgid = Ekgid::try_new(LOAN_APPROVAL).unwrap();
    assert_eq!(ekgid.as_str(), LOAN_APPROVAL);
    assert_eq!(ekgid.node(), node(LOAN_APPROVAL));
    assert_eq!(Ekgid::of(&node(LOAN_APPROVAL)), Some(ekgid));
    for variant in ["8", "9", "a", "b"] {
        let other =
            format!("urn:uuid:01942b6e-7c1a-740d-{variant}508-b33bd0a9425b");
        assert!(Ekgid::try_new(&other).is_ok(), "{other}");
    }
    for refused in [
        // Versions 4 and 5.
        "urn:uuid:0b0e6c1e-5d3a-4f6b-9c1d-2e7a8b9c0d1e",
        "urn:uuid:2ed6657d-e927-568b-95e1-2665a8aea6a2",
        // Capitals.
        "urn:uuid:01942B6E-7C1A-740D-8508-B33BD0A9425B",
        "URN:UUID:01942b6e-7c1a-740d-8508-b33bd0a9425b",
        // A web address, and no URN of a UUID.
        "https://ekgf.org/catalog/id/use-case/locations",
        "urn:harbour:berths",
        "01942b6e-7c1a-740d-8508-b33bd0a9425b",
        // Not the form of a UUID.
        "urn:uuid:01942b6e7c1a740d8508b33bd0a9425b",
        "urn:uuid:01942b6e-7c1a-740d-8508-b33bd0a9425",
        "urn:uuid:01942b6e-7c1a-740d-8508-b33bd0a9425g",
        "urn:uuid:01942b6e-7c1a-740d-8508-b33bd0a9425b-0",
        // Another variant.
        "urn:uuid:01942b6e-7c1a-740d-c508-b33bd0a9425b",
        "",
    ] {
        assert_eq!(
            Ekgid::try_new(refused),
            Err(NotAnEkgid),
            "{refused}"
        );
    }
}

#[test]
fn a_path_in_a_package_never_leaves_it() {
    let path =
        PackagePath::try_new("use-case/lending/loan-approval/limits.xlsx")
            .unwrap();
    assert_eq!(
        path.in_package(),
        "files/use-case/lending/loan-approval/limits.xlsx"
    );
    assert_eq!(path.directory(), "use-case/lending/loan-approval");
    assert_eq!(path.directories().collect::<Vec<_>>(), [
        "use-case/lending/loan-approval",
        "use-case/lending",
        "use-case",
        "",
    ]);
    let top = PackagePath::try_new("README.md").unwrap();
    assert_eq!(top.directory(), "");
    assert_eq!(top.directories().collect::<Vec<_>>(), [""]);
    for refused in [
        "",
        "/etc/passwd",
        "a//b",
        "a/",
        "../a",
        "a/../b",
        "./a",
        "a/.",
    ] {
        assert_eq!(
            PackagePath::try_new(refused),
            Err(UnsafePackagePath(refused.to_owned())),
            "{refused}"
        );
    }
    // A name that only starts with dots is a name like any other.
    assert!(PackagePath::try_new("a/..b/...").is_ok());
}

#[test]
fn the_three_ways_of_packaging_are_those_of_the_use_case_ontology() {
    for way in Packaging::ALL {
        assert_eq!(Packaging::of_iri(&way.iri()), Some(way));
    }
    assert_eq!(
        Packaging::WithParentAndAlone.iri(),
        "https://ekgf.org/ontology/use-case#PackagingWithParentAndAlone"
    );
    assert_eq!(
        Packaging::of_iri("https://example.org/PackagingAlone"),
        None
    );
    assert_eq!(
        Packaging::ALL.map(|way| (way.with_parent(), way.alone())),
        [(true, false), (true, true), (false, true)]
    );
}

#[test]
fn a_package_knows_its_parts_its_files_and_its_size() {
    let package = Package::new(
        Ekgid::try_new(LOAN_APPROVAL).unwrap(),
        vec![
            PackagePart {
                use_case: node(FRAUD_SCREENING),
                standing: PartStanding::Separate,
            },
            PackagePart {
                use_case: node(CREDIT_CHECK),
                standing: PartStanding::Included,
            },
            PackagePart {
                use_case: node("https://example.org/draft"),
                standing: PartStanding::LeftOut,
            },
        ],
        vec![
            file(
                "loan-approval/limits.xlsx",
                FileRule::InDirectory,
                kept(40),
            ),
            file(
                "loan-approval/film.mov",
                FileRule::InDirectory,
                Retained::LeftOut { size: 1 << 30 },
            ),
            file(
                "loan-approval/case.ttl",
                FileRule::Defines,
                kept(2),
            ),
        ],
    );
    assert_eq!(package.included_parts().collect::<Vec<_>>(), [
        Ekgid::try_new(CREDIT_CHECK).unwrap()
    ]);
    assert_eq!(package.separate_parts().collect::<Vec<_>>(), [
        &node(FRAUD_SCREENING)
    ]);
    assert_eq!(package.left_out_parts().collect::<Vec<_>>(), [
        &node("https://example.org/draft")
    ]);
    assert!(package.holds(&node(LOAN_APPROVAL)));
    assert!(package.holds(&node(CREDIT_CHECK)));
    assert!(!package.holds(&node(FRAUD_SCREENING)));
    assert!(!package.holds(&node("https://example.org/draft")));
    let paths = |files: Vec<&PackageFile>| {
        files
            .into_iter()
            .map(|file| file.path.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(paths(package.files().iter().collect()), [
        "loan-approval/case.ttl",
        "loan-approval/film.mov",
        "loan-approval/limits.xlsx",
    ]);
    assert_eq!(paths(package.files_left_out().collect()), [
        "loan-approval/film.mov"
    ]);
    assert_eq!(paths(package.unrecognised_files().collect()), [
        "loan-approval/film.mov",
        "loan-approval/limits.xlsx",
    ]);
    // A file that is left out adds no bytes.
    assert_eq!(package.bytes(), 42);
    assert!(!package.is_too_large());
    let large = Package::new(
        Ekgid::try_new(LOAN_APPROVAL).unwrap(),
        Vec::new(),
        (0..5)
            .map(|index| {
                file(
                    &format!("data/{index}.bin"),
                    FileRule::InDirectory,
                    kept(MAX_PACKAGE_BYTES / 4),
                )
            })
            .collect(),
    );
    assert!(large.is_too_large());
    assert_ne!(
        package.iri("urn:example:one"),
        package.iri("urn:example:other")
    );
}

#[test]
fn the_packages_of_a_repository_say_which_ones_hold_a_use_case() {
    let own = |root: &str, parts: &[&str]| {
        Package::new(
            Ekgid::try_new(root).unwrap(),
            parts
                .iter()
                .map(|part| {
                    PackagePart {
                        use_case: node(part),
                        standing: PartStanding::Included,
                    }
                })
                .collect(),
            Vec::new(),
        )
    };
    let packages = Packages::new(
        [
            own(LOAN_APPROVAL, &[CREDIT_CHECK]),
            own(FRAUD_SCREENING, &[]),
        ],
        [
            (node(CREDIT_CHECK), UseCasePackaging {
                packaging: Packaging::WithParentOnly,
                refusal:   None,
            }),
            (
                node("https://example.org/draft"),
                UseCasePackaging {
                    packaging: Packaging::Alone,
                    refusal:   Some(PackageRefusal::WithoutEkgid),
                },
            ),
        ],
    );
    assert!(!packages.is_empty());
    assert_eq!(packages.iter().count(), 2);
    let credit_check = Ekgid::try_new(CREDIT_CHECK).unwrap();
    assert!(packages.of(&credit_check).is_none());
    assert_eq!(
        packages
            .holding(&node(CREDIT_CHECK))
            .map(|package| package.use_case().as_str())
            .collect::<Vec<_>>(),
        [LOAN_APPROVAL]
    );
    assert_eq!(
        packages.packaging(&node(CREDIT_CHECK)),
        Some(Packaging::WithParentOnly)
    );
    assert_eq!(packages.refusal(&node(CREDIT_CHECK)), None);
    assert_eq!(
        packages.refusal(&node("https://example.org/draft")),
        Some(PackageRefusal::WithoutEkgid)
    );
    assert_eq!(packages.packaging(&node(LOAN_APPROVAL)), None);
}

#[test]
fn the_names_of_rules_and_reasons_are_read_back() {
    for rule in FileRule::ALL {
        assert_eq!(FileRule::of_local(rule.local()), Some(rule));
    }
    for reason in PackageRefusal::ALL {
        assert_eq!(
            PackageRefusal::of_local(reason.local()),
            Some(reason)
        );
    }
    assert_eq!(FileRule::of_local("PackageFile"), None);
}
