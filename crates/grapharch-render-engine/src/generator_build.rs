//! The generator build identity that this crate's build script derives from
//! the workspace checkout, for the CLI's long version.

/// The short build label, such as `0.2.64` or `0.2.64-dev+abc1234`.
pub const BUILD_LABEL: &str = env!("GRAPHARCH_BUILD_LABEL");

/// The build details shown below the label.
pub const BUILD_DETAILS: &str = env!("GRAPHARCH_BUILD_DETAILS");

/// The release channel the build belongs to.
pub const BUILD_CHANNEL: &str = env!("GRAPHARCH_BUILD_CHANNEL");

/// The CI build number, empty outside CI.
pub const BUILD_NUMBER: &str = env!("GRAPHARCH_BUILD_NUMBER");

/// The CI build attempt, empty outside CI.
pub const BUILD_ATTEMPT: &str = env!("GRAPHARCH_BUILD_ATTEMPT");

/// The URL of the CI run that built this, empty outside CI.
pub const BUILD_RUN_URL: &str = env!("GRAPHARCH_BUILD_RUN_URL");

/// The generator's Git revision, empty when it was not built from a checkout.
pub const GENERATOR_REVISION: &str = env!("GRAPHARCH_GENERATOR_REVISION");

/// `true` when the checkout the generator was built from had local changes.
pub const GENERATOR_MODIFIED: &str = env!("GRAPHARCH_GENERATOR_MODIFIED");
