//! The back-to-top control every page layout ends with.

/// A button shown once the reader has scrolled.
pub(super) struct BackToTop;

impl BackToTop {
    /// The hidden button and the call that reveals and drives it.
    pub(super) fn html() -> &'static str {
        "<button type=\"button\" class=\"back-to-top\" hidden><svg \
         aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\"><path \
         d=\"M13 20h-2V8l-5.5 5.5-1.42-1.42L12 4.16l7.92 7.92-1.42 1.42L13 \
         8z\"/></svg>Back to top</button><script \
         data-back-to-top>graphArch.backToTop()</script>"
    }
}
