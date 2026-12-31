//! Canonical project facts and resource navigation, never an overview facts
//! box.
use {
    super::Software,
    grapharch_core::repository::topic::Topic,
    grapharch_render_engine::markup::html_escape as esc,
};
impl Software {
    pub(crate) fn topic_body(&self, topic: Topic) -> anyhow::Result<String> {
        Ok(match topic {
            Topic::Releases => {
                let mut body = match &self.version {
                    Some(version) => {
                        format!(
                            "<div class=\"repository-release\"><span \
                             class=\"release-number\">{}</span><span \
                             class=\"release-state\">Current \
                             version</span></div>",
                            esc(version)
                        )
                    },
                    None => {
                        "<p>No single project version was declared for this \
                         revision.</p>"
                            .into()
                    },
                };
                if self.version.is_none() {
                    for p in &self.packages {
                        if let Some(v) = &p.version {
                            body.push_str(&format!(
                                "<p>{}: {}</p>",
                                esc(&p.name),
                                esc(v)
                            ));
                        }
                    }
                }
                for link in &self.links {
                    if link.label.starts_with("Release ") {
                        body.push_str(&format!(
                            "<p><a href=\"{}\">Release notes: {}</a></p>",
                            esc(&link.url),
                            esc(&link.label)
                        ));
                    }
                }
                if let Some((_, url)) = self.forge() &&
                    let Ok(parsed) = url::Url::parse(url) &&
                    matches!(
                        parsed.host_str(),
                        Some("github.com" | "gitlab.com")
                    )
                {
                    let path = if parsed.host_str() == Some("gitlab.com") {
                        "/-/releases"
                    } else {
                        "/releases"
                    };
                    body.push_str(&format!(
                        "<p><a href=\"{}{path}\">Previous releases and \
                         changelogs</a></p>",
                        esc(url.trim_end_matches('/'))
                    ));
                }
                body
            },
            Topic::Packages => self.packages_body()?,
            Topic::Licensing => {
                let mut body = match &self.license {
                    Some((expression, _)) => {
                        format!(
                            "<p class=\"eyebrow\">Declared project \
                             license</p><p class=\"license-expression\">{}</p>",
                            esc(expression)
                        )
                    },
                    None => {
                        "<p>No SPDX license expression was declared in the \
                         package metadata.</p>"
                            .into()
                    },
                };
                body.push_str(
                    "<p class=\"repository-coverage\">Coverage: collected \
                     repository license documents and README declarations. \
                     Third-party and dependency licensing has not been \
                     assessed.</p>",
                );
                body
            },
            Topic::Contributors |
            Topic::Authors |
            Topic::History |
            Topic::Overview => String::new(),
            Topic::Contributing => {
                if self.contributing.is_none() {
                    "<p>No contributing guide was found in the selected \
                     repository sources.</p>"
                        .into()
                } else {
                    String::new()
                }
            },
        })
    }

    pub(crate) fn forge(&self) -> Option<(&'static str, &str)> {
        let link = self.links.iter().find(|link| link.label == "Repository")?;
        let host = url::Url::parse(&link.url).ok()?;
        let name = match host.host_str() {
            Some("github.com" | "www.github.com") => "GitHub",
            Some("gitlab.com" | "www.gitlab.com") => "GitLab",
            Some("codeberg.org") => "Codeberg",
            Some("bitbucket.org") => "Bitbucket",
            _ => "Source repository",
        };
        Some((name, &link.url))
    }

    pub(crate) fn resource_links(&self) -> String {
        let mut links = String::new();
        if let Some((label, url)) = self.forge() {
            let icon = match label {
                "GitHub" => include_str!("../icons/github.svg"),
                "GitLab" => include_str!("../icons/gitlab.svg"),
                _ => "",
            };
            links.push_str(&format!(
                "<a href=\"{}\">{icon}<span>{label}</span></a>",
                esc(url)
            ));
        }
        // One link per registry, the project's own package first; the packages
        // page lists every package.
        let mut registries = std::collections::HashSet::new(); // bounded: MAX_LINKS.
        for listing in &self.listings {
            if !registries.insert(listing.label.as_str()) {
                continue;
            }
            // crates.io has no vector mark of its own: the Rust mark stands in.
            let icon = match listing.label.as_str() {
                "crates.io" => include_str!("../icons/crates-io.svg"),
                "npm" => include_str!("../icons/npm.svg"),
                "PyPI" => include_str!("../icons/pypi.svg"),
                _ => "",
            };
            links.push_str(&format!(
                "<a href=\"{}\">{icon}<span>{}</span></a>",
                esc(&listing.url),
                esc(&listing.label)
            ));
        }
        if let Some(link) =
            self.links.iter().find(|link| link.label == "Issues")
        {
            links.push_str(&format!(
                "<a href=\"{}\">Report an issue</a>",
                esc(&link.url)
            ));
        }
        links
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gitlab_resources_use_the_actual_host_and_icon() {
        let software = Software {
            links: vec![super::super::FactLink {
                label: "Repository".into(),
                url:   "https://gitlab.com/example/project".into(),
            }],
            ..Default::default()
        };
        let html = software.resource_links();
        assert!(html.contains("data-icon=\"gitlab\""));
        assert!(html.contains(">GitLab</span>"));
        assert!(!html.contains(">GitHub"));
    }
}
