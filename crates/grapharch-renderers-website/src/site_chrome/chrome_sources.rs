//! Where website chrome is declared: the profile, then each theme of its
//! lineage from the most specific. The most specific declaration of a chrome
//! property applies, so a house theme can carry identity, header links and a
//! footer to every website selecting it, and a profile can replace them.
use {
    anyhow::Result,
    grapharch_core::theme::Lineage,
    grapharch_render_engine::model::Plan,
    oxrdf::NamedNode,
};

pub(crate) struct ChromeSources {
    profile: NamedNode,
    // bounded: the theme lineage, at most eight themes.
    themes:  Vec<NamedNode>,
}

impl ChromeSources {
    pub async fn read(plan: &Plan) -> Result<Self> {
        let lineage =
            Lineage::website(&plan.source, &plan.profile, &plan.project)
                .await?;
        Ok(Self {
            profile: plan.profile.clone(),
            themes:  lineage.themes().to_vec(),
        })
    }

    pub fn profile(&self) -> &NamedNode { &self.profile }

    /// The most specific subject declaring `property`.
    pub async fn nearest(
        &self,
        plan: &Plan,
        property: &str,
    ) -> Result<Option<&NamedNode>> {
        for subject in std::iter::once(&self.profile).chain(&self.themes) {
            if plan
                .source
                .objects(subject, property)
                .await?
                .next()
                .await?
                .is_some()
            {
                return Ok(Some(subject));
            }
        }
        Ok(None)
    }

    /// The most specific subject declaring `property`, of those that are at
    /// least as specific as `last`.
    pub async fn nearest_up_to(
        &self,
        plan: &Plan,
        property: &str,
        last: &NamedNode,
    ) -> Result<Option<&NamedNode>> {
        let Some(nearest) = self.nearest(plan, property).await? else {
            return Ok(None);
        };
        let place = |subject: &NamedNode| {
            std::iter::once(&self.profile)
                .chain(&self.themes)
                .position(|source| source == subject)
        };
        Ok((place(nearest) <= place(last)).then_some(nearest))
    }

    /// The most specific theme declaring `property`, ignoring the profile.
    pub async fn nearest_theme(
        &self,
        plan: &Plan,
        property: &str,
    ) -> Result<Option<&NamedNode>> {
        for theme in &self.themes {
            if plan
                .source
                .objects(theme, property)
                .await?
                .next()
                .await?
                .is_some()
            {
                return Ok(Some(theme));
            }
        }
        Ok(None)
    }
}
