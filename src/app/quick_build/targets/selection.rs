//! The targets one build publishes, grouped by the collection they share.
use {
    super::{
        build::TargetBuild,
        declared::{DeclaredTarget, DeclaredTargets},
    },
    anyhow::{Context, Result},
    grapharch_core::definitions::Renderer,
    oxrdf::NamedNode,
    std::{fmt, str::FromStr},
};

/// The target IRI that `--target` names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetSelector(NamedNode);

impl FromStr for TargetSelector {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        NamedNode::new(value)
            .map(Self)
            .context("a target is named by its IRI")
    }
}

impl fmt::Display for TargetSelector {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl DeclaredTargets {
    /// The builds that publish every declared target, or the selected one.
    /// A specification that a website of its project publishes beneath itself
    /// is part of that website's build, also when it is the selected one.
    pub(in crate::app::quick_build) fn builds(
        &self,
        selector: Option<&TargetSelector>,
    ) -> Result<Vec<TargetBuild>> {
        let chosen: Vec<&DeclaredTarget> = match selector {
            None => self.targets.iter().collect(),
            Some(selector) => vec![self.find(selector)?],
        }; // bounded: the declared targets.
        let mut builds: Vec<TargetBuild> = Vec::new(); // bounded: as above.
        for target in chosen {
            if let Some(host) = target.hosts(&self.targets).next() {
                if selector.is_some() {
                    builds.push(self.website(host));
                }
                continue;
            }
            if target.renderer == Renderer::Website {
                builds.push(self.website(target));
                continue;
            }
            if target.renderer.arranges_scope() {
                builds.push(TargetBuild::document(target.clone()));
                continue;
            }
            match builds.iter_mut().find(|build| build.collects_for(target)) {
                Some(build) => build.publish_too(target.clone()),
                None => builds.push(TargetBuild::files(target.clone())),
            }
        }
        Ok(builds)
    }

    fn website(&self, site: &DeclaredTarget) -> TargetBuild {
        TargetBuild::website(
            site.clone(),
            self.targets
                .iter()
                .filter(|target| {
                    target
                        .hosts(&self.targets)
                        .any(|host| std::ptr::eq(host, site))
                })
                .cloned()
                .collect(), // bounded: the declared targets.
        )
    }

    fn find(&self, selector: &TargetSelector) -> Result<&DeclaredTarget> {
        self.targets
            .iter()
            .find(|target| target.iri == selector.0)
            .with_context(|| {
                format!(
                    "no target {selector} is declared; choose one of {}",
                    self.targets
                        .iter()
                        .map(|target| target.iri.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
    }
}
