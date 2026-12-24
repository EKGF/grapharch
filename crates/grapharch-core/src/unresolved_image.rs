//! An image that a page shows but the publication cannot: its reader gets the
//! alternative text or caption, and a quality issue names the page.
use crate::diagnostics::{Diagnostic, Severity};

/// Why an image is not published.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnresolvedImage {
    /// Its file does not exist.
    Missing,
    /// Its path is no plain path within the documentation root.
    Outside,
    /// It is no readable SVG, PNG or JPEG file.
    Unsupported,
    /// Its address is neither a relative path nor an HTTPS URL.
    Address,
    /// Its file was collected, but failed validation.
    NotPublished,
    /// No collector of the project's definitions retains it.
    Undeclared,
}

impl UnresolvedImage {
    /// Stable diagnostic code.
    pub const CODE: &'static str = "image-unresolved";

    fn reason(self) -> &'static str {
        match self {
            Self::Missing => "its file does not exist",
            Self::Outside => {
                "its path is not a plain path inside the documentation root"
            },
            Self::Unsupported => "it is not a readable SVG, PNG or JPEG file",
            Self::Address => {
                "its address is neither a relative path nor an HTTPS URL"
            },
            Self::NotPublished => "it could not be published",
            Self::Undeclared => "no ga:ImageCollector use retains it",
        }
    }

    fn fix(self) -> &'static str {
        match self {
            Self::Missing => "Add the file, or correct the path",
            Self::Outside => {
                "Move the image inside the documentation root and use its path \
                 without a query or fragment"
            },
            Self::Unsupported => "Export the image as SVG, PNG or JPEG",
            Self::Address => {
                "Keep the image in a file beside the page, or use its HTTPS URL"
            },
            Self::NotPublished => {
                "Fix the image file, whose own quality issue has the cause"
            },
            Self::Undeclared => {
                "Declare a ga:ImageCollector use with this ga:asset"
            },
        }
    }

    /// The issue of the page that shows `image`, still without its location.
    pub fn issue(self, image: &str) -> Diagnostic {
        // bounded: a data: URL can be as long as its page.
        let shown: String = image.chars().take(200).collect();
        Diagnostic::new(
            Severity::Error,
            Self::CODE,
            format!(
                "image {shown} is not shown: {}; its alternative text is \
                 shown instead",
                self.reason()
            ),
            shown,
        )
        .suggest(self.fix())
    }
}
