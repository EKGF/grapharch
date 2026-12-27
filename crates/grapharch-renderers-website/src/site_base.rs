//! The public locations of the website itself.
//!
//! A website may state where it is published (`ga:publicationUrl`), and a
//! build may be given another address. Those IRIs are metadata: canonical
//! links, Open Graph and the sitemap. A link that an author, a footer or a
//! generated page writes as an absolute URL beneath any of them still points
//! into this website, so it renders as a path relative to the linking page.
//! The output therefore works wherever it is deployed and never sends a
//! reader of a preview or a mirror to another host.
//!
//! Another website may be published beneath this one. A registered website
//! (`ga:siteRegistry`) whose address matches a link more closely has the page.
use {
    super::{site_registry::SiteRegistry, stated_links::StatedLinks},
    anyhow::Result,
    grapharch_core::website_address::WebsiteAddress,
    grapharch_render_engine::model::Plan,
    url::Url,
};

/// The public directory URLs of the website, and of the others near it.
#[derive(Clone, Debug, Default)]
pub(super) struct SiteBases {
    /// The canonical one first.
    // bounded: the addresses of one website.
    own: Vec<Url>,
    // bounded: the registered websites.
    others:            Vec<Url>,
    /// The links to the website that its header, footer and navigation have.
    pub(super) stated: StatedLinks,
}

impl SiteBases {
    pub async fn read(plan: &Plan) -> Result<Self> {
        let address =
            WebsiteAddress::read(&plan.source, &plan.project, &plan.target)
                .await?;
        Ok(Self {
            own:    address.iter().map(|url| url.as_ref().clone()).collect(),
            others: SiteRegistry::other_websites(plan).await?,
            stated: StatedLinks::default(),
        })
    }

    #[cfg(test)]
    pub fn try_new(values: &[&str]) -> Result<Self> {
        values
            .iter()
            .map(|value| {
                let url =
                    grapharch_core::publication_url::PublicationUrl::try_new(
                        value,
                    )?;
                Ok(url.as_ref().clone())
            })
            .collect::<Result<_>>()
            .map(|own| Self { own, ..Self::default() })
    }

    #[cfg(test)]
    fn beside(mut self, other: &str) -> Self {
        self.others
            .push(Url::parse(other).expect("a website address"));
        self
    }

    /// The address that counts for the website, if it has one.
    pub(super) fn canonical(&self) -> Option<&Url> { self.own.first() }

    pub fn pdf_link(&self, root: &Url, resolved: &Url) -> Result<String> {
        let relative = root.make_relative(resolved).ok_or_else(|| {
            anyhow::anyhow!("website link cannot be rebased beside the PDF")
        })?;
        match self.own.first() {
            Some(base) => Ok(base.join(&relative)?.into()),
            None if relative.starts_with("../") => Ok(relative),
            None => Ok(format!("./{relative}")),
        }
    }

    /// The website-root-relative form of `url` when it lies beneath one of
    /// the website's locations, such as `spec-versions/` or `spec/#top`. The
    /// location itself yields an empty path. Of several locations the longest
    /// counts, and `None` when that is another website's.
    pub fn localize(&self, url: &Url) -> Option<String> {
        let (_, path) = self.locate(url)?;
        let mut local = path.to_owned();
        if let Some(query) = url.query() {
            local.push('?');
            local.push_str(query);
        }
        if let Some(fragment) = url.fragment() {
            local.push('#');
            local.push_str(fragment);
        }
        Some(local)
    }

    /// The location of the website that `url` lies beneath, and its path from
    /// there.
    pub fn locate<'a>(&self, url: &'a Url) -> Option<(&Url, &'a str)> {
        let own = Self::closest(&self.own, url)?;
        match Self::closest(&self.others, url) {
            Some((_, other)) if other.len() < own.1.len() => None,
            _ => Some(own),
        }
    }

    /// The longest of `bases` that `url` lies beneath, and its path there.
    fn closest<'a, 'b>(
        bases: &'b [Url],
        url: &'a Url,
    ) -> Option<(&'b Url, &'a str)> {
        bases
            .iter()
            .filter_map(|base| Some((base, Self::beneath(base, url)?)))
            .min_by_key(|(_, path)| path.len())
    }

    /// The path of `url` beneath `base`. Scheme and host compare as URLs do;
    /// the path compares by whole segments.
    fn beneath<'a>(base: &Url, url: &'a Url) -> Option<&'a str> {
        if url.scheme() != base.scheme() ||
            url.host_str() != base.host_str() ||
            url.port_or_known_default() != base.port_or_known_default() ||
            !url.username().is_empty() ||
            url.password().is_some()
        {
            return None;
        }
        if url.path() == base.path().trim_end_matches('/') {
            return Some("");
        }
        url.path().strip_prefix(base.path())
    }
}

#[cfg(test)]
mod tests {
    use {super::SiteBases, url::Url};

    fn localize(bases: &SiteBases, value: &str) -> Option<String> {
        bases.localize(&Url::parse(value).unwrap())
    }

    #[test]
    fn links_beneath_either_location_become_website_paths() {
        let bases = SiteBases::try_new(&[
            "https://example.github.io/project/",
            "https://example.org/project/",
        ])
        .unwrap();
        for (value, local) in [
            ("https://example.org/project/", ""),
            ("https://example.org/project", ""),
            (
                "https://example.org/project/versions/",
                "versions/",
            ),
            (
                "https://example.org/project/spec/#shape",
                "spec/#shape",
            ),
            ("https://example.org:443/project/a?b=c", "a?b=c"),
            (
                "https://example.github.io/project/spec/main/",
                "spec/main/",
            ),
        ] {
            assert_eq!(
                localize(&bases, value).as_deref(),
                Some(local),
                "{value}"
            );
        }
    }

    #[test]
    fn other_locations_remain_absolute() {
        let bases =
            SiteBases::try_new(&["https://example.org/project/"]).unwrap();
        for value in [
            "https://example.org/",
            "https://example.org/about/",
            "https://example.org/projects/",
            "https://example.org/project-two/",
            "http://example.org/project/",
            "https://example.org:8443/project/",
            "https://other.example.org/project/",
            "https://user@example.org/project/",
        ] {
            assert_eq!(localize(&bases, value), None, "{value}");
        }
        assert_eq!(
            localize(&SiteBases::default(), "https://a.b/"),
            None
        );
    }

    #[test]
    fn the_longest_location_counts() {
        let bases = SiteBases::try_new(&[
            "https://example.org/harbour/",
            "https://example.org/harbour/latest/",
        ])
        .unwrap()
        .beside("https://example.org/harbour/boats/")
        .beside("https://example.org/");
        for (value, local) in [
            ("https://example.org/harbour/quay/", Some("quay/")),
            (
                "https://example.org/harbour/latest/quay/",
                Some("quay/"),
            ),
            ("https://example.org/harbour/boats/red/", None),
            ("https://example.org/harbour/boats", None),
            ("https://example.org/town/", None),
        ] {
            assert_eq!(
                localize(&bases, value).as_deref(),
                local,
                "{value}"
            );
        }
    }

    #[test]
    fn locations_must_be_directories() {
        for value in [
            "https://example.org/project",
            "https://example.org/project/?a",
            "https://example.org/project/#a",
            "ftp://example.org/project/",
        ] {
            assert!(SiteBases::try_new(&[value]).is_err(), "{value}");
        }
    }
}
