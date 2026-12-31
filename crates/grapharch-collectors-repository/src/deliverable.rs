//! Deliverables: everything a repository publishes (registry packages,
//! executables, container images, Maven artefacts and release assets),
//! derived statically from manifests, Dockerfiles, POMs and CI workflows.
//! Nothing is built or run.
mod discover;
mod image;
mod maven;
mod model;
mod packages;
mod record;
mod workflow;
mod workflow_call;
mod workflow_run;

pub(crate) use discover::Deliverables;

#[cfg(test)]
mod tests;
