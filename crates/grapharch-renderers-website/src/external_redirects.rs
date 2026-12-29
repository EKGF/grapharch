//! Routes a profile sends to another website (`ga:externalRedirect`), such
//! as a retired page whose content now has its own site.
use {
    super::catalog::Catalog,
    anyhow::{Result, bail, ensure},
    grapharch_render_engine::model::Plan,
    oxrdf::Term,
    std::{collections::BTreeMap, path::Path},
};

/// Most external redirects one profile declares.
const MAX_REDIRECTS: usize = 256;

/// One declared route and the absolute URL it leads to.
struct ExternalRedirect {
    route: String,
    url:   url::Url,
}

impl ExternalRedirect {
    async fn read(plan: &Plan, value: &Term) -> Result<Self> {
        let Term::NamedNode(redirect) = value else {
            bail!("external redirect must be an identified resource")
        };
        let route = plan.source.text(redirect, "redirectRoute").await?;
        let route = grapharch_core::page::route("index.md", Some(&route))?;
        ensure!(
            !route.is_empty(),
            "external redirect cannot replace the home page"
        );
        let target = plan.source.text(redirect, "url").await?;
        let url = url::Url::parse(&target).map_err(|_| {
            anyhow::anyhow!("external redirect URL {target:?} must be absolute")
        })?;
        ensure!(
            matches!(url.scheme(), "https" | "http") && target.len() <= 2048,
            "external redirect URL must be HTTP(S) of at most 2048 bytes"
        );
        Ok(Self { route, url })
    }
}

/// The redirects of one profile, by route.
pub(super) struct ExternalRedirects(
    // bounded: at most MAX_REDIRECTS declared redirects.
    BTreeMap<String, ExternalRedirect>,
);

impl ExternalRedirects {
    pub(super) async fn read(plan: &Plan, catalog: &Catalog) -> Result<Self> {
        let mut redirects = BTreeMap::new(); // bounded: as `Self`.
        let mut rows = plan
            .source
            .objects(&plan.profile, "externalRedirect")
            .await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                redirects.len() < MAX_REDIRECTS,
                "profile exceeds {MAX_REDIRECTS} external redirects"
            );
            let redirect = ExternalRedirect::read(plan, &row["value"]).await?;
            ensure!(
                !catalog.routes.contains_key(&redirect.route),
                "external redirect collides with a published page or asset: {}",
                redirect.route
            );
            let route = redirect.route.clone();
            ensure!(
                redirects.insert(route.clone(), redirect).is_none(),
                "duplicate external redirect: {route}"
            );
        }
        Ok(Self(redirects))
    }

    /// The addresses that redirect.
    pub(super) fn routes(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// Write the redirects after the site's own artifacts.
    pub(super) async fn write(
        self,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        let mut free = super::redirects::FreeFiles::beside(files);
        for (route, redirect) in self.0 {
            let file = free.take(&route)?;
            let html = super::redirects::page_html(
                redirect.url.as_str(),
                redirect.url.host_str().unwrap_or(redirect.url.as_str()),
            )?;
            let path = stage.join(&file);
            async_fs_io::ensure_dir(
                path.parent().expect("redirect file has parent"),
            )
            .await?;
            async_fs_io::write_bytes(path, html.as_ref()).await?;
            files.push(file);
        }
        Ok(())
    }
}
