//! The example of the design: Loan Approval, a use case under the
//! capability Lending, with the three ways of packaging among its parts.
use {
    crate::packages::{
        files::KeptFile,
        plan::Facts,
        stereotypes::{Stereotype, Stereotypes},
        tree::Case,
    },
    grapharch_core::{
        original_file::{OriginalContent, Retained},
        package::{PackagePath, Packaging},
    },
    oxrdf::NamedNode,
    std::collections::BTreeSet,
};

pub(super) const LENDING: &str =
    "urn:uuid:01942b6e-7c1a-733e-8c8d-9d589c9ec5ec";
pub(super) const LOAN_APPROVAL: &str =
    "urn:uuid:01942b6e-7c1a-740d-8508-b33bd0a9425b";
pub(super) const CREDIT_CHECK: &str =
    "urn:uuid:01942b6e-7c1a-70af-8f7c-fe52bdb7f370";
pub(super) const AFFORDABILITY_RULES: &str =
    "urn:uuid:01942b6e-7c1a-7ed1-8eca-ea9b3629718d";
pub(super) const FRAUD_SCREENING: &str =
    "urn:uuid:01942b6e-7c1a-718c-851c-12973501fcca";
pub(super) const DEVICE_CHECK: &str =
    "urn:uuid:01942b6e-7c1a-7d21-80cc-be26eed7578a";

/// The stereotypes of the Use Case Ontology that the example uses.
pub(super) const USE_CASE: &str =
    "https://ekgf.org/ontology/use-case#UseCaseStereoTypeUseCase";
pub(super) const CAPABILITY: &str =
    "https://ekgf.org/ontology/use-case#UseCaseStereoTypeBusinessCapability";
pub(super) const APPLICATION: &str =
    "https://ekgf.org/ontology/use-case#UseCaseStereoTypeApplication";

pub(super) fn node(iri: &str) -> NamedNode { NamedNode::new_unchecked(iri) }

/// A stereotype that states `can_include_parts` and `default`, and is a
/// kind of `kinds_of`.
pub(super) fn stereotype(
    kinds_of: &[&str],
    can_include_parts: Option<bool>,
    default: Option<Packaging>,
) -> Stereotype {
    Stereotype {
        kinds_of:          kinds_of.iter().map(|kind| node(kind)).collect(),
        can_include_parts: can_include_parts.into_iter().map(Some).collect(),
        default_packaging: default.into_iter().map(Some).collect(),
    }
}

/// The three stereotypes with the rules that the Use Case Ontology gives
/// them.
pub(super) fn stereotypes() -> Stereotypes {
    Stereotypes(
        [
            (
                USE_CASE,
                stereotype(&[], Some(true), Some(Packaging::WithParentOnly)),
            ),
            (
                CAPABILITY,
                stereotype(&[], Some(false), Some(Packaging::Alone)),
            ),
            (
                APPLICATION,
                stereotype(&[], Some(true), Some(Packaging::Alone)),
            ),
        ]
        .into_iter()
        .map(|(iri, rules)| (node(iri), rules))
        .collect(),
    )
}

/// A use case of `stereotype` under `parent` that states `packaging` and
/// is defined in `file`.
pub(super) fn case(
    parent: Option<&str>,
    stereotype: Option<&str>,
    packaging: Option<Packaging>,
    file: &str,
) -> Case {
    Case {
        parents:     parent.into_iter().map(node).collect(),
        stereotypes: stereotype.into_iter().map(node).collect(),
        stated:      packaging.into_iter().map(Some).collect(),
        files:       BTreeSet::from([file.to_owned()]),
    }
}

pub(super) fn kept(path: &str, size: u64) -> KeptFile {
    KeptFile {
        file:    node(&format!("urn:example:file:{path}")),
        path:    PackagePath::try_new(path).unwrap(),
        content: Retained::Kept(OriginalContent {
            version: node(&format!("urn:example:version:{path}")),
            size,
            digest: "0".repeat(64),
        }),
    }
}

impl Facts {
    /// Add the use case `iri`, which its `file` defines in the directory of
    /// that file.
    pub(super) fn with(mut self, iri: &str, case: Case) -> Self {
        for file in &case.files {
            let path = PackagePath::try_new(file).unwrap();
            if !path.directory().is_empty() {
                self.files
                    .directories
                    .entry(path.directory().to_owned())
                    .or_default()
                    .insert(node(iri));
            }
            self.files
                .defines
                .entry(file.clone())
                .or_default()
                .insert(node(iri));
            if !self.kept.iter().any(|kept| kept.path == path) {
                self.kept.push(kept(file, 100));
            }
        }
        self.tree.cases.insert(node(iri), case);
        self
    }

    /// Add files that say nothing that is recognised, of 10 bytes each.
    pub(super) fn with_files(mut self, paths: &[&str]) -> Self {
        self.kept.extend(paths.iter().map(|path| kept(path, 10)));
        self
    }
}

/// The example tree. Credit Check says what the default says too, and
/// Device Check says nothing.
pub(super) fn example() -> Facts {
    let mut facts = Facts::default();
    facts.tree.stereotypes = stereotypes();
    let use_case = Some(USE_CASE);
    facts
        .with(
            LENDING,
            case(
                None,
                Some(CAPABILITY),
                None,
                "lending/lending.ttl",
            ),
        )
        .with(
            LOAN_APPROVAL,
            case(
                Some(LENDING),
                use_case,
                None,
                "lending/loan-approval/loan-approval.ttl",
            ),
        )
        .with(
            CREDIT_CHECK,
            case(
                Some(LOAN_APPROVAL),
                use_case,
                Some(Packaging::WithParentOnly),
                "lending/loan-approval/credit-check/credit-check.ttl",
            ),
        )
        .with(
            AFFORDABILITY_RULES,
            case(
                Some(LOAN_APPROVAL),
                use_case,
                Some(Packaging::WithParentAndAlone),
                "lending/loan-approval/affordability-rules/\
                 affordability-rules.ttl",
            ),
        )
        .with(
            FRAUD_SCREENING,
            case(
                Some(LOAN_APPROVAL),
                use_case,
                Some(Packaging::Alone),
                "lending/loan-approval/fraud-screening/fraud-screening.ttl",
            ),
        )
        .with(
            DEVICE_CHECK,
            case(
                Some(FRAUD_SCREENING),
                use_case,
                None,
                "lending/loan-approval/fraud-screening/device-check/\
                 device-check.ttl",
            ),
        )
        .with_files(&[
            "lending/README.md",
            "lending/loan-approval/approval-limits.xlsx",
            "lending/loan-approval/credit-check/bureau-codes.csv",
            "lending/loan-approval/affordability-rules/rules.xlsx",
            "lending/loan-approval/fraud-screening/signals.csv",
            "lending/loan-approval/fraud-screening/device-check/devices.csv",
            "reference/stereotypes.ttl",
        ])
}
