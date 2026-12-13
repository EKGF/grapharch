//! Present semantic GFM callouts without interpreting marker strings as HTML.
use pulldown_cmark::BlockQuoteKind;

pub(in crate::publication::renderers) fn label(
    kind: BlockQuoteKind,
) -> &'static str {
    match kind {
        BlockQuoteKind::Note => "Note",
        BlockQuoteKind::Tip => "Tip",
        BlockQuoteKind::Important => "Important",
        BlockQuoteKind::Warning => "Warning",
        BlockQuoteKind::Caution => "Caution",
    }
}
