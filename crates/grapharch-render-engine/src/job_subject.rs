//! What a publication job records about: one resolved plan of one target,
//! shared by every renderer, whether it arranges a scope or publishes files.
use {
    grapharch_core::{
        dataset::Dataset,
        definitions::Renderer,
        resolved_plan::ResolvedPlan,
    },
    oxrdf::NamedNode,
};

pub struct JobSubject {
    pub dataset:     Dataset,
    pub handle:      ResolvedPlan,
    pub project:     NamedNode,
    pub target:      NamedNode,
    pub revision:    NamedNode,
    pub renderer:    Renderer,
    /// The published directory, relative to the output of the build.
    pub destination: String,
}

impl JobSubject {
    /// The published directory relative to the output of the build: `.` for
    /// the output itself.
    pub(crate) fn directory(&self) -> &str {
        match self.destination.trim_matches('/') {
            "" => ".",
            directory => directory,
        }
    }

    /// The name under which a job of this plan is published. It depends on
    /// the versions of the sources, the plan and target, GraphArch, and the
    /// `options` of the build, so a build of other content has another one.
    pub fn published_name(&self, options: &[&str]) -> String {
        let mut parts = vec![
            self.project.as_str(),
            self.target.as_str(),
            self.revision.as_str(),
            self.handle.id.as_str(),
            self.handle.snapshot.as_str(),
            super::generator_build::BUILD_LABEL,
        ]; // bounded: these and the few build options.
        parts.extend(options);
        let name = grapharch_core::dataset::identity("publication", &parts);
        name.as_str()
            .rsplit(':')
            .next()
            .unwrap_or_default()
            .to_owned()
    }

    /// Where the published file `route` is, relative to the output of the
    /// build.
    pub(crate) fn located(&self, route: &str) -> String {
        match self.directory() {
            "." => route.to_owned(),
            directory => format!("{directory}/{route}"),
        }
    }
}

impl super::model::Plan {
    /// The recorded identity of this plan's publication jobs.
    pub fn job_subject(&self) -> JobSubject {
        JobSubject {
            dataset:     self.dataset.clone(),
            handle:      self.handle.clone(),
            project:     self.project.clone(),
            target:      self.target.clone(),
            revision:    self.revision.clone(),
            renderer:    self.renderer,
            destination: self.destination.clone(),
        }
    }
}
