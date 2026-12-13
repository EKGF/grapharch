//! The pure grouping decision.
use {
    super::policy::{PdfGranularity, PdfPolicy},
    crate::publication::core::{
        pdf_name::Slug,
        stable_route::PdfRoute,
        vendored::FamilyPlacement,
    },
    oxrdf::NamedNode,
    std::collections::BTreeMap,
};

/// One ontology that has a PDF of its own unless it is grouped.
#[derive(Clone, Debug)]
pub(in crate::publication::app::quick_build) struct Candidate {
    pub(in crate::publication::app::quick_build) ontology:  NamedNode,
    /// The classes and properties it defines.
    pub(in crate::publication::app::quick_build) terms:     usize,
    pub(in crate::publication::app::quick_build) placement:
        Option<FamilyPlacement>,
}

/// Ontologies published in one PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::publication::app::quick_build) struct PdfGroup {
    pub(in crate::publication::app::quick_build) level:   PdfGranularity,
    /// The family or module the group is.
    pub(in crate::publication::app::quick_build) node:    NamedNode,
    pub(in crate::publication::app::quick_build) title:   String,
    pub(in crate::publication::app::quick_build) slug:    Slug,
    /// Indexes into the candidates, at least two.
    pub(in crate::publication::app::quick_build) members: Vec<usize>,
    pub(in crate::publication::app::quick_build) terms:   usize,
}

impl PdfGroup {
    /// The site route of the group's PDF, `pdf/<slug>.pdf`.
    pub(in crate::publication::app::quick_build) fn route(&self) -> PdfRoute {
        PdfRoute::new(self.slug.as_str(), None)
    }
}

/// The groups of one site; an ontology in none has its own PDF.
#[derive(Debug, Default)]
pub(in crate::publication::app::quick_build) struct PdfPlan {
    // bounded: at most one group per candidate pair.
    pub(in crate::publication::app::quick_build) groups: Vec<PdfGroup>,
}

impl PdfPlan {
    /// Group `candidates` under `policy`: a family whose terms fit the bound
    /// is one PDF, else each module whose terms fit is; a group needs two
    /// ontologies.
    pub(in crate::publication::app::quick_build) fn decide(
        policy: PdfPolicy,
        candidates: &[Candidate],
    ) -> Self {
        let mut plan = Self::default();
        if policy.granularity == PdfGranularity::Ontology {
            return plan;
        }
        // bounded: one entry per candidate.
        let mut families: BTreeMap<&NamedNode, Vec<usize>> = BTreeMap::new();
        for (index, candidate) in candidates.iter().enumerate() {
            if let Some(placement) = &candidate.placement {
                families
                    .entry(&placement.family.node)
                    .or_default()
                    .push(index);
            }
        }
        let terms = |members: &[usize]| -> usize {
            members.iter().map(|&index| candidates[index].terms).sum()
        };
        for members in families.into_values() {
            let family = &candidates[members[0]]
                .placement
                .as_ref()
                .expect("grouped by placement")
                .family;
            let total = terms(&members);
            if policy.granularity == PdfGranularity::Family &&
                total <= policy.bound
            {
                if members.len() > 1 {
                    plan.groups.push(PdfGroup {
                        level: PdfGranularity::Family,
                        node: family.node.clone(),
                        title: family.label.clone(),
                        slug: family.slug.clone(),
                        terms: total,
                        members,
                    });
                }
                continue;
            }
            // bounded: one entry per family member.
            let mut modules: BTreeMap<&NamedNode, Vec<usize>> = BTreeMap::new();
            for &index in &members {
                let placement =
                    candidates[index].placement.as_ref().expect("placed");
                modules.entry(&placement.module.0).or_default().push(index);
            }
            for members in modules.into_values() {
                let total = terms(&members);
                if members.len() < 2 || total > policy.bound {
                    continue;
                }
                let (node, title, slug) = &candidates[members[0]]
                    .placement
                    .as_ref()
                    .expect("placed")
                    .module;
                plan.groups.push(PdfGroup {
                    level: PdfGranularity::Module,
                    node: node.clone(),
                    title: title.clone(),
                    slug: slug.clone(),
                    terms: total,
                    members,
                });
            }
        }
        plan
    }

    /// The group that publishes candidate `index`, if any.
    pub(in crate::publication::app::quick_build) fn group_of(
        &self,
        index: usize,
    ) -> Option<&PdfGroup> {
        self.groups
            .iter()
            .find(|group| group.members.contains(&index))
    }
}
