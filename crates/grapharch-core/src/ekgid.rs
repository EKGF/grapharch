//! The EKGID: the identifier of a use case, persona, story, outcome and data
//! element. It is a UUID URN of version 7 in lower case, such as
//! `urn:uuid:01942b6e-7c1a-7f3e-9b52-4d8e6a10c3f7`, as the EKGF ontologies
//! require with their `EkgidShape` shapes.
//!
//! GraphArch checks the EKGIDs of a repository and makes a new one on
//! request. It never writes one to a source file, and a build never makes
//! one: it would be another one in every build.
use {
    oxrdf::NamedNode,
    std::{fmt, str::FromStr},
    uuid::Uuid,
};

/// What every EKGID starts with.
const PREFIX: &str = "urn:uuid:";
/// The lengths of the groups of hexadecimal digits of a UUID.
const GROUPS: [usize; 5] = [8, 4, 4, 4, 12];

/// A valid EKGID.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ekgid(String);

impl Ekgid {
    /// The EKGID that `text` spells, or the reason why it is none.
    pub fn try_new(text: &str) -> Result<Self, EkgidRefusal> {
        let lower = text.to_ascii_lowercase();
        let Some(uuid) = lower.strip_prefix(PREFIX) else {
            return Err(
                if ["http://", "https://"]
                    .iter()
                    .any(|scheme| lower.starts_with(scheme))
                {
                    EkgidRefusal::WebAddress
                } else {
                    EkgidRefusal::NotUuidUrn
                },
            );
        };
        let groups: Vec<&str> = uuid.split('-').collect(); // bounded: the groups of one identifier.
        let well_formed = groups.len() == GROUPS.len() &&
            groups.iter().zip(GROUPS).all(|(group, length)| {
                group.len() == length &&
                    group.bytes().all(|digit| digit.is_ascii_hexdigit())
            });
        if !well_formed {
            return Err(EkgidRefusal::Malformed);
        }
        if lower != text {
            return Err(EkgidRefusal::Capitals);
        }
        let first = |group: usize| char::from(groups[group].as_bytes()[0]);
        if first(2) != '7' {
            return Err(EkgidRefusal::Version(first(2)));
        }
        if !matches!(first(3), '8' | '9' | 'a' | 'b') {
            return Err(EkgidRefusal::Variant(first(3)));
        }
        Ok(Self(lower))
    }

    /// A new EKGID: the time of now in milliseconds, then random bits of the
    /// operating system. One process makes them in ascending order.
    pub fn mint() -> Self { Self(format!("{PREFIX}{}", Uuid::now_v7())) }

    /// The EKGID that `thing` has as its identifier, when it has one.
    pub fn of(thing: &NamedNode) -> Option<Self> {
        Self::try_new(thing.as_str()).ok()
    }

    /// The thing that the EKGID identifies.
    pub fn node(&self) -> NamedNode { NamedNode::new_unchecked(&self.0) }

    /// The EKGID as it is written: `urn:uuid:` and the UUID in lower case.
    pub fn as_str(&self) -> &str { &self.0 }

    /// The time the EKGID starts with, in milliseconds since 1970. It is the
    /// time of creation only when its maker kept to the rule, so nothing may
    /// depend on it.
    pub fn unix_milliseconds(&self) -> u64 {
        self.0[PREFIX.len()..]
            .bytes()
            .filter(u8::is_ascii_hexdigit)
            .take(12)
            .fold(0, |time, digit| {
                let value = match digit {
                    b'0'..=b'9' => digit - b'0',
                    _ => digit - b'a' + 10,
                };
                time << 4 | u64::from(value)
            })
    }
}

impl fmt::Display for Ekgid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for Ekgid {
    type Err = EkgidRefusal;

    fn from_str(text: &str) -> Result<Self, Self::Err> { Self::try_new(text) }
}

/// Why an identifier is no EKGID. Its text completes "… is no EKGID: ".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EkgidRefusal {
    /// An `http:` or `https:` IRI, also one that ends in a UUID.
    WebAddress,
    /// Any other identifier that does not start with `urn:uuid:`.
    NotUuidUrn,
    /// What follows `urn:uuid:` does not have the form of a UUID.
    Malformed,
    /// A capital in `urn:uuid:` or in the UUID.
    Capitals,
    /// A UUID of another version, which is this digit.
    Version(char),
    /// A UUID of another variant: its fourth group starts with this digit.
    Variant(char),
}

impl fmt::Display for EkgidRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WebAddress => {
                f.write_str("it is a web address, and an EKGID is a UUID URN")
            },
            Self::NotUuidUrn => write!(f, "it does not start with {PREFIX}"),
            Self::Malformed => {
                write!(
                    f,
                    "what follows {PREFIX} is not a UUID of 8, 4, 4, 4 and 12 \
                     hexadecimal digits"
                )
            },
            Self::Capitals => {
                f.write_str("it has capitals, and an EKGID is in lower case")
            },
            Self::Version(version) => {
                write!(
                    f,
                    "it is a UUID of version {version}, and an EKGID is of \
                     version 7"
                )
            },
            Self::Variant(digit) => {
                write!(
                    f,
                    "its fourth group starts with {digit}, and that of an \
                     EKGID with 8, 9, a or b"
                )
            },
        }
    }
}

impl std::error::Error for EkgidRefusal {}

#[cfg(test)]
mod tests;
