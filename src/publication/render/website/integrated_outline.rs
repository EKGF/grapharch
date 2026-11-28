//! The page outline placed in the navigation sidebar (`ga:outlineInSidebar`,
//! Material's `toc.integrate`): directly beneath the current page's link, as
//! Material shows it, else at the end of the sidebar.
const ASIDE_START: &str = "<aside class=\"page-outline\"><nav aria-label=\"On \
                           this page\"><strong>On this page</strong>";
const ASIDE_END: &str = "</nav></aside>";
const CURRENT: &str = "aria-current=\"page\"";

pub(super) struct IntegratedOutline<'a> {
    /// The links of the page's outline.
    links: &'a str,
}

impl<'a> IntegratedOutline<'a> {
    /// The outline of a rendered page outline aside, when it has links.
    pub(super) fn of(page_outline: &'a str) -> Option<Self> {
        let links = page_outline
            .strip_prefix(ASIDE_START)?
            .strip_suffix(ASIDE_END)?;
        (!links.is_empty()).then_some(Self { links })
    }

    /// `sidebar` with the outline beneath its current page link.
    pub(super) fn place(&self, sidebar: &str) -> String {
        let outline = format!(
            "<nav class=\"integrated-outline\" aria-label=\"On this \
             page\">{}</nav>",
            self.links
        );
        let at = sidebar.find(CURRENT).and_then(|current| {
            sidebar[current..].find("</a>").map(|end| current + end + 4)
        });
        match at {
            Some(at) => {
                format!("{}{outline}{}", &sidebar[..at], &sidebar[at..])
            },
            None => format!("{sidebar}{outline}"),
        }
    }
}
