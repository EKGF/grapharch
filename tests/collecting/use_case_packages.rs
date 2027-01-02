//! What is in each package of a use case. The example tree of the design
//! gives exactly the packages of its drawing, with the files that the file
//! rules give each; what is wrong with the packaging is reported with the
//! file that says it, and the website is built all the same; a repository
//! without EKGIDs has its pages and no package; and no file of the
//! repository that is built is ever changed.
use {
    crate::site_fixture::texts,
    anyhow::{Result, ensure},
    grapharch_core::{
        dataset::Dataset,
        ekgid::Ekgid,
        package::{FileRule, Package, PackageRefusal, Packages, Packaging},
        view::RevisionView,
    },
    oxrdf::NamedNode,
    scraper::Html,
    serde::Deserialize,
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    },
    tokio::process::Command,
};

const LENDING: &str = "urn:uuid:01942b6e-7c1a-733e-8c8d-9d589c9ec5ec";
const LOAN_APPROVAL: &str = "urn:uuid:01942b6e-7c1a-740d-8508-b33bd0a9425b";
const CREDIT_CHECK: &str = "urn:uuid:01942b6e-7c1a-70af-8f7c-fe52bdb7f370";
const AFFORDABILITY_RULES: &str =
    "urn:uuid:01942b6e-7c1a-7ed1-8eca-ea9b3629718d";
const FRAUD_SCREENING: &str = "urn:uuid:01942b6e-7c1a-718c-851c-12973501fcca";
const DEVICE_CHECK: &str = "urn:uuid:01942b6e-7c1a-7d21-80cc-be26eed7578a";

/// The codes of the issues about packages.
const CODES: [&str; 7] = [
    "use-case-package-too-large",
    "use-case-packages-not-decided",
    "use-case-packaging-contradiction",
    "use-case-packaging-invalid",
    "use-case-packaging-undecided",
    "use-case-part-parent-elsewhere",
    "use-case-stereotype-rules-disagree",
];

#[derive(Deserialize)]
struct Publication {
    input_revision: String,
}

/// Every file beneath `directory`, with its bytes.
fn tree(directory: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut files = BTreeMap::new();
    let mut waiting = vec![directory.to_owned()];
    while let Some(directory) = waiting.pop() {
        for entry in std::fs::read_dir(directory)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                waiting.push(entry.path());
            } else {
                files.insert(entry.path(), std::fs::read(entry.path())?);
            }
        }
    }
    Ok(files)
}

struct Built {
    root: tempfile::TempDir,
}

impl Built {
    /// Build a copy of the fixture `name`, after `prepare` has changed the
    /// copy.
    async fn new(
        name: &str,
        prepare: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<Self> {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/chapters")
            .join(name);
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        for (path, bytes) in tree(&fixture)? {
            let path = source.join(path.strip_prefix(&fixture)?);
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(path, bytes)?;
        }
        prepare(&source)?;
        let before = tree(&source)?;
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .arg(&source)
            .arg("--output")
            .arg(root.path().join("output"))
            .output()
            .await?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        // GraphArch only reads a repository: no file is added, removed or
        // changed by a single byte.
        assert_eq!(before, tree(&source)?);
        Ok(Self { root })
    }

    fn output(&self) -> PathBuf { self.root.path().join("output") }

    /// The packages in the exported graph, at the revision that the website
    /// was rendered from.
    async fn packages(&self) -> Result<Packages> {
        let publication: Publication = grapharch_yaml::from_str(
            &std::fs::read_to_string(self.output().join("site/manifest.yaml"))?,
        )?;
        let graph = Dataset::memory()?;
        graph.import(self.output().join("documentation.nq")).await?;
        Packages::read(&RevisionView::new(
            graph,
            NamedNode::new(publication.input_revision)?,
        ))
        .await
    }

    /// The issues of `code` in the quality report.
    fn issues(&self, code: &str) -> Vec<String> {
        let report = self.output().join("site/quality-issues.html");
        if !report.exists() {
            return Vec::new();
        }
        let report = std::fs::read_to_string(report).unwrap();
        texts(
            &Html::parse_document(&report),
            &format!("#quality-{code} li.quality-issue"),
        )
    }

    /// The codes of the issues about packages that the report has.
    fn reported(&self) -> Vec<&'static str> {
        CODES
            .into_iter()
            .filter(|code| !self.issues(code).is_empty())
            .collect()
    }
}

fn package<'a>(packages: &'a Packages, root: &str) -> &'a Package {
    packages
        .of(&Ekgid::try_new(root).unwrap())
        .unwrap_or_else(|| panic!("{root} has a package"))
}

fn sorted<const N: usize>(mut use_cases: [&str; N]) -> [&str; N] {
    use_cases.sort_unstable();
    use_cases
}

