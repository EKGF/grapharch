//! What is in each package of a use case, as the knowledge graph has it: the
//! use case at its root, the parts that are inside it, the parts that are
//! packages of their own, and the files. A documentor decides this from the
//! collected use cases and files, and whatever builds a manifest, an archive
//! or a download reads it here and never decides it again.
//!
//! A package is an `ekg-package:Package` with its `ekg-package:artifact` and
//! each `ekg-package:includedPart`; what the Package Ontology has no term
//! for, such as the files and the reason why a use case has no package, is
//! stated with terms of GraphArch.
mod ekgid;
mod file;
mod model;
mod packaging;
mod part;
mod path;
mod read;
mod refusal;
mod set;
mod terms;
mod write;

pub use {
    ekgid::{Ekgid, NotAnEkgid},
    file::{FileRule, PackageFile},
    model::{MAX_PACKAGE_BYTES, Package},
    packaging::Packaging,
    part::{PackagePart, PartStanding},
    path::{PackagePath, UnsafePackagePath},
    refusal::PackageRefusal,
    set::{Packages, UseCasePackaging},
    terms::PROCESSOR,
};

#[cfg(test)]
mod tests;
