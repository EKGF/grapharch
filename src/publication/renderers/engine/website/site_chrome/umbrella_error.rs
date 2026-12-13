//! Why a declared `ga:Umbrella` cannot be presented. Umbrella navigation has
//! no defaults: each defect is reported against the resource that has it.
use {oxrdf::NamedNode, std::fmt};

#[derive(Debug)]
pub(in crate::publication::renderers::engine::website) enum UmbrellaError {
    /// The `ga:umbrella` value is a blank node or literal.
    NotIdentified,
    /// The subject declares more than one `ga:umbrella`.
    Ambiguous(NamedNode),
    /// The umbrella is not typed `ga:Umbrella`.
    Untyped(NamedNode),
    /// A required property is absent or empty.
    Missing { subject: NamedNode, property: &'static str },
    /// The umbrella lists no member projects.
    NoMembers(NamedNode),
    /// The umbrella lists more members than a switcher presents.
    TooManyMembers(NamedNode),
    /// Two members share a `ga:order`.
    DuplicateOrder(NamedNode),
    /// Several members claim the publishing project's repository.
    AmbiguousCurrent(NamedNode),
    /// The selected skin has no two-level header.
    UnsupportedSkin(NamedNode),
    /// The subject declares both `ga:umbrella` and `ga:umbrellaSource`.
    SelectedTwice(NamedNode),
    /// The `ga:umbrellaSource` reference was never collected, so it names no
    /// umbrella.
    SourceNotCollected(NamedNode),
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
            Self::NoMembers(umbrella) => {
                write!(
                    formatter,
                    "umbrella {umbrella} declares no ga:umbrellaMember"
                )
            },
            Self::TooManyMembers(umbrella) => {
                write!(
                    formatter,
                    "umbrella {umbrella} exceeds {} members",
                    super::umbrella::MAX_MEMBERS
                )
            },
            Self::DuplicateOrder(umbrella) => {
                write!(
                    formatter,
                    "umbrella {umbrella} members require distinct ga:order \
                     values"
                )
            },
            Self::AmbiguousCurrent(umbrella) => {
                write!(
                    formatter,
                    "several members of umbrella {umbrella} declare the \
                     publishing project's ga:repository"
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
            Self::SelectedTwice(subject) => {
                write!(
                    formatter,
                    "{subject} declares both ga:umbrella and \
                     ga:umbrellaSource; select the family once"
                )
            },
            Self::SourceNotCollected(reference) => {
                write!(
                    formatter,
                    "umbrella source {reference} was not collected; this \
                     build reads no ga:umbrellaSource"
                )
            },
        }
    }
}

impl std::error::Error for UmbrellaError {}
