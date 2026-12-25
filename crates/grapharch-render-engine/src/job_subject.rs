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
