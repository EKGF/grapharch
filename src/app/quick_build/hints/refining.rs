//! Which resources refine the website.
use {
    super::{
        super::definitions::SiteTarget,
        files::HintPlace,
        merge::Merged,
        statement::{HintNode, HintStatement, Places},
    },
    anyhow::{Result, bail},
    grapharch_core::{
        namespace::term,
        site_issue::SiteIssue,
        view::RevisionView,
        website_address::WebsiteAddress,
    },
    oxrdf::NamedNode,
};

/// The resources that refine the website, and whether a project with a
/// website target is among them.
#[derive(Default)]
pub(super) struct Refining {
    pub(super) nodes:     Vec<HintNode>,
    targeted:             bool,
    /// What is wrong with how the website target states its address.
    // bounded: one per property that states it wrongly.
    pub(super) misplaced: Vec<SiteIssue>,
    /// The files of several projects between which nothing decides.
    pub(super) competing: Vec<String>,
}

impl Refining {
    pub(super) async fn of(
        view: &RevisionView,
        places: &Places,
    ) -> Result<Self> {
        let mut refining = Self {
            nodes: HintNode::declared(view, "SiteOverlay", places)
                .await?
                .into_iter()
                .map(|(_, node)| HintNode::overlay(node))
                .collect(), // bounded: checked by `declared`.
            ..Self::default()
        };
        // Projects by place, those that define the site apart: first the
        // ones that state its address.
        let mut websites = Vec::new(); // bounded: checked by `declared`.
        let mut unaddressed = Vec::new(); // bounded: as above.
        let mut plain = Vec::new(); // bounded: as above.
        for (file, project) in
            HintNode::declared(view, "Project", places).await?
        {
            let own = places[&file] != HintPlace::Elsewhere;
            if let Some(site) = SiteTarget::of(view, &project).await? {
                let found = (own, file, project);
                if site.is_addressed() {
                    websites.push(found);
                } else {
                    unaddressed.push(found);
                }
            } else if view
                .objects(&project, "target")
                .await?
                .next()
                .await?
                .is_none()
            {
                plain.push((own, file, project));
            }
        }
        websites.append(&mut unaddressed);
        let is_own = |found: &&(bool, String, NamedNode)| found.0;
        let own_plain: Vec<_> = plain.iter().filter(is_own).collect();
        let own_website = websites.iter().find(is_own);
        let chosen: Vec<&(bool, String, NamedNode)> =
            if own_website.is_some() || !own_plain.is_empty() {
                own_website.into_iter().chain(own_plain).collect()
            } else {
                let candidates = if websites.is_empty() {
                    &plain
                } else {
                    &websites
                };
                if candidates.len() > 1 {
                    refining.competing = candidates
                        .iter()
                        .map(|(_, file, _)| file.clone())
                        .collect();
                    refining.competing.sort();
                    refining.competing.dedup();
                    Vec::new()
                } else {
                    candidates.iter().collect()
                }
            };
        for (_, _, project) in chosen {
            if let Some(website) = SiteTarget::of(view, project).await? {
                refining.targeted = true;
                refining.misplaced.extend(
                    WebsiteAddress::misplaced(view, website.iri()).await?,
                );
            }
            for node in HintNode::of_project(view, project).await? {
                if !refining.nodes.contains(&node) {
                    refining.nodes.push(node);
                }
            }
        }
        Ok(refining)
    }

    pub(super) async fn merged(
        &self,
        view: &RevisionView,
        places: &Places,
        content_rule: Option<&str>,
    ) -> Result<Merged> {
        let mut statements: Vec<HintStatement> = Vec::new();
        for node in &self.nodes {
            statements.extend(node.statements(view, places).await?);
        }
        if !self.targeted &&
            let Some(revision) = statements.iter().find(|statement| {
                statement.place != HintPlace::Elsewhere &&
                    statement.property == term("contentRevision")
            })
        {
            bail!(
                "{} states ga:contentRevision on {}, which has no \
                 specification target to publish from it",
                revision.file,
                revision.node
            )
        }
        if self.targeted {
            // Its collectors are those of its own specifications.
            statements
                .retain(|statement| statement.property != term("collector"));
        }
        Ok(Merged::decide(
            statements,
            self.targeted,
            content_rule,
        ))
    }
}
