//! The EKGID of a packaged use case: a UUID URN of version 7 in lower case.
//!
//! This is the least that deciding the packages needs. The check of every
//! EKGID of a repository, which also reports why an identifier is none, has
//! its own `Ekgid`; this one has the same constructor and accessor, so that
//! it can be replaced by that one.
use {oxrdf::NamedNode, std::fmt};

/// What every EKGID starts with.
const PREFIX: &str = "urn:uuid:";
/// The lengths of the groups of hexadecimal digits of a UUID.
const GROUPS: [usize; 5] = [8, 4, 4, 4, 12];

/// A valid EKGID.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ekgid(String);

/// An identifier that is no EKGID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAnEkgid;

impl fmt::Display for NotAnEkgid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a UUID URN of version 7 in lower case")
    }
}

impl std::error::Error for NotAnEkgid {}

impl Ekgid {
    /// The EKGID that `text` spells.
    pub fn try_new(text: &str) -> Result<Self, NotAnEkgid> {
        let uuid = text.strip_prefix(PREFIX).ok_or(NotAnEkgid)?;
        let mut groups = uuid.split('-');
        for length in GROUPS {
            let group = groups.next().ok_or(NotAnEkgid)?;
            let digits = group
                .bytes()
                .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'));
            if group.len() != length || !digits {
                return Err(NotAnEkgid);
            }
        }
        let digit = |at: usize| uuid.as_bytes()[at];
        // The version starts the third group and the variant the fourth.
        if groups.next().is_some() ||
            digit(14) != b'7' ||
            !matches!(digit(19), b'8' | b'9' | b'a' | b'b')
        {
            return Err(NotAnEkgid);
        }
        Ok(Self(text.to_owned()))
    }

    /// The EKGID that identifies `thing`, if its identifier is one.
    pub fn of(thing: &NamedNode) -> Option<Self> {
        Self::try_new(thing.as_str()).ok()
    }

    /// The EKGID as it is written: `urn:uuid:` and the UUID in lower case.
    pub fn as_str(&self) -> &str { &self.0 }

    /// The thing that the EKGID identifies.
    pub fn node(&self) -> NamedNode { NamedNode::new_unchecked(&self.0) }
}

impl fmt::Display for Ekgid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
