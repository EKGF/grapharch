//! Why a declared `ga:Umbrella` cannot be presented. Umbrella navigation has
//! no defaults: each defect is reported against the resource that has it.
use {oxrdf::NamedNode, std::fmt};

#[derive(Debug)]
pub(crate) enum UmbrellaError {
    /// The `ga:umbrella` value is a blank node or literal.
    NotIdentified,
    /// The subject declares more than one `ga:umbrella`.
    Ambiguous(NamedNode),
    /// The umbrella is not typed `ga:Umbrella`.
    Untyped(NamedNode),
    /// A required property is absent or empty.
    Missing { subject: NamedNode, property: &'static str },
    /// The selected skin has no two-level header.
    UnsupportedSkin(NamedNode),
}

impl fmt::Display for UmbrellaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotIdentified => {
                formatter
                    .write_str("ga:umbrella must name an identified resource")
            },
            Self::Ambiguous(subject) => {
                write!(
                    formatter,
                    "{subject} declares more than one ga:umbrella"
                )
            },
            Self::Untyped(umbrella) => {
                write!(
                    formatter,
                    "umbrella {umbrella} is not a declared ga:Umbrella"
                )
            },
            Self::Missing { subject, property } => {
                write!(
                    formatter,
                    "umbrella resource {subject} requires {property}"
                )
            },
            Self::UnsupportedSkin(theme) => {
                write!(
                    formatter,
                    "website theme {theme} has no umbrella header; \
                     ga:umbrella is supported by the EKGF and EKGF project \
                     skins"
                )
            },
        }
    }
}

impl std::error::Error for UmbrellaError {}