fn included(package: &Package) -> Vec<String> {
    package
        .included_parts()
        .map(|part| part.as_str().to_owned())
        .collect()
}

fn separate(package: &Package) -> Vec<&str> {
    package.separate_parts().map(NamedNode::as_str).collect()
}

/// The files of a package: the path in it, and the rule that puts it there.
fn files(package: &Package) -> Vec<(String, FileRule)> {
    package
        .files()
        .iter()
        .map(|file| {
            assert!(file.is_kept(), "{}", file.path.as_str());
            (file.path.in_package(), file.rule)
        })
        .collect()
}

fn own(paths: &[(&str, FileRule)]) -> Vec<(String, FileRule)> {
    paths
        .iter()
        .map(|(path, rule)| (format!("files/use-case/lending/{path}"), *rule))
        .collect()
}

#[tokio::test]
async fn the_example_tree_gives_exactly_the_packages_of_the_drawing()
-> Result<()> {
    use FileRule::{Accompanies, Defines, InDirectory};
    let built = Built::new("use-case-packages", |_| Ok(())).await?;
    let packages = built.packages().await?;
    assert_eq!(built.reported(), [""; 0]);
    assert_eq!(
        packages
            .iter()
            .map(|package| package.use_case().as_str())
            .collect::<Vec<_>>(),
        sorted([LENDING, LOAN_APPROVAL, AFFORDABILITY_RULES, FRAUD_SCREENING])
    );

    // Lending, a capability, includes no parts.
    let lending = package(&packages, LENDING);
    assert_eq!(included(lending), [""; 0]);
    assert_eq!(separate(lending), [LOAN_APPROVAL]);
    assert_eq!(
        files(lending),
        own(&[("lending.ttl", Defines), ("personas.ttl", InDirectory),])
    );

    // Loan Approval, with Credit Check and Affordability Rules inside. It
    // stops at Fraud Screening, so Device Check is not in it.
    let loan_approval = package(&packages, LOAN_APPROVAL);
    assert_eq!(
        included(loan_approval),
        sorted([CREDIT_CHECK, AFFORDABILITY_RULES])
    );
    assert_eq!(separate(loan_approval), [FRAUD_SCREENING]);
    assert_eq!(
        files(loan_approval),
        own(&[
            // The text beside the use case accompanies it.
            ("loan-approval/README.md", Accompanies),
            (
                "loan-approval/affordability-rules/affordability-rules.ttl",
                Defines
            ),
            (
                "loan-approval/affordability-rules/rules.xlsx",
                InDirectory
            ),
            ("loan-approval/approval-limits.xlsx", InDirectory),
            (
                "loan-approval/credit-check/bureau-codes.csv",
                InDirectory
            ),
            (
                "loan-approval/credit-check/credit-check.ttl",
                Defines
            ),
            ("loan-approval/loan-approval.ttl", Defines),
            // The story of Loan Approval, its query, and a file beside them
            // that says nothing.
            (
                "loan-approval/story/approve-loan/approve-loan.rq",
                Accompanies
            ),
            (
                "loan-approval/story/approve-loan/approve-loan.ttl",
                Defines
            ),
            (
                "loan-approval/story/approve-loan/sample-applications.csv",
                InDirectory
            ),
        ])
    );

    // Affordability Rules is inside Loan Approval and has its own package.
    let affordability_rules = package(&packages, AFFORDABILITY_RULES);
    assert_eq!(included(affordability_rules), [""; 0]);
    assert_eq!(separate(affordability_rules), [""; 0]);
    assert_eq!(
        files(affordability_rules),
        own(&[
            (
                "loan-approval/affordability-rules/affordability-rules.ttl",
                Defines
            ),
            (
                "loan-approval/affordability-rules/rules.xlsx",
                InDirectory
            ),
        ])
    );

    // Fraud Screening, with Device Check inside by the default of the
    // stereotype that its own stereotype is a kind of.
    let fraud_screening = package(&packages, FRAUD_SCREENING);
    assert_eq!(included(fraud_screening), [DEVICE_CHECK]);
    assert_eq!(separate(fraud_screening), [""; 0]);
    assert_eq!(
        files(fraud_screening),
        own(&[
            (
                "loan-approval/fraud-screening/device-check/device-check.ttl",
                Defines
            ),
            (
                "loan-approval/fraud-screening/device-check/devices.csv",
                InDirectory
            ),
            (
                "loan-approval/fraud-screening/fraud-screening.ttl",
                Defines
            ),
            (
                "loan-approval/fraud-screening/signals.csv",
                InDirectory
            ),
        ])
    );

    let node = |iri: &str| NamedNode::new_unchecked(iri);
    for (use_case, packaging) in [
        (LENDING, Packaging::Alone),
        (LOAN_APPROVAL, Packaging::Alone),
        (CREDIT_CHECK, Packaging::WithParentOnly),
        (AFFORDABILITY_RULES, Packaging::WithParentAndAlone),
        (FRAUD_SCREENING, Packaging::Alone),
        (DEVICE_CHECK, Packaging::WithParentOnly),
    ] {
        assert_eq!(
            packages.packaging(&node(use_case)),
            Some(packaging),
            "{use_case}"
        );
        assert_eq!(
            packages.refusal(&node(use_case)),
            None,
            "{use_case}"
        );
    }
    assert_eq!(packages.use_cases().count(), 6);
    // The stereotypes are shared definitions outside the tree: no package
    // copies them.
    assert!(packages.iter().all(|package| {
        package
            .files()
            .iter()
            .all(|file| file.path.as_str().starts_with("use-case/lending/"))
    }));
    Ok(())
}

