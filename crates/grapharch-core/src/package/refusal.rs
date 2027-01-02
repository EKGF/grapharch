//! Why a use case has no package, although it is not just a part that is
//! packaged with its parent only.

/// Why a use case is in no package, or has none of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PackageRefusal {
    /// Its identifier is no EKGID, so nothing can name its package.
    WithoutEkgid,
    /// Several files define a use case with its EKGID.
    EkgidUsedTwice,
    /// Its files have more bytes than one package may have.
    TooLarge,
    /// It is packaged with its parent only, and no package holds that
    /// parent.
    WithoutContainer,
}

impl PackageRefusal {
    /// The reasons.
    pub const ALL: [Self; 4] = [
        Self::WithoutEkgid,
        Self::EkgidUsedTwice,
        Self::TooLarge,
        Self::WithoutContainer,
    ];

    /// The local name of the individual of GraphArch that names the reason.
    pub const fn local(self) -> &'static str {
        match self {
            Self::WithoutEkgid => "PackageWithoutEkgid",
            Self::EkgidUsedTwice => "PackageEkgidUsedTwice",
            Self::TooLarge => "PackageTooLarge",
            Self::WithoutContainer => "PackageWithoutContainer",
        }
    }

    /// The reason that the individual with the local name `local` names.
    pub fn of_local(local: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.local() == local)
    }

    /// The reason in a sentence about the use case.
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::WithoutEkgid => "its identifier is no EKGID",
            Self::EkgidUsedTwice => "several files define its EKGID",
            Self::TooLarge => "its files are larger than one package may be",
            Self::WithoutContainer => {
                "it is packaged with its parent only, and its parent is in no \
                 package"
            },
        }
    }
}
