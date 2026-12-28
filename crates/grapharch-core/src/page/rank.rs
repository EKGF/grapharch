//! Which of several pages goes first when only one can have something, such
//! as an address.
use super::{PageFormat, route};

/// The place of a page among others. A page that states its address goes
/// first; then a Markdown page before an MDX page, another page before a
/// README, and the first in path order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PageRank {
    /// Whether the address follows from the file's name, and is not one that
    /// the page or the build states.
    by_name: bool,
    format:  PageFormat,
    /// Whether it is the README of a folder, which often has an index page
    /// for its website.
    readme:  bool,
    /// With `/` on every system.
    path:    String,
}

impl PageRank {
    /// The rank of the page at `path`, relative to the website's source, with
    /// `address`.
    pub fn new(path: String, format: PageFormat, address: &str) -> Self {
        Self {
            by_name: route(&path, None).is_ok_and(|own| own == address),
            format,
            readme: PageFormat::stem(&path)
                .is_some_and(|stem| stem.rsplit('/').next() == Some("README")),
            path,
        }
    }

    pub fn path(&self) -> &str { &self.path }

    pub fn into_path(self) -> String { self.path }
}
