//! One package: a use case, its parts and its files.
use {
    super::{
        ekgid::Ekgid,
        file::PackageFile,
        part::{PackagePart, PartStanding},
    },
    crate::dataset::identity,
    oxrdf::NamedNode,
};

/// Most bytes of the files of one package. A larger package is not built.
pub const MAX_PACKAGE_BYTES: u64 = 64 * 1024 * 1024;

/// What is in the package of one use case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    root:  Ekgid,
    // bounded: the use cases below the root, of the facts one build reads.
    parts: Vec<PackagePart>,
    // bounded: the files that one build keeps.
    files: Vec<PackageFile>,
}

impl Package {
    /// The package of the use case `root`, with `parts` and `files` in any
    /// order.
    pub fn new(
        root: Ekgid,
        mut parts: Vec<PackagePart>,
        mut files: Vec<PackageFile>,
    ) -> Self {
        parts.sort();
        parts.dedup();
        files.sort_by(|one, other| one.path.cmp(&other.path));
        Self { root, parts, files }
    }

    /// The identifier of the package in the knowledge graph of `project`.
    /// It is not the name of the package, which a manifest states.
    pub fn iri(&self, project: &str) -> NamedNode {
        identity("package", &[project, self.root.as_str()])
    }

    /// The use case at the root of the package.
    pub fn use_case(&self) -> &Ekgid { &self.root }

    /// Every part, by its identifier.
    pub fn parts(&self) -> &[PackagePart] { &self.parts }

    fn standing(
        &self,
        standing: PartStanding,
    ) -> impl Iterator<Item = &PackagePart> {
        self.parts
            .iter()
            .filter(move |part| part.standing == standing)
    }

    /// The use cases whose files are inside the package beside those of
    /// the root: every included part, also a part of a part.
    pub fn included_parts(&self) -> impl Iterator<Item = Ekgid> + '_ {
        self.standing(PartStanding::Included)
            .filter_map(PackagePart::ekgid)
    }

    /// The parts at which the package stops, because they are packaged
    /// alone. Each becomes a dependency on a separate part when it has a
    /// package, and is otherwise named as a part without one.
    pub fn separate_parts(&self) -> impl Iterator<Item = &NamedNode> {
        self.standing(PartStanding::Separate)
            .map(|part| &part.use_case)
    }

    /// The parts that are packaged with their parent but are not inside,
    /// because they have no EKGID of their own.
    pub fn left_out_parts(&self) -> impl Iterator<Item = &NamedNode> {
        self.standing(PartStanding::LeftOut)
            .map(|part| &part.use_case)
    }

    /// Whether the files of `use_case` are inside: it is the root or an
    /// included part.
    pub fn holds(&self, use_case: &NamedNode) -> bool {
        self.root.as_str() == use_case.as_str() ||
            self.standing(PartStanding::Included)
                .any(|part| &part.use_case == use_case)
    }

    /// The files, in the order of their paths.
    pub fn files(&self) -> &[PackageFile] { &self.files }

    /// The files that are named without their bytes, because each is above
    /// the size of one file.
    pub fn files_left_out(&self) -> impl Iterator<Item = &PackageFile> {
        self.files.iter().filter(|file| !file.is_kept())
    }

    /// The files that say nothing that is recognised, which a build report
    /// lists so that the author sees what is handed out.
    pub fn unrecognised_files(&self) -> impl Iterator<Item = &PackageFile> {
        self.files.iter().filter(|file| !file.is_recognised())
    }

    /// The bytes of the files of the package.
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(PackageFile::bytes).sum()
    }

    /// Whether the files have more bytes than one package may have.
    pub fn is_too_large(&self) -> bool { self.bytes() > MAX_PACKAGE_BYTES }
}
