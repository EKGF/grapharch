//! Measures as bars with their text, and the values of a list's columns.
use {
    crate::markup::html_escape,
    grapharch_core::measure::{Measure, NOT_STATED},
    pulldown_cmark::{CowStr, Event, TagEnd},
    std::fmt::Write,
};

/// The bar and text of a code span, or the code span when it is no measure.
pub(super) fn code(text: CowStr<'_>) -> Event<'_> {
    match Measure::parse(&text) {
        Some(measure) => Event::InlineHtml(html(&measure).into()),
        None => Event::Code(text),
    }
}

/// The bar, which only sighted readers see, and the words, which say all.
fn html(measure: &Measure) -> String {
    let unstated = |index: usize| {
        matches!(measure, Measure::Counts { parts, .. }
            if parts[index].label == NOT_STATED)
    };
    let class = |index: usize| {
        if unstated(index) {
            "ga-unstated".to_owned()
        } else {
            format!("ga-part-{}", index.min(3) + 1)
        }
    };
    let mut html = String::from(
        "<span class=\"ga-measure\"><span class=\"ga-bar\" \
         aria-hidden=\"true\">",
    );
    for (index, share) in measure.shares().into_iter().enumerate() {
        if share > 0.0 {
            let _ = write!(
                html,
                "<span class=\"{}\" style=\"width:{share:.2}%\"></span>",
                class(index)
            );
        }
    }
    html.push_str("</span><span class=\"ga-measure-text\">");
    match measure {
        Measure::Counts { parts, .. }
            if parts.iter().any(|part| !part.label.is_empty()) =>
        {
            let text = measure.to_string();
            for (index, (part, words)) in
                parts.iter().zip(text.split(" · ")).enumerate()
            {
                // Nothing has the value of a part that is empty.
                let value = if part.count > 0 {
                    format!(
                        " data-value=\"{}\"",
                        html_escape(&heading(&part.label))
                    )
                } else {
                    String::new()
                };
                let _ = write!(
                    html,
                    "{}<span class=\"ga-part {}\"{value}>{}</span>",
                    if index > 0 {
                        "<span class=\"ga-and\"> · </span>"
                    } else {
                        ""
                    },
                    class(index),
                    html_escape(words)
                );
            }
        },
        _ => html.push_str(&html_escape(&measure.to_string())),
    }
    html.push_str("</span></span>");
    html
}

/// `label` as the name of a value, which starts with a capital.
fn heading(label: &str) -> String {
    let mut rest = label.chars();
    rest.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(rest).collect()
    })
}

/// The emphasized text that `input` continues with, as one value of its
/// column.
pub(super) fn value<'a>(
    input: &mut impl Iterator<Item = Event<'a>>,
) -> Event<'a> {
    let mut text = String::new();
    for event in input {
        match event {
            Event::End(TagEnd::Emphasis) => break,
            Event::Text(part) | Event::Code(part) => text.push_str(&part),
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            _ => {},
        }
    }
    let text = html_escape(&text);
    Event::InlineHtml(
        format!("<span data-value=\"{text}\">{text}</span>").into(),
    )
}

#[cfg(test)]
mod tests {
    use {
        grapharch_core::content_blocks::Boundary,
        pulldown_cmark::{Parser, html},
    };

    fn render(boundary: &Boundary, markdown: &str) -> String {
        let source = format!(
            "{}{markdown}\n{}",
            boundary.markdown().unwrap(),
            Boundary::End.markdown().unwrap()
        );
        let mut output = String::new();
        html::push_html(
            &mut output,
            super::super::events(Parser::new_ext(
                &source,
                grapharch_core::markdown::options(),
            ))
            .unwrap(),
        );
        output
    }

    #[test]
    fn a_measure_is_a_bar_with_its_words() {
        let score = render(&Boundary::Score, "**55%**\n\n- `1 of 4` `cargo`");
        assert!(
            score.contains(
                "<span class=\"ga-bar\" aria-hidden=\"true\"><span \
                 class=\"ga-part-1\" \
                 style=\"width:25.00%\"></span></span><span \
                 class=\"ga-measure-text\">1 of 4</span>"
            ),
            "{score}"
        );
        assert!(score.contains("<code>cargo</code>"), "{score}");
    }

    #[test]
    fn an_empty_part_has_no_value_and_no_width() {
        let table = "| How far |\n| --- |\n| `0 of 2 deployed · 2 Planned` \
                     |\n| `1 of 1 deployed` |\n";
        let filters = vec!["How far".to_owned()];
        let listing = render(&Boundary::Listing { filters }, table);
        for part in [
            "aria-hidden=\"true\"><span class=\"ga-part-2\" \
             style=\"width:100.00%\"></span></span>",
            "<span class=\"ga-part ga-part-1\">0 of 2 deployed</span>",
            "data-value=\"Deployed\">1 of 1 deployed</span>",
        ] {
            assert!(listing.contains(part), "{part}: {listing}");
        }
    }

    #[test]
    fn a_list_states_its_filters_and_values() {
        let table = "| Outcome | How far |\n| --- | --- |\n| A **Why** | `1 \
                     of 3 <Run> · 2 Not stated` |\n| B | *No story yet* |\n";
        let filters = vec!["How far".to_owned()];
        let listing = render(&Boundary::Listing { filters }, table);
        for part in [
            "data-filters=\"[&quot;How far&quot;]\"",
            "data-value=\"&lt;Run&gt;\">1 of 3 &lt;Run&gt;</span><span \
             class=\"ga-and\"> · ",
            "A <span class=\"ga-note\">Why</span>",
            "class=\"ga-unstated\" style=\"width:66.67%\"",
            "<span data-value=\"No story yet\">No story yet</span>",
            "<script>",
        ] {
            assert!(listing.contains(part), "{part}: {listing}");
        }
        // Without filters there is nothing for a script to do.
        let filters = Vec::new();
        let listing = render(&Boundary::Listing { filters }, table);
        assert!(!listing.contains("<script>"), "{listing}");
    }
}
