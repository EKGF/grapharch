//! Who says what a use case has.
use super::contents::Stated;

/// Who says that a use case has a thing.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    This,
    Stories,
    /// It owns a persona, which does not say that it involves it.
    Owner,
    Beneath,
    StoriesBeneath,
    OwnerBeneath,
}

impl Source {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::This => "This use case",
            Self::Stories => "Its stories",
            Self::Owner => "Owned by this use case",
            Self::Beneath => "Use cases beneath",
            Self::StoriesBeneath => "Stories beneath",
            Self::OwnerBeneath => "Owned by use cases beneath",
        }
    }

    /// Who says so in the use case that `stated` is of.
    pub(super) fn of(
        stated: &Stated,
        beneath: bool,
    ) -> impl Iterator<Item = Self> {
        let [case, stories, owner] = if beneath {
            [Self::Beneath, Self::StoriesBeneath, Self::OwnerBeneath]
        } else {
            [Self::This, Self::Stories, Self::Owner]
        };
        let by_story = !stated.stories.is_empty();
        [
            (stated.by_case, case),
            (by_story, stories),
            (!stated.by_case && !by_story, owner),
        ]
        .into_iter()
        .filter_map(|(holds, source)| holds.then_some(source))
    }
}
