//! The HTML elements of Markdown in a PDF.
use grapharch_core::markdown::elements::{Element, ElementTag};

/// The Typst markup of a tag. An emoji is its name between colons, because
/// the fonts of a PDF have no emoji; its caller leaves out the character.
pub(crate) fn markup(tag: &ElementTag) -> String {
    match tag {
        ElementTag::Start(element) => {
            match element {
                Element::Subscript => "#sub[",
                Element::Superscript => "#super[",
                Element::Key => {
                    "#box(stroke: 0.5pt + luma(160), inset: (x: 3pt), outset: \
                     (y: 2.5pt), radius: 2pt)[#text(size: 0.9em)["
                },
                Element::Marked => "#highlight[",
                Element::Added => "#underline[",
                Element::Removed => "#strike[",
                Element::Remark => "#emph[",
                Element::Emoji(alias) => {
                    return format!(
                        "#text({})",
                        super::markup::quote(&format!(":{alias}:"))
                    );
                },
                Element::Definitions => "#block(above: 10pt, below: 10pt)[",
                Element::Term => "#block(sticky: true, below: 4pt)[#strong[",
                Element::Definition => "#pad(left: 1.5em)[",
            }
        },
        ElementTag::End(element) => {
            match element {
                Element::Key => "]]",
                Element::Emoji(_) => "",
                Element::Term => "]]\n",
                Element::Definitions | Element::Definition => "]\n",
                _ => "]",
            }
        },
    }
    .to_owned()
}
