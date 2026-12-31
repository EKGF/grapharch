//! The generated repository footer: the project's name and description,
//! documentation and resource columns, then the profile's additions, in the
//! shared footer frame that ends with the GraphArch credit. A `ga:siteFooter`
//! replaces the columns, and its notes precede the profile's; a footer
//! navigation replaces only the generated columns.
use {
    super::{header::Header, site_chrome::FooterFrame},
    anyhow::Result,
    grapharch_render_engine::markup::html_escape as esc,
};

pub(super) struct RepositoryFooter<'a> {
    pub(super) header: &'a Header,
    pub(super) prefix: &'a str,
}

impl RepositoryFooter<'_> {
    pub(super) fn html(&self) -> Result<String> {
        let Self { header, prefix } = *self;
        if let Some(authored) = &header.footer {
            return authored.html(prefix);
        }
        let docs_links = header.documentation_links(prefix);
        let resources = if header.repository_resources.is_empty() {
            String::new()
        } else {
            format!(
                "<nav class=\"repository-resources\" aria-label=\"Repository \
                 resources\"><h2>Resources</h2>{}</nav>",
                header.repository_resources
            )
        };
        let title = esc(&header.title);
        let description = header
            .description
            .as_ref()
            .map(|description| {
                format!(
                    "<p class=\"repository-footer-description\">{}</p>",
                    esc(description.as_str())
                )
            })
            .unwrap_or_default();
        // A declared footer navigation replaces the generated columns; profile
        // additions follow either.
        let columns = match header.navigation.footer_columns(prefix) {
            Some(authored) => authored,
            None => {
                format!(
                    "<nav aria-label=\"Footer \
                     documentation\"><h2>Documentation</h2><a \
                     href=\"{prefix}\">Documentation \
                     home</a>{docs_links}</nav>{resources}"
                )
            },
        };
        let columns = format!(
            "<div class=\"repository-footer-brand\"><a \
             class=\"repository-wordmark\" \
             href=\"{prefix}\">{title}</a>{description}</div>{columns}{}",
            header.footer_additions.html(prefix)?
        );
        let notes = header.footer_additions.notes_html(prefix)?;
        Ok(FooterFrame {
            variant: Some("repository-footer"),
            columns: &columns,
            notes:   &notes,
        }
        .html(prefix))
    }
}
