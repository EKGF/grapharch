//! The script that every page of a website loads.
use {super::header::Header, anyhow::Result, std::path::Path};

/// The file of the script at the website root.
pub(super) const FILE: &str = "grapharch.js";

/// What `grapharch.js` has for one website. The page calls the functions at
/// the places where its own scripts would be.
pub(super) struct PageScript {
    /// Applies the reader's choice of light or dark before the first paint.
    color_scheme: bool,
    /// Applies the reader's sidebar width before the first paint.
    sidebar:      bool,
}

impl PageScript {
    /// The functions that a page calls, each with its source.
    const FUNCTIONS: [(&'static str, &'static str); 3] = [
        ("navigation", include_str!("nav.js")),
        ("backToTop", include_str!("back_to_top.js")),
        ("rail", include_str!("page_rail.js")),
    ];

    pub(super) fn of(header: &Header) -> Self {
        Self {
            color_scheme: header.theme.color_scheme(),
            sidebar:      !header.theme.repository() &&
                header.companion_sidebar_resizable(),
        }
    }

    /// The element of the page's head that loads the script. It comes before
    /// the stylesheet: what applies before the first paint is in it.
    pub(super) fn head(&self, prefix: &str) -> String {
        format!(
            "<script src=\"{prefix}{FILE}\"{}{}></script>",
            if self.color_scheme {
                " data-color-scheme-controller"
            } else {
                ""
            },
            if self.sidebar {
                " data-sidebar-prepaint"
            } else {
                ""
            }
        )
    }

    /// The script. What runs at once is last: a browser that refuses to
    /// store the reader's choices stops there.
    fn source(&self) -> String {
        let mut source = include_str!("grapharch.js").to_owned();
        for (name, body) in Self::FUNCTIONS {
            source.push_str(&format!(
                "graphArch.{name} = () => {{\n{body}}};\n"
            ));
        }
        if self.sidebar {
            source.push_str(include_str!("sidebar-prepaint.js"));
        }
        if self.color_scheme {
            source.push_str(include_str!("color_scheme.js"));
        }
        source
    }

    pub(super) async fn write(
        &self,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        async_fs_io::write_bytes(stage.join(FILE), self.source().as_ref())
            .await?;
        files.push(FILE.into());
        Ok(())
    }
}