const PREFIXES: &str = "@prefix uc: <https://ekgf.org/ontology/use-case#> .\n\
                        @prefix rdfs: \
                        <http://www.w3.org/2000/01/rdf-schema#> .\n";

fn write(source: &Path, path: &str, text: &str) -> Result<()> {
    let path = source.join(path);
    std::fs::create_dir_all(path.parent().unwrap())?;
    Ok(std::fs::write(path, format!("{PREFIXES}{text}"))?)
}

#[tokio::test]
async fn what_is_wrong_is_reported_with_its_file_and_the_site_is_built()
-> Result<()> {
    const ROOT: &str = "urn:uuid:01942b6e-7c1a-7a01-8a01-000000000001";
    const UNDER_CAPABILITY: &str =
        "urn:uuid:01942b6e-7c1a-7a02-8a02-000000000002";
    const PLAIN: &str = "urn:uuid:01942b6e-7c1a-7a03-8a03-000000000003";
    const TWICE: &str = "urn:uuid:01942b6e-7c1a-7a04-8a04-000000000004";
    const ORPHAN: &str = "urn:uuid:01942b6e-7c1a-7a05-8a05-000000000005";
    const ELSEWHERE: &str = "urn:uuid:01942b6e-7c1a-7a06-8a06-000000000006";
    const DRAFT: &str = "https://acme.example/id/draft";
    let built = Built::new("use-case-packages", |source| {
        // A root that says it goes with its parent.
        write(
            source,
            "use-case/root/root.ttl",
            &format!(
                "<{ROOT}> a uc:UseCase ; rdfs:label \"Root\"@en ;\n  \
                 uc:hasStereoType uc:UseCaseStereoTypeUseCase ;\n  \
                 uc:packaging uc:PackagingWithParentOnly .\n"
            ),
        )?;
        // A part of a capability that says it goes with its parent.
        write(
            source,
            "use-case/lending/under/under.ttl",
            &format!(
                "<{UNDER_CAPABILITY}> a uc:UseCase ; rdfs:label \"Under\"@en \
                 ;\n  uc:hasStereoType uc:UseCaseStereoTypeUseCase ;\n  \
                 uc:partOf <{LENDING}> ;\n  uc:packaging \
                 uc:PackagingWithParentAndAlone .\n"
            ),
        )?;
        // No packaging, and a stereotype without a default.
        write(
            source,
            "use-case/lending/loan-approval/plain/plain.ttl",
            &format!(
                "<https://acme.example/id/stereotype-plain> a \
                 uc:UseCaseStereoType ; rdfs:label \"Plain\"@en .\n<{PLAIN}> \
                 a uc:UseCase ; rdfs:label \"Plain\"@en ;\n  \
                 uc:hasStereoType \
                 <https://acme.example/id/stereotype-plain> ;\n  uc:partOf \
                 <{LOAN_APPROVAL}> .\n"
            ),
        )?;
        // Two ways of packaging at once.
        write(
            source,
            "use-case/lending/loan-approval/twice/twice.ttl",
            &format!(
                "<{TWICE}> a uc:UseCase ; rdfs:label \"Twice\"@en ;\n  \
                 uc:hasStereoType uc:UseCaseStereoTypeUseCase ;\n  uc:partOf \
                 <{LOAN_APPROVAL}> ;\n  uc:packaging uc:PackagingAlone , \
                 uc:PackagingWithParentOnly .\n"
            ),
        )?;
        // A part, by default with its parent, of a use case that no file
        // defines.
        write(
            source,
            "use-case/orphan/orphan.ttl",
            &format!(
                "<{ORPHAN}> a uc:UseCase ; rdfs:label \"Orphan\"@en ;\n  \
                 uc:hasStereoType uc:UseCaseStereoTypeUseCase ;\n  uc:partOf \
                 <{ELSEWHERE}> .\n"
            ),
        )?;
        // A part without an EKGID, with a file of its own.
        write(
            source,
            "use-case/lending/loan-approval/draft/draft.ttl",
            &format!(
                "<{DRAFT}> a uc:UseCase ; rdfs:label \"Draft\"@en ;\n  \
                 uc:hasStereoType uc:UseCaseStereoTypeUseCase ;\n  uc:partOf \
                 <{LOAN_APPROVAL}> .\n"
            ),
        )?;
        write(
            source,
            "use-case/lending/loan-approval/draft/notes.ttl",
            "# Notes.\n",
        )
    })
    .await?;
    let one = |code: &str, use_case: &str, file: &str| {
        let issues = built.issues(code);
        assert_eq!(issues.len(), 1, "{code}: {issues:?}");
        assert!(issues[0].contains(use_case), "{code}: {issues:?}");
        assert!(issues[0].contains(file), "{code}: {issues:?}");
    };
    let contradictions = built.issues("use-case-packaging-contradiction");
    assert_eq!(contradictions.len(), 2, "{contradictions:?}");
    for (use_case, file) in [
        (ROOT, "use-case/root/root.ttl"),
        (
            UNDER_CAPABILITY,
            "use-case/lending/under/under.ttl",
        ),
    ] {
        assert!(
            contradictions.iter().any(|issue| {
                issue.contains(use_case) && issue.contains(file)
            }),
            "{use_case}: {contradictions:?}"
        );
    }
    one(
        "use-case-packaging-undecided",
        PLAIN,
        "use-case/lending/loan-approval/plain/plain.ttl",
    );
    one(
        "use-case-packaging-invalid",
        TWICE,
        "use-case/lending/loan-approval/twice/twice.ttl",
    );
    one(
        "use-case-part-parent-elsewhere",
        ORPHAN,
        "use-case/orphan/orphan.ttl",
    );
    assert_eq!(built.reported(), [
        "use-case-packaging-contradiction",
        "use-case-packaging-invalid",
        "use-case-packaging-undecided",
        "use-case-part-parent-elsewhere",
    ]);

    // Each of them is packaged alone, and the draft has no package.
    let packages = built.packages().await?;
    let node = |iri: &str| NamedNode::new_unchecked(iri);
    for use_case in [ROOT, UNDER_CAPABILITY, PLAIN, TWICE, ORPHAN] {
        assert_eq!(
            packages.packaging(&node(use_case)),
            Some(Packaging::Alone),
            "{use_case}"
        );
        assert_eq!(included(package(&packages, use_case)), [""; 0]);
    }
    assert_eq!(
        packages.refusal(&node(DRAFT)),
        Some(PackageRefusal::WithoutEkgid)
    );
    let loan_approval = package(&packages, LOAN_APPROVAL);
    assert_eq!(
        loan_approval.left_out_parts().collect::<Vec<_>>(),
        [&node(DRAFT)]
    );
    assert_eq!(
        separate(loan_approval),
        sorted([FRAUD_SCREENING, PLAIN, TWICE])
    );
    assert!(loan_approval.files().iter().all(|file| {
        !file.path.as_str().contains("/draft/") &&
            !file.path.as_str().contains("/plain/")
    }));
    // The pages are built all the same, that of the draft too.
    let site = built.output().join("site");
    let pages: Vec<_> = tree(&site)?
        .into_iter()
        .filter(|(path, _)| path.ends_with("index.html"))
        .map(|(_, page)| String::from_utf8_lossy(&page).into_owned())
        .collect();
    for label in ["Draft", "Root", "Orphan", "Twice", "Loan Approval"] {
        assert!(
            pages
                .iter()
                .any(|page| page.contains(&format!("<title>{label} · "))),
            "{label}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn use_cases_without_an_ekgid_keep_their_pages_and_get_no_package()
-> Result<()> {
    // The harbour, with web addresses where it has EKGIDs.
    let built = Built::new("use-cases", |source| {
        for (path, bytes) in tree(source)? {
            if path.extension().is_some_and(|kind| kind == "ttl") {
                let text = String::from_utf8(bytes)?
                    .replace("urn:uuid:", "https://harbour.example/id/");
                std::fs::write(path, text)?;
            }
        }
        Ok(())
    })
    .await?;
    assert!(!built.issues("ekgid-wrong").is_empty());
    let packages = built.packages().await?;
    assert!(packages.is_empty());
    assert_eq!(built.reported(), [""; 0]);
    let use_cases: Vec<_> = packages.use_cases().collect();
    assert!(!use_cases.is_empty());
    for (use_case, packaging) in use_cases {
        assert_eq!(
            packaging.refusal,
            Some(PackageRefusal::WithoutEkgid),
            "{use_case}"
        );
    }
    assert!(built.output().join("site/index.html").exists());
    Ok(())
}
