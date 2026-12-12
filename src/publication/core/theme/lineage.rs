//! Resolution of a profile's theme through its `ga:baseTheme` chain.
use {
    super::Builtin,
    crate::publication::core::view::RevisionView,
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

/// The selected theme followed by its bases, most specific first.
pub(crate) struct Lineage {
    // bounded: at most MAX_DEPTH themes.
    themes:  Vec<NamedNode>,
    builtin: Builtin,
}

const MAX_DEPTH: usize = 8;

impl Lineage {
    /// Website themes use one explicit/profile or owner-default resolution,
    /// independent of the CLI entry point and software-project metadata.
    pub(crate) async fn website(
        view: &RevisionView,
        profile: &NamedNode,
        project: &NamedNode,
    ) -> Result<Self> {
        let default = if view.optional(profile, "theme").await?.is_some() {
            Builtin::Repository.iri()
        } else {
            Self::website_default(view, project).await?
        };
        Self::selected_theme(view, profile, default).await
    }

    async fn website_default(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<NamedNode> {
        if let Some(repository) = view.optional(project, "repository").await? {
            let Term::NamedNode(repository) = repository else {
                bail!("project repository must be an IRI")
            };
            let url = url::Url::parse(repository.as_str())?;
            if matches!(
                url.host_str(),
                Some("github.com" | "www.github.com")
            ) && let Some(owner) = url
                .path_segments()
                .and_then(|mut path| path.next())
                .filter(|owner| !owner.is_empty())
            {
                let owner = NamedNode::new(format!(
                    "https://github.com/{}",
                    owner.to_ascii_lowercase()
                ))?;
                if let Some(theme) =
                    view.optional(&owner, "defaultWebsiteTheme").await?
                {
                    let Term::NamedNode(theme) = theme else {
                        bail!(
                            "owner {owner} ga:defaultWebsiteTheme must be a \
                             theme IRI"
                        )
                    };
                    return Ok(theme);
                }
            }
        }
        Ok(Builtin::Repository.iri())
    }

    /// Resolve a profile's explicit theme or the renderer's named default.
    pub(crate) async fn read(
        view: &RevisionView,
        profile: &NamedNode,
        default: Builtin,
    ) -> Result<Self> {
        Self::selected_theme(view, profile, default.iri()).await
    }

    async fn selected_theme(
        view: &RevisionView,
        profile: &NamedNode,
        default: NamedNode,
    ) -> Result<Self> {
        let mut current = match view.optional(profile, "theme").await? {
            None => default,
            Some(Term::NamedNode(theme)) => theme,
            Some(_) => bail!("profile {profile} ga:theme must be a theme IRI"),
        };
        let mut themes = Vec::new();
        loop {
            ensure!(
                !themes.contains(&current),
                "theme {current} has a cyclic ga:baseTheme chain"
            );
            ensure!(
                themes.len() < MAX_DEPTH,
                "theme chain exceeds {MAX_DEPTH} themes"
            );
            // Catalogue themes are engine identities; views of a collection
            // stage need not contain the retained catalogue.
            ensure!(
                Builtin::from_iri(&current).is_some() ||
                    view.has_type(&current, "Theme").await?,
                "{current} is not a declared ga:Theme"
            );
            themes.push(current.clone());
            match view.optional(&current, "baseTheme").await? {
                Some(Term::NamedNode(base)) => current = base,
                None => break,
                Some(_) => bail!("{current} ga:baseTheme must be a theme IRI"),
            }
        }
        let builtin =
            themes.iter().find_map(Builtin::from_iri).ok_or_else(|| {
                anyhow::anyhow!(
                    "theme {} must refine a GraphArch catalogue theme through \
                     ga:baseTheme",
                    themes[0]
                )
            })?;
        Ok(Self { themes, builtin })
    }

    /// The nearest catalogue theme, which selects bundled HTML skins.
    pub(crate) fn builtin(&self) -> Builtin { self.builtin }

    pub(crate) fn selected(&self) -> &NamedNode { &self.themes[0] }

    pub(crate) fn themes(&self) -> &[NamedNode] { &self.themes }
}
