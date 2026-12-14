//! Openly licensed fonts embedded in every PDF compiler and diagram
//! renderer; host fonts are never used. See `fonts/README.md` for sources,
//! hashes and licenses.

/// Liberation Sans Regular, which diagrams measure and paint text with.
pub const LIBERATION_SANS_REGULAR: &[u8] =
    include_bytes!("fonts/LiberationSans-Regular.ttf");

/// Liberation Sans Bold.
pub const LIBERATION_SANS_BOLD: &[u8] =
    include_bytes!("fonts/LiberationSans-Bold.ttf");

/// Roboto, the community website skin's font and Fletcher's diagram font.
pub const ROBOTO: &[u8] = include_bytes!("fonts/roboto/roboto.ttf");

/// The SIL Open Font License that Roboto is distributed under.
pub const ROBOTO_LICENSE: &[u8] = include_bytes!("fonts/roboto/OFL.txt");

/// Roboto's copyright notice.
pub const ROBOTO_NOTICE: &[u8] = include_bytes!("fonts/roboto/NOTICE.txt");

/// bounded: twelve fixed font files.
pub const EMBEDDED: [&[u8]; 12] = [
    LIBERATION_SANS_REGULAR,
    LIBERATION_SANS_BOLD,
    include_bytes!("fonts/LiberationSans-Italic.ttf"),
    include_bytes!("fonts/LiberationSans-BoldItalic.ttf"),
    include_bytes!("fonts/LiberationSerif-Regular.ttf"),
    include_bytes!("fonts/LiberationSerif-Bold.ttf"),
    include_bytes!("fonts/LiberationSerif-Italic.ttf"),
    include_bytes!("fonts/LiberationSerif-BoldItalic.ttf"),
    include_bytes!("fonts/LiberationMono-Regular.ttf"),
    include_bytes!("fonts/LiberationMono-Bold.ttf"),
    include_bytes!("fonts/LiberationMono-Italic.ttf"),
    include_bytes!("fonts/LiberationMono-BoldItalic.ttf"),
];
