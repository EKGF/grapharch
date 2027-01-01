//! The packages of one repository, and how each use case is packaged.
use {
    super::{
        ekgid::Ekgid,
        model::Package,
        packaging::Packaging,
        refusal::PackageRefusal,
    },
    oxrdf::NamedNode,
    std::collections::BTreeMap,
};

/// How one use case is packaged, and why it has no package when it should
/// have one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UseCasePackaging {
    /// The packaging that applies: its own, the default of its stereotype,
    /// or what its place in the tree requires.
    pub packaging: Packaging,
    /// Why no package is built that the packaging asks for.
    pub refusal:   Option<PackageRefusal>,
}

/// What is in each package of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Packages {
    // bounded: the use cases of the facts one build reads, in both maps.
    packages:  BTreeMap<Ekgid, Package>,
    use_cases: BTreeMap<NamedNode, UseCasePackaging>,
}

impl Packages {
    /// The `packages`, and how each of the `use_cases` is packaged.
    pub fn new(
        packages: impl IntoIterator<Item = Package>,
        use_cases: impl IntoIterator<Item = (NamedNode, UseCasePackaging)>,
    ) -> Self {
        Self {
            packages:  packages
                .into_iter()
                .map(|package| (package.use_case().clone(), package))
                .collect(),
            use_cases: use_cases.into_iter().collect(),
        }
    }

    /// Whether the repository has no package.
    pub fn is_empty(&self) -> bool { self.packages.is_empty() }

    /// The packages, in the order of the EKGIDs of their use cases.
    pub fn iter(&self) -> impl Iterator<Item = &Package> {
        self.packages.values()
    }

    /// The package of `use_case` itself, if it has one.
    pub fn of(&self, use_case: &Ekgid) -> Option<&Package> {
        self.packages.get(use_case)
    }

    /// The packages that hold the files of `use_case`: its own, and those
    /// that include it as a part. The page of a use case offers these.
    pub fn holding<'a>(
        &'a self,
        use_case: &'a NamedNode,
    ) -> impl Iterator<Item = &'a Package> {
        self.iter().filter(move |package| package.holds(use_case))
    }

    /// Every use case, with how it is packaged.
    pub fn use_cases(
        &self,
    ) -> impl Iterator<Item = (&NamedNode, &UseCasePackaging)> {
        self.use_cases.iter()
    }

    /// How `use_case` is packaged.
    pub fn packaging(&self, use_case: &NamedNode) -> Option<Packaging> {
        self.use_cases.get(use_case).map(|found| found.packaging)
    }

    /// Why `use_case` has no package that its packaging asks for.
    pub fn refusal(&self, use_case: &NamedNode) -> Option<PackageRefusal> {
        self.use_cases.get(use_case)?.refusal
    }
}
