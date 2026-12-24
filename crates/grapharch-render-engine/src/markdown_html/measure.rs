//! Measures as bars with their text, and the values of a list's cells.
use {
    crate::markup::html_escape,
    grapharch_core::measure::{Measure, NOT_STATED, Values, semantic},
    pulldown_cmark::{Event, Tag, TagEnd},
    std::fmt::Write,
};

/// Draw the measures of `events`, and state the values of its cells.
pub(super) fn events(events: &mut [Event<'_>]) -> anyhow::Result<()> {
    for index in 0..events.len() {
        let Event::Start(Tag::Link { dest_url, .. }) = &events[index] else {
            continue;
        };
        if !semantic(dest_url) {
            continue;
        }
        let drawn = if let Some(measure) = Measure::from_destination(dest_url) {
            html(&measure)
        } else if let Some(values) = Values::from_destination(dest_url) {
            marked(&values)?
        } else {
            anyhow::bail!("invalid measure or values {dest_url:?}");
        };
        let end = events[index..]
            .iter()
            .position(|event| matches!(event, Event::End(TagEnd::Link)))
            .ok_or_else(|| anyhow::anyhow!("unterminated measure"))?;
        // The words of the link are in what is drawn.
        for event in &mut events[index..=index + end] {
            *event = Event::InlineHtml("".into());
        }
        events[index] = Event::InlineHtml(drawn.into());
    }
    Ok(())
}

/// The bar, which only sighted readers see, and the words, which say all.
fn html(measure: &Measure) -> String {
    let class = |index: usize| {
        if matches!(measure, Measure::Counts { parts, .. }
            if parts[index].label == NOT_STATED)
        {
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
    let labelled = matches!(measure, Measure::Counts { parts, .. }
        if parts.iter().any(|part| !part.label.is_empty()));
    for (index, words) in measure.words().iter().enumerate() {
        let words = html_escape(words);
        if labelled {
            let _ = write!(
                html,
                "{}<span class=\"ga-part {}\">{words}</span>",
                if index > 0 {
                    "<span class=\"ga-and\"> · </span>"
                } else {
                    ""
                },
                class(index),
            );
        } else {
            html.push_str(&words);
        }
    }
    html.push_str("</span></span>");
    html
}

/// Values that only the script of a list reads.
fn marked(values: &Values) -> anyhow::Result<String> {
    let mut html = format!(
        "<span hidden data-values=\"{}\"",
        html_escape(&serde_json::to_string(&values.values)?)
    );
    if let Some(none) = &values.none {
        let _ = write!(html, " data-none=\"{}\"", html_escape(none));
    }
    html.push_str("></span>");
    Ok(html)
}

#[cfg(test)]
mod tests {
    use {
        grapharch_core::{
            content_blocks::Boundary,
            measure::{Measure, Values},
        },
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

    fn link(measure: &Measure) -> String {
        format!("[words]({})", measure.destination())
    }

    #[test]
    fn a_measure_is_a_bar_with_its_words() {
        let score = render(
            &Boundary::Score,
            &format!(
                "**55%**\n\n- {} `1 of 4`",
                link(&Measure::of(1, 4))
            ),
        );
        assert!(
            score.contains(
                "<span class=\"ga-bar\" aria-hidden=\"true\"><span \
                 class=\"ga-part-1\" \
                 style=\"width:25.00%\"></span></span><span \
                 class=\"ga-measure-text\">1 of 4</span>"
            ),
            "{score}"
        );
        // Words that look like one are words.
        assert!(score.contains("<code>1 of 4</code>"), "{score}");
    }

    #[test]
    fn a_list_states_its_filters_and_values() {
        let states = [("deployed", 0), ("<Run> 100%", 1)]
            .map(|(label, count)| (label.to_owned(), count));
        let measure = Measure::parts(states, 3).unwrap();
        let values = Values {
            values: vec!["<Run> 100%".to_owned()],
            none:   Some("Not stated".to_owned()),
        };
        let table = format!(
            "| Outcome | How far |\n| --- | --- |\n| A **Why** | {}[]({}) |\n",
            link(&measure),
            values.destination()
        );
        let filters = vec!["How far".to_owned()];
        let listing = render(&Boundary::Listing { filters }, &table);
        for part in [
            "data-filters=\"[&quot;How far&quot;]\"",
            "aria-hidden=\"true\"><span class=\"ga-part-2\" \
             style=\"width:25.00%\"></span><span class=\"ga-unstated\"",
            "<span class=\"ga-part ga-part-1\">0 of 4 deployed</span>",
            "ga-part-2\">1 &lt;Run&gt; 100%</span>",
            "<span hidden data-values=\"[&quot;&lt;Run&gt; 100%&quot;]\" \
             data-none=\"Not stated\"></span>",
            "A <span class=\"ga-note\">Why</span>",
            "<script>",
        ] {
            assert!(listing.contains(part), "{part}: {listing}");
        }
        assert!(!listing.contains("words"), "{listing}");
        // Without filters there is nothing for a script to do.
        let filters = Vec::new();
        let listing = render(&Boundary::Listing { filters }, &table);
        assert!(!listing.contains("<script>"), "{listing}");
    }
}
