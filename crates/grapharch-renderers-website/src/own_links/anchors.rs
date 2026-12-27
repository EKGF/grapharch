//! The places in a published HTML page that a fragment can name.
use grapharch_render_engine::markup::html_escape;

/// A published HTML page.
pub(super) struct AnchoredPage<'a>(&'a str);

impl<'a> AnchoredPage<'a> {
    pub(super) fn new(html: &'a str) -> Self { Self(html) }

    /// Whether `fragment` can name a place in a page. The top of the page and
    /// a text to search for need none, and an application reads a path such as
    /// `/pets` itself.
    pub(super) fn is_named(fragment: &str) -> bool {
        !fragment.is_empty() &&
            !fragment.eq_ignore_ascii_case("top") &&
            !fragment.starts_with(['/', '!']) &&
            !fragment.contains(":~:")
    }

    /// Whether the page only leads to another one, as a former address does.
    pub(super) fn redirects(&self) -> bool {
        self.0.contains("http-equiv=\"refresh\"")
    }

    /// Whether an element has the `id` or `name` `anchor`.
    pub(super) fn has(&self, anchor: &str) -> bool {
        self.has_value(anchor) || {
            let escaped = html_escape(anchor);
            escaped != anchor && self.has_value(&escaped)
        }
    }

    fn has_value(&self, value: &str) -> bool {
        self.0.match_indices(value).any(|(start, _)| {
            let before = &self.0[..start];
            let after = self.0[start + value.len()..].chars().next();
            let (name, closed) = if let Some(name) = before.strip_suffix('"') {
                (name, after == Some('"'))
            } else if let Some(name) = before.strip_suffix('\'') {
                (name, after == Some('\''))
            } else {
                (
                    before,
                    after.is_none_or(|next| {
                        next == '>' || next.is_ascii_whitespace()
                    }),
                )
            };
            closed &&
                ["id=", "name="].iter().any(|attribute| {
                    name.strip_suffix(attribute).is_some_and(|tag| {
                        tag.ends_with(|last: char| last.is_ascii_whitespace())
                    })
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::AnchoredPage;

    #[test]
    fn an_anchor_is_the_whole_value_of_an_id_or_a_name() {
        let page = AnchoredPage::new(
            "<h2 id=\"deep-water\">deep</h2><a name='tide'></a><p id=quay><i \
             data-id=\"boat\" id=\"a&amp;b\" title=\"mast\"></i>",
        );
        for anchor in ["deep-water", "tide", "quay", "a&b"] {
            assert!(page.has(anchor), "{anchor}");
        }
        for anchor in ["deep", "water", "boat", "mast", "p"] {
            assert!(!page.has(anchor), "{anchor}");
        }
    }

    #[test]
    fn some_fragments_name_no_element() {
        for fragment in ["", "top", "Top", "/pets", "!/a", ":~:text=quay"] {
            assert!(!AnchoredPage::is_named(fragment), "{fragment}");
        }
        assert!(AnchoredPage::is_named("topic"));
    }
}
