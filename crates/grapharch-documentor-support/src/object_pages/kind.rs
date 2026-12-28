//! What a kind of thing says about itself, for the pages of its things.
use std::fmt::Debug;

/// A kind of thing with a page of its own and one page for each part of it.
pub trait ObjectKind: Copy + Debug + Ord {
    /// The parts that things of this kind are described in.
    type Part: ObjectPart;

    /// The documentor of the kind, in the identities of the pages and rails
    /// it writes.
    const DOCUMENTOR: &'static str;

    /// The first route segment of its pages.
    fn root(&self) -> &str;

    /// The parts it is described in, in the order of its rail.
    fn parts(&self) -> &[Self::Part];
}

/// One part of a thing: a page and a rail entry.
pub trait ObjectPart: Copy + Debug + Eq {
    /// The part that is on the page of the thing itself.
    const OVERVIEW: Self;

    /// The name of the part.
    fn label(&self) -> &'static str;

    /// The part's route beneath the page of its thing. No slug is `-`, so a
    /// part never has the address of another thing.
    fn segment(&self) -> &'static str;

    /// The line of Markdown that starts the part.
    fn heading(&self) -> String { format!("## {}", self.label()) }

    /// The part's route when the thing's own page is at `route`.
    fn beneath(&self, route: &str) -> String {
        format!("{route}{}", self.segment())
    }
}
