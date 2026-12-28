//! HTML that is the same on every page, apart from a small state.
use {
    serde::Serialize,
    std::{collections::BTreeMap, fmt},
};

/// Starts the address of a page of the website in shared HTML, where a page
/// has its own path to the website root.
pub(super) const ROOT: &str = "~/";

const HREF: &str = " href=\"";
const CURRENT: &str = " aria-current=\"";
const OPEN: &str = " open>";
/// Attributes with an address that only a page itself can give.
const UNSHARED: [&str; 3] = [" src=\"", " srcset=\"", " xlink:href=\""];

/// What a page's own HTML has beyond the shared HTML.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct State {
    /// The value of `aria-current` of links, by their position.
    // bounded: the links that lead to one page or to those above it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    current: BTreeMap<usize, String>,
    /// The positions of the open branches.
    // bounded: the branches of one menu.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    open:    Vec<usize>,
}

impl fmt::Display for State {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Only positions and the words of `aria-current`: no markup.
        formatter
            .write_str(&serde_json::to_string(self).map_err(|_| fmt::Error)?)
    }
}

/// An address in the HTML of a page.
enum Address<'a> {
    /// The same on every page.
    Fixed,
    /// This path from the website root.
    Route(&'a str),
}

impl<'a> Address<'a> {
    /// The `address` on a page whose path to the website root is `prefix`,
    /// unless it is relative to something else.
    fn of(address: &'a str, prefix: &str) -> Option<Self> {
        if Self::is_same_everywhere(address) {
            return Some(Self::Fixed);
        }
        let route = address.strip_prefix(prefix)?;
        // The root itself, as a page there names it.
        Some(Self::Route(
            if route == "./" { "" } else { route },
        ))
    }

    fn is_same_everywhere(address: &str) -> bool {
        address.starts_with(['/', '#']) ||
            address.split_once(':').is_some_and(|(scheme, _)| {
                scheme.starts_with(|c: char| c.is_ascii_alphabetic()) &&
                    scheme.chars().all(|c| {
                        c.is_ascii_alphanumeric() || "+-.".contains(c)
                    })
            })
    }
}

/// The shared form of a page's HTML.
pub(super) struct SharedHtml {
    pub(super) html:  String,
    pub(super) state: State,
}

impl SharedHtml {
    /// The shared form of `html` of a page whose path to the website root is
    /// `prefix`, unless an address in it is of another kind.
    pub(super) fn of(html: &str, prefix: &str) -> Option<Self> {
        if UNSHARED.iter().any(|attribute| html.contains(attribute)) {
            return None;
        }
        let mut shared = String::with_capacity(html.len());
        let mut state = State::default();
        let (mut links, mut branches, mut addresses) = (0, 0, 0);
        let mut rest = html;
        while let Some(start) = rest.find('<') {
            shared.push_str(&rest[..start]);
            let end = start + rest[start..].find('>')? + 1;
            let mut tag = rest[start..end].to_owned();
            rest = &rest[end..];
            if let Some(address) = Self::value(&tag, HREF) {
                addresses += 1;
                if let Address::Route(route) = Address::of(address, prefix)? {
                    tag = tag.replacen(
                        &format!("{HREF}{address}\""),
                        &format!("{HREF}{ROOT}{route}\""),
                        1,
                    );
                }
            }
            if tag.starts_with("<a ") {
                if let Some(current) =
                    Self::value(&tag, CURRENT).map(str::to_owned)
                {
                    tag = tag.replacen(&format!("{CURRENT}{current}\""), "", 1);
                    state.current.insert(links, current);
                }
                links += 1;
            } else if tag.starts_with("<details") {
                if let Some(closed) = tag.strip_suffix(OPEN) {
                    tag = format!("{closed}>");
                    state.open.push(branches);
                }
                branches += 1;
            }
            shared.push_str(&tag);
        }
        shared.push_str(rest);
        // An address outside the tags that were read would stay as it is.
        (html.matches(HREF).count() == addresses)
            .then_some(Self { html: shared, state })
    }

    fn value<'a>(tag: &'a str, attribute: &str) -> Option<&'a str> {
        let (_, value) = tag.split_once(attribute)?;
        value.split_once('"').map(|(value, _)| value)
    }
}

#[cfg(test)]
impl SharedHtml {
    /// The HTML of the page at `prefix`, as `grapharch.js` makes it.
    pub(super) fn restore(&self, prefix: &str) -> String {
        let mut page = String::new();
        let (mut links, mut branches) = (0, 0);
        for piece in self.html.split_inclusive('>') {
            let (text, tag) =
                piece.split_at(piece.find('<').unwrap_or(piece.len()));
            page.push_str(text);
            let mut tag = tag.replacen(
                &format!("{HREF}{ROOT}\""),
                &format!(
                    "{HREF}{}\"",
                    if prefix.is_empty() { "./" } else { prefix }
                ),
                1,
            );
            tag = tag.replacen(
                &format!("{HREF}{ROOT}"),
                &format!("{HREF}{prefix}"),
                1,
            );
            if tag.starts_with("<a ") {
                if let Some(value) = self.state.current.get(&links) {
                    let at = tag.find(HREF).unwrap() + HREF.len();
                    let at = at + tag[at..].find('"').unwrap() + 1;
                    tag.insert_str(at, &format!("{CURRENT}{value}\""));
                }
                links += 1;
            } else if tag.starts_with("<details") {
                if self.state.open.contains(&branches) {
                    tag = format!("{}{OPEN}", tag.trim_end_matches('>'));
                }
                branches += 1;
            }
            page.push_str(&tag);
        }
        page
    }
}
