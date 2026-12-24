//! Where each declared target belongs in the output. A target is published at
//! its `ga:destination` beneath the output root, as every `publication`
//! command does; a specification generated from an ontology file is published
//! at its `ga:destination` beneath the website of its project, as
//! `publication build-site` does.
use {
    super::declared::{DeclaredTarget, DeclaredTargets},
    anyhow::{Result, ensure},
    std::path::PathBuf,
};

/// One place in the output and the target published there.
struct Place<'a> {
    target: &'a DeclaredTarget,
    path:   PathBuf,
    /// The website that publishes the target beneath itself.
    host:   Option<&'a DeclaredTarget>,
}

impl Place<'_> {
    /// Whether the target here may publish around `inner`.
    fn encloses(&self, inner: &Self) -> bool {
        inner.host.is_some_and(|host| {
            std::ptr::eq(host, self.target) ||
                self.target.contains.contains(&host.iri)
        }) || self.target.contains.contains(&inner.target.iri)
    }

    /// PDF and RDF targets own named files, so they may share a directory;
    /// publishing two files of one name fails.
    fn shares(&self, other: &Self) -> bool {
        self.target.renderer.owns_files() && other.target.renderer.owns_files()
    }
}

impl DeclaredTargets {
    /// Fail when two targets would be published to the same place, or one
    /// inside another that does not declare it.
    pub(super) fn check_places(&self) -> Result<()> {
        // bounded: the declared targets, once per website that hosts them.
        let mut places = Vec::new();
        for target in &self.targets {
            let mut hosts = target.hosts(&self.targets).peekable();
            if hosts.peek().is_none() {
                places.push(Place {
                    target,
                    path: target.destination.clone(),
                    host: None,
                });
            }
            places.extend(hosts.map(|host| {
                Place {
                    target,
                    path: host.destination.join(&target.destination),
                    host: Some(host),
                }
            }));
        }
        for (index, place) in places.iter().enumerate() {
            for other in &places[index + 1..] {
                ensure!(
                    place.path != other.path || place.shares(other),
                    "targets {} and {} would both be published to {}; give \
                     one of them another ga:destination",
                    place.target.iri,
                    other.target.iri,
                    place.path.display()
                );
                for (outer, inner) in [(place, other), (other, place)] {
                    ensure!(
                        outer.path == inner.path ||
                            !inner.path.starts_with(&outer.path) ||
                            outer.encloses(inner),
                        "target {inner_iri} would be published to {inner}, \
                         inside {outer} of target {outer_iri}; declare \
                         {outer_iri} ga:containsTarget {inner_iri}, or give \
                         one of them another ga:destination",
                        inner_iri = inner.target.iri,
                        inner = inner.path.display(),
                        outer = outer.path.display(),
                        outer_iri = outer.target.iri,
                    );
                }
            }
        }
        Ok(())
    }
}
