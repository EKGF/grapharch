//! The packages of a repository, decided from its use cases and its files.
use {
    super::{
        decision::Decision,
        files::{FileFacts, KeptFile},
        findings::Finding,
        tree::Tree,
    },
    grapharch_core::{
        ekgid::Ekgid,
        package::{
            FileRule,
            Package,
            PackageFile,
            PackagePart,
            PackageRefusal,
            Packages,
            PartStanding,
            UseCasePackaging,
        },
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// What a repository states about its use cases and their files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Facts {
    pub(super) tree:  Tree,
    pub(super) files: FileFacts,
    // bounded: the files that one build keeps.
    pub(super) kept:  Vec<KeptFile>,
}

/// The decided packages, and what is wrong with the use cases that have an
/// EKGID. A use case without one has no package whatever it states, and the
/// check of the EKGIDs reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Plan {
    pub(super) packages: Packages,
    // bounded: at most three findings of each use case.
    pub(super) findings: Vec<(NamedNode, Finding)>,
}

impl Facts {
    /// Decide the packages.
    pub(super) fn plan(&self) -> Plan {
        let tree = &self.tree;
        // bounded: the use cases, here and below.
        let decisions: BTreeMap<&NamedNode, Decision> = tree
            .cases
            .iter()
            .map(|(iri, case)| (iri, tree.decide(case)))
            .collect();
        let identified = |iri: &NamedNode| {
            tree.cases.get(iri).is_some_and(|case| case.identified(iri))
        };
        let parts = tree.parts();
        let owned = self.owned();
        let mut packages = Vec::new();
        let mut findings = Vec::new();
        let mut refusals: BTreeMap<&NamedNode, PackageRefusal> =
            BTreeMap::new();
        let mut held: BTreeSet<NamedNode> = BTreeSet::new();
        for (iri, case) in &tree.cases {
            if Ekgid::of(iri).is_none() {
                refusals.insert(iri, PackageRefusal::WithoutEkgid);
                continue;
            }
            if !case.identified(iri) {
                refusals.insert(iri, PackageRefusal::EkgidUsedTwice);
                continue;
            }
            let decision = &decisions[iri];
            findings.extend(
                decision
                    .findings
                    .iter()
                    .map(|finding| (iri.clone(), finding.clone())),
            );
            let Some(root) =
                Ekgid::of(iri).filter(|_| decision.packaging.alone())
            else {
                continue;
            };
            let found = self.parts_of(iri, &parts, &decisions, &identified);
            let files = Self::files_of(
                std::iter::once(iri).chain(
                    found
                        .iter()
                        .filter(|part| part.is_included())
                        .map(|part| &part.use_case),
                ),
                &owned,
            );
            let package = Package::new(root, found, files);
            if package.is_too_large() {
                refusals.insert(iri, PackageRefusal::TooLarge);
                findings.push((iri.clone(), Finding::TooLarge {
                    bytes: package.bytes(),
                }));
                continue;
            }
            held.insert(iri.clone());
            held.extend(package.included_parts().map(|part| part.node()));
            packages.push(package);
        }
        let use_cases = decisions.iter().map(|(iri, decision)| {
            let refusal = refusals.get(iri).copied().or_else(|| {
                // A part that is packaged with its parent only, and that
                // no package holds.
                (!decision.packaging.alone() && !held.contains(*iri))
                    .then_some(PackageRefusal::WithoutContainer)
            });
            ((*iri).clone(), UseCasePackaging {
                packaging: decision.packaging,
                refusal,
            })
        });
        Plan {
            packages: Packages::new(packages, use_cases.collect::<Vec<_>>()),
            findings,
        }
    }

    /// The parts of the package of `root`: every use case that is reached
    /// through included parts only. The package stops at each part that is
    /// packaged alone.
    fn parts_of(
        &self,
        root: &NamedNode,
        parts: &BTreeMap<&NamedNode, Vec<&NamedNode>>,
        decisions: &BTreeMap<&NamedNode, Decision>,
        identified: &impl Fn(&NamedNode) -> bool,
    ) -> Vec<PackagePart> {
        let mut found: BTreeMap<&NamedNode, PartStanding> = BTreeMap::new(); // bounded: the use cases.
        let mut waiting = vec![root]; // bounded: the use cases.
        while let Some(above) = waiting.pop() {
            for part in parts.get(above).into_iter().flatten() {
                if *part == root || found.contains_key(part) {
                    continue;
                }
                let standing = if !decisions[part].packaging.with_parent() {
                    PartStanding::Separate
                } else if identified(part) {
                    waiting.push(part);
                    PartStanding::Included
                } else {
                    PartStanding::LeftOut
                };
                found.insert(part, standing);
            }
        }
        found
            .into_iter()
            .map(|(part, standing)| {
                PackagePart { use_case: part.clone(), standing }
            })
            .collect() // bounded: the use cases.
    }

    /// The files of each use case, with the rule that says so.
    fn owned(&self) -> BTreeMap<&NamedNode, Vec<(&KeptFile, FileRule)>> {
        let mut owned: BTreeMap<&NamedNode, Vec<(&KeptFile, FileRule)>> =
            BTreeMap::new(); // bounded: the files that one build keeps.
        for kept in &self.kept {
            if let Some((rule, owners)) = self.files.owners(&kept.path) {
                for owner in owners {
                    owned.entry(owner).or_default().push((kept, rule));
                }
            }
        }
        owned
    }

    /// The files of the use cases `held`, which one package holds. A file
    /// of several of them is there once.
    fn files_of<'a>(
        held: impl Iterator<Item = &'a NamedNode>,
        owned: &BTreeMap<&NamedNode, Vec<(&KeptFile, FileRule)>>,
    ) -> Vec<PackageFile> {
        let mut files: BTreeMap<&str, PackageFile> = BTreeMap::new(); // bounded: the files that one build keeps.
        for (kept, rule) in held.filter_map(|case| owned.get(case)).flatten() {
            files.entry(kept.path.as_str()).or_insert_with(|| {
                PackageFile {
                    file:    kept.file.clone(),
                    path:    kept.path.clone(),
                    rule:    *rule,
                    content: kept.content.clone(),
                }
            });
        }
        files.into_values().collect() // bounded: as `files`.
    }
}
