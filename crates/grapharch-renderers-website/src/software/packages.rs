//! Packages & downloads: one section for each package name, and in it one
//! card for each registry the package goes to.
use {
    super::{PackageFact, Software, registry_label},
    anyhow::Result,
    grapharch_core::{
        namespace::term,
        repository::package::Ecosystem,
        view::RevisionView,
    },
    grapharch_render_engine::markup::html_escape as esc,
    oxrdf::NamedNode,
    std::collections::BTreeMap,
    url::Url,
};

/// What the page says about a registry of one package ecosystem.
trait RegistryHub: Sized {
    /// The ecosystem and package name of a registry page.
    fn of_listing(listing: &str) -> Option<(Self, &str)>;
    /// What a package is called there.
    fn kind(self) -> &'static str;
    fn icon(self) -> &'static str;
    /// The command that gets the package `name`; `executable` when it
    /// installs a command and is not only a library.
    fn install(self, name: &str, executable: bool) -> String;
}

impl RegistryHub for Ecosystem {
    fn of_listing(listing: &str) -> Option<(Self, &str)> {
        let url = Url::parse(listing).ok()?;
        let (ecosystem, prefix) = match url.host_str()? {
            "crates.io" => (Self::Cargo, "/crates/"),
            "pypi.org" => (Self::PyPI, "/project/"),
            "www.npmjs.com" | "npmjs.com" => (Self::Npm, "/package/"),
            "pkg.go.dev" => (Self::Go, "/"),
            _ => return None,
        };
        let name = url.path().strip_prefix(prefix)?.trim_end_matches('/');
        // A listing is a canonical URL: it ends with the name as written.
        let written = listing.trim_end_matches('/');
        (!name.is_empty() && written.ends_with(name))
            .then(|| (ecosystem, &written[written.len() - name.len()..]))
    }

    fn kind(self) -> &'static str {
        match self {
            Self::Cargo => "Rust crate",
            Self::PyPI => "Python package",
            Self::Npm => "npm package",
            Self::Go => "Go module",
        }
    }

    fn icon(self) -> &'static str {
        // crates.io has no vector mark of its own: the Rust mark stands in.
        match self {
            Self::Cargo => include_str!("../icons/crates-io.svg"),
            Self::PyPI => include_str!("../icons/pypi.svg"),
            Self::Npm => include_str!("../icons/npm.svg"),
            Self::Go => "",
        }
    }

    fn install(self, name: &str, executable: bool) -> String {
        match (self, executable) {
            (Self::Cargo, true) => format!("cargo install {name}"),
            (Self::Cargo, false) => format!("cargo add {name}"),
            (Self::PyPI, _) => format!("pip install {name}"),
            (Self::Npm, _) => format!("npm install {name}"),
            (Self::Go, true) => format!("go install {name}@latest"),
            (Self::Go, false) => format!("go get {name}"),
        }
    }
}

impl PackageFact {
    /// Whether a command is built from `package`.
    pub(super) async fn executable(
        view: &RevisionView,
        package: &NamedNode,
    ) -> Result<bool> {
        let built = view.pattern(
            &format!(
                "?deliverable {} {package} ; {} {}",
                term("builtFrom"),
                term("deliverableKind"),
                term("BinaryDeliverable")
            ),
            0,
        );
        let mut rows = view
            .dataset()
            .select(format!("SELECT ?deliverable WHERE {{ {built} }}"))
            .await?;
        Ok(rows.next().await?.is_some())
    }
}

/// One package in one ecosystem: a manifest of the repository, a registry
/// page, or both.
struct Hub<'a> {
    ecosystem: Option<Ecosystem>,
    name:      &'a str,
    /// The registry page, when something shows that the package is there.
    listing:   Option<&'a str>,
    package:   Option<&'a PackageFact>,
}

