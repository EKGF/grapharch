//! Who can read a website, and so which repositories it may name.
use {
    super::super::forge_api::Visibility,
    serde::{Deserialize, Serialize},
};

/// The readers of a website, from the widest to the narrowest.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
)]
pub(super) enum Audience {
    Public,
    Internal,
    Private,
}

impl Audience {
    /// The audience of a website built from repositories of these
    /// visibilities. The widest applies, and an unknown visibility is public,
    /// as is a website of which no repository is known.
    pub(super) fn of(
        visibilities: impl IntoIterator<Item = Option<Visibility>>,
    ) -> Self {
        visibilities
            .into_iter()
            .map(|visibility| {
                match visibility {
                    Some(Visibility::Internal) => Self::Internal,
                    Some(Visibility::Private) => Self::Private,
                    Some(Visibility::Public) | None => Self::Public,
                }
            })
            .min()
            .unwrap_or(Self::Public)
    }

    /// Whether a website may name a repository. A private one is named only on
    /// a private website whose project names it.
    pub(super) fn admits(
        self,
        visibility: Option<Visibility>,
        named: bool,
    ) -> bool {
        match visibility {
            Some(Visibility::Public) => true,
            Some(Visibility::Internal) => self >= Self::Internal,
            Some(Visibility::Private) => self == Self::Private && named,
            None => false,
        }
    }
}
