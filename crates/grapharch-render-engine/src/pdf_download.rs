//! Consistent, explicitly labelled PDF downloads across publication surfaces.
use {super::markup::html_escape, grapharch_core::href::Href};

pub fn link(href: &str, label: &str, class: &str) -> String {
    format!(
        "<a class=\"{}\" href=\"{}\" type=\"application/pdf\" \
         aria-label=\"Download {}\"><svg aria-hidden=\"true\" \
         focusable=\"false\" width=\"26\" height=\"30\" viewBox=\"0 0 28 \
         32\"><path d=\"M5 1h13l8 8v22H5zM18 1v8h8\" fill=\"white\" \
         stroke=\"currentColor\" stroke-width=\"1.5\"/><rect x=\"0\" y=\"17\" \
         width=\"25\" height=\"12\" rx=\"2\" fill=\"#c62828\"/><text \
         x=\"12.5\" y=\"26\" text-anchor=\"middle\" fill=\"white\" \
         font-family=\"Arial,sans-serif\" font-weight=\"bold\" \
         font-size=\"9\">PDF</text></svg><span>{}</span></a>",
        html_escape(class),
        html_escape(href),
        html_escape(label),
        html_escape(label)
    )
}

/// The name of the PDF that a website publishes of its own pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebsitePdfName {
    /// Made from the repository, or else the title.
    stem:    String,
    version: Option<String>,
}

impl WebsitePdfName {
    pub async fn read(
        source: &grapharch_core::view::RevisionView,
        project: &oxrdf::NamedNode,
        target: &oxrdf::NamedNode,
        project_title: &str,
        software_version: Option<&str>,
    ) -> anyhow::Result<Self> {
        use {grapharch_core::repository::forge::ForgeRepository, oxrdf::Term};

        let repository = source.optional(project, "repository").await?;
        let stem = if let Some(repository) = repository {
            let Term::NamedNode(repository) = repository else {
                anyhow::bail!("project repository must be an IRI");
            };
            if let Some(forge) =
                ForgeRepository::from_remote(repository.as_str())?
            {
                kebab(&format!("{}-{}", forge.namespace(), forge.name()))
            } else {
                let url = url::Url::parse(repository.as_str())?;
                let mut segments = url.path().trim_matches('/').rsplit('/');
                let repo = segments.next().unwrap_or_default();
                let repo = repo.strip_suffix(".git").unwrap_or(repo);
                kebab(&format!(
                    "{}-{repo}",
                    segments.next().unwrap_or_default()
                ))
            }
        } else {
            kebab(project_title)
        };
        anyhow::ensure!(
            !stem.is_empty(),
            "website cannot derive a PDF name"
        );
        let declared = source.optional(target, "releaseVersion").await?;
        let version = match declared.as_ref() {
            Some(Term::Literal(version)) => Some(version.value()),
            Some(_) => {
                anyhow::bail!("website releaseVersion must be a literal")
            },
            None => software_version,
        };
        let version = version.map(Self::version_segment).transpose()?;
        let name = Self { stem, version };
        anyhow::ensure!(
            name.file_name().len() <= 255,
            "website PDF filename exceeds 255 bytes"
        );
        Ok(name)
    }

    fn version_segment(version: &str) -> anyhow::Result<String> {
        let version = version.trim();
        let version = version
            .strip_prefix(['v', 'V'])
            .filter(|tail| tail.starts_with(|c: char| c.is_ascii_digit()))
            .unwrap_or(version)
            .split('.')
            .map(kebab)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(".");
        anyhow::ensure!(
            !version.is_empty(),
            "website PDF version has no usable characters"
        );
        Ok(version)
    }

    /// The file name, with the version if there is one.
    pub fn file_name(&self) -> String {
        match &self.version {
            Some(version) => format!("{}-{version}.pdf", self.stem),
            None => format!("{}.pdf", self.stem),
        }
    }

    /// The name that stays the same when the version changes, if the file
    /// name is not that one already.
    pub fn stable(&self) -> Option<String> {
        self.version.as_ref().map(|_| format!("{}.pdf", self.stem))
    }
}

fn kebab(value: &str) -> String {
    value
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
}

/// The header's PDF controls: the icon opens the PDF in a new tab, where the
/// browser's viewer shows it, and a separate small control saves it.
pub fn website_link(prefix: &str, file: &str) -> String {
    let href = html_escape(&format!("{prefix}{file}"));
    format!(
        r##"<span class="site-pdf"><a class="site-pdf-download" href="{href}" target="_blank" rel="noopener" type="application/pdf" aria-label="Open documentation PDF" title="Open documentation PDF"><svg aria-hidden="true" focusable="false" width="20" height="22" viewBox="0 0 20 22"><path d="M4 1h8l5 5v15H4zM12 1v5h5" fill="none" stroke="currentColor" stroke-width="1.25"/><rect x="1" y="10" width="18" height="8" rx="1.5" fill="#c62828"/><text x="10" y="16" text-anchor="middle" fill="white" font-family="sans-serif" font-weight="bold" font-size="6">PDF</text></svg></a><a class="site-pdf-save" href="{href}" download type="application/pdf" aria-label="Download documentation PDF" title="Download documentation PDF"><svg aria-hidden="true" focusable="false" width="12" height="12" viewBox="0 0 12 12"><path d="M6 1v7M3 5.5 6 8.5 9 5.5M2 11h8" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg></a></span>"##
    )
}

pub fn metadata_links(html: &str) -> String {
    let document = scraper::Html::parse_fragment(html);
    let selector =
        scraper::Selector::parse("a[href]").expect("static selector");
    // bounded: metadata contains at most 64 rows, each capped at 64 KiB.
    let mut seen = std::collections::HashSet::new();
    let mut downloads = String::new();
    for anchor in document.select(&selector) {
        let href = anchor.value().attr("href").expect("selected href");
        if Href::parse(href).is_ok_and(|href| href.is_pdf()) &&
            seen.insert(href)
        {
            let label = anchor.text().collect::<String>();
            downloads.push_str(&link(href, &label, "pdf-download"));
        }
    }
    downloads
}

#[cfg(test)]
mod tests {
    #[test]
    fn relative_pdf_links_get_download_controls_with_the_same_href() {
        let downloads = super::metadata_links(
            "<dd><a href=\"../pdf/ekgf/document.pdf\">EKGF</a><br><a \
             href=\"https://example.org/omg.pdf\">OMG</a><a \
             href=\"../index.html\">Home</a></dd>",
        );
        assert_eq!(
            downloads.matches("class=\"pdf-download\"").count(),
            2
        );
        assert!(downloads.contains("href=\"../pdf/ekgf/document.pdf\""));
        assert!(downloads.contains("href=\"https://example.org/omg.pdf\""));
    }
}