impl Hub<'_> {
    /// The registry's name, or `None` for a package no registry page was
    /// recorded for.
    fn registry(&self) -> Option<String> {
        self.listing
            .map(|listing| registry_label("Registry", listing))
    }

    fn render(&self, html: &mut String) -> Result<()> {
        let kind = self.ecosystem.map_or("Package", RegistryHub::kind);
        html.push_str("<article class=\"package-hub\"><header>");
        match (self.listing, self.registry()) {
            (Some(listing), Some(registry)) => {
                html.push_str(&format!(
                    "<span class=\"package-hub-name\">{}<a \
                     href=\"{}\">{}</a></span><span \
                     class=\"package-kind\">{kind}</span>",
                    self.ecosystem.map_or("", RegistryHub::icon),
                    esc(listing),
                    esc(&registry)
                ));
            },
            _ => {
                html.push_str(&format!(
                    "<span class=\"package-hub-name\">{kind}</span><span \
                     class=\"package-kind\">No registry page recorded</span>"
                ));
            },
        }
        if let Some(version) = self.package.and_then(|p| p.version.as_ref()) {
            html.push_str(&format!(
                "<span class=\"package-version\">{}</span>",
                esc(version)
            ));
        }
        html.push_str("</header>");
        if let Some(description) =
            self.package.and_then(|p| p.description.as_ref())
        {
            html.push_str(&format!("<p>{}</p>", esc(description)));
        }
        if let (Some(_), Some(ecosystem)) = (self.listing, self.ecosystem) {
            let executable = self.package.is_some_and(|p| p.executable);
            html.push_str(&grapharch_render_engine::code::html(
                &ecosystem.install(self.name, executable),
                "bash",
            )?);
        }
        if let Some(package) = self.package {
            html.push_str(&format!(
                "<p class=\"package-source\">Declared in <code>{}</code>",
                esc(&package.manifest)
            ));
            // docs.rs builds only what crates.io has.
            if let Some(reference) =
                package.reference.as_ref().filter(|reference| {
                    self.listing.is_some() ||
                        !reference.starts_with("https://docs.rs/")
                })
            {
                html.push_str(&format!(
                    " · <a href=\"{}\">API reference on {}</a>",
                    esc(reference),
                    esc(&registry_label("its website", reference))
                ));
            }
            html.push_str("</p>");
            package.python.render(html);
        }
        html.push_str("</article>");
        Ok(())
    }
}

impl Software {
    /// The packages by name, each with its hubs: first the manifests of the
    /// repository, then the registry pages no manifest accounts for.
    fn hubs(&self) -> Result<BTreeMap<&str, Vec<Hub<'_>>>> {
        let mut names = BTreeMap::<&str, Vec<Hub<'_>>>::new(); // bounded: MAX_PACKAGES and MAX_LINKS.
        for package in &self.packages {
            names.entry(&package.name).or_default().push(Hub {
                ecosystem: package.ecosystem,
                name:      &package.name,
                listing:   package.listing.as_deref(),
                package:   Some(package),
            });
        }
        for link in &self.listings {
            if self
                .packages
                .iter()
                .any(|package| package.listing.as_deref() == Some(&link.url))
            {
                continue;
            }
            let Some((ecosystem, name)) = Ecosystem::of_listing(&link.url)
            else {
                anyhow::bail!("unsupported package registry: {}", link.url)
            };
            names.entry(name).or_default().push(Hub {
                ecosystem: Some(ecosystem),
                name,
                listing: Some(&link.url),
                package: None,
            });
        }
        Ok(names)
    }

    pub(super) fn packages_body(&self) -> Result<String> {
        let mut body = String::new();
        let names = self.hubs()?;
        if names.is_empty() {
            body.push_str(
                "<p>No packages or published package listings were recorded \
                 in the selected sources.</p>",
            );
        }
        for (name, hubs) in &names {
            body.push_str(&format!(
                "<section class=\"package\"><h2><code>{}</code></h2>",
                esc(name)
            ));
            let registries: Vec<String> =
                hubs.iter().filter_map(Hub::registry).collect(); // bounded: the hubs of one package.
            if let [first @ .., last] = registries.as_slice() &&
                !first.is_empty()
            {
                body.push_str(&format!(
                    "<p class=\"package-registries\">Published to {} \
                     registries: {} and {}.</p>",
                    registries.len(),
                    esc(&first.join(", ")),
                    esc(last)
                ));
            }
            body.push_str("<div class=\"package-hubs\">");
            for hub in hubs {
                hub.render(&mut body)?;
            }
            body.push_str("</div></section>");
            anyhow::ensure!(
                body.len() <= 1024 * 1024,
                "repository package page exceeds 1 MiB"
            );
        }
        if let Some((_, url)) = self.forge() {
            body.push_str(&format!(
                "<p><a href=\"{}\">Browse or download the source \
                 repository</a></p>",
                esc(url)
            ));
        }
        Ok(body)
    }
}
