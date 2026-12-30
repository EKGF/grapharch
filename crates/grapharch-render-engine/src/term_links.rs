//! The links of a specification to terms that it does not document itself.
use {
    grapharch_core::reference::{LinkMedium, NamespaceTargets, TermLink},
    pulldown_cmark::{Event, Tag, TagEnd},
    url::Url,
};

/// Leads the links to terms to the pages about them.
pub(crate) struct TermLinks<'a> {
    pub(crate) targets: &'a NamespaceTargets,
    pub(crate) medium:  LinkMedium,
}

impl TermLinks<'_> {
    /// Lead each link to a term to the page about it. When the medium cannot
    /// reach that page, the text of the link remains. Other links stay as
    /// they are.
    pub(crate) fn apply<'e>(&self, events: Vec<Event<'e>>) -> Vec<Event<'e>> {
        let mut output = Vec::with_capacity(events.len()); // bounded: one fragment.
        let mut unlinked = false;
        for mut event in events {
            match &mut event {
                Event::Start(Tag::Link { dest_url, .. }) => {
                    let link = Url::parse(dest_url)
                        .ok()
                        .and_then(|url| self.targets.link(&url, self.medium));
                    match link {
                        Some(TermLink::To(href)) => *dest_url = href.into(),
                        Some(TermLink::Unreachable) => {
                            unlinked = true;
                            continue;
                        },
                        None => {},
                    }
                },
                // Links do not nest.
                Event::End(TagEnd::Link) if unlinked => {
                    unlinked = false;
                    continue;
                },
                _ => {},
            }
            output.push(event);
        }
        output
    }
}
