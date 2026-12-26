//! Where the editions of a specification are published in the website. A
//! stated address beneath the website's own (`ga:thisVersion`) is a place in
//! it; without one the editions are at `spec/<slug>/`.
use {
    super::{
        placement::SPECS_FOLDER,
        project::{DefinedProject, DefinedTarget},
        revision::ContentRevision,
    },
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::{
        definitions::Renderer,
        publication_url::PublicationUrl,
        specs::EditionRoute,
    },
    oxrdf::NamedNode,
};

/// The website folder of each edition of one specification.
pub(super) struct EditionPlaces {
    /// The folder of the only edition, or the one that holds the versions
    /// whose own address is not stated.
    folder: String,
    /// The declared versions that state their address, by folder name.
    // bounded: MAX_REVISIONS.
    stated: Vec<(String, EditionRoute)>,
}

impl EditionPlaces {
    /// The places of `project`, which is published as `versions` or, without
    /// them, as one edition in a website at `site`.
    pub(super) fn of(
        project: &DefinedProject,
        slug: &str,
        versions: &[ContentRevision],
        site: Option<&url::Url>,
    ) -> Result<Self> {
        let standard = format!("{SPECS_FOLDER}{slug}/");
        if versions.is_empty() {
            let stated = project.edition().and_then(|target| {
                Some((target, target.this_version.as_ref()?))
            });
            let place = match stated {
                Some((target, address)) => {
                    Self::within(site, address, &target.iri)?
                },
                None => None,
            };
            let folder =
                place.map_or(standard, |place| place.as_str().to_owned());
            return Ok(Self { folder, stated: Vec::new() });
        }
        let mut stated = Vec::new();
        // The folders whose versions are named by their reference.
        let mut shared: Vec<(&ContentRevision, String)> = Vec::new();
        for version in versions {
            let Some((node, address)) = &version.address else {
                continue;
            };
            let Some(place) = Self::within(site, address, node)? else {
                continue;
            };
            let name = version.slug();
            if let Some(folder) =
                place.as_str().strip_suffix(&format!("{name}/")) &&
                (folder.is_empty() || folder.ends_with('/')) &&
                !shared.iter().any(|(_, other)| other == folder)
            {
                shared.push((version, folder.to_owned()));
            }
            stated.push((name, place));
        }
        let follows = versions
            .iter()
            .find(|version| !stated.iter().any(|(n, _)| *n == version.slug()));
        if let (Some(follows), [first, second, ..]) =
            (follows, shared.as_slice())
        {
            bail!(
                "the versions {} and {} are published in different folders, \
                 {} and {}, so the place of {} is not clear; state its \
                 ga:thisVersion",
                first.0.reference(),
                second.0.reference(),
                first.1,
                second.1,
                follows.reference()
            )
        }
        let folder = match shared.pop() {
            Some((_, folder)) => folder,
            None => standard,
        };
        let places = Self { folder, stated };
        places.distinct(versions)?;
        Ok(places)
    }

    /// The place of `address`, which `node` states, in the website at
    /// `site`; `None` when it is somewhere else.
    fn within(
        site: Option<&url::Url>,
        address: &url::Url,
        node: &NamedNode,
    ) -> Result<Option<EditionRoute>> {
        let Some(site) = site else { return Ok(None) };
        let base = format!("{}/", site.as_str().trim_end_matches('/'));
        let Some(place) = address.as_str().strip_prefix(&base) else {
            return Ok(None);
        };
        ensure!(
            !place.is_empty(),
            "{node} ga:thisVersion {address} is the address of the website"
        );
        EditionRoute::try_new(&format!("{}/", place.trim_end_matches('/')))
            .map(Some)
            .with_context(|| {
                format!("{node} ga:thisVersion {address} is not a directory")
            })
    }

    /// The folder of `version`, or of the only edition.
    pub(super) fn route(
        &self,
        version: Option<&ContentRevision>,
    ) -> Result<EditionRoute> {
        let Some(version) = version else {
            return EditionRoute::try_new(&self.folder);
        };
        let name = version.slug();
        match self.stated.iter().find(|(stated, _)| *stated == name) {
            Some((_, route)) => Ok(route.clone()),
            None => EditionRoute::try_new(&format!("{}{name}/", self.folder)),
        }
    }

    /// Two versions need different folders.
    fn distinct(&self, versions: &[ContentRevision]) -> Result<()> {
        let mut taken: Vec<(EditionRoute, &str)> = Vec::new(); // bounded: MAX_REVISIONS.
        for version in versions {
            let route = self.route(Some(version))?;
            if let Some((_, other)) =
                taken.iter().find(|(other, _)| *other == route)
            {
                bail!(
                    "the Git references {other} and {} would both be \
                     published at {}",
                    version.reference(),
                    route.as_str()
                )
            }
            taken.push((route, version.reference()));
        }
        Ok(())
    }
}

/// The website folder of one target of a specification.
#[derive(Clone, Debug)]
pub(super) struct TargetPlace {
    pub(super) target: NamedNode,
    pub(super) route:  EditionRoute,
    /// The target keeps its declared place beneath the project's website,
    /// which the generated site stands for.
    pub(super) kept:   bool,
}

impl TargetPlace {
    /// Place the edition of `project` at `folder` and every other target
    /// beneath it at its declared destination, except that a target declared
    /// beneath the project's own website keeps its declared place relative
    /// to that website, unless it is one of several `versions`.
    pub(super) fn all(
        project: &DefinedProject,
        folder: &EditionRoute,
        versions: bool,
    ) -> Result<Vec<Self>> {
        for target in &project.targets {
            if let (true, Some(address)) = (versions, &target.this_version) {
                bail!(
                    "{} states ga:thisVersion {address}, but it is published \
                     in several versions; state it on the ga:ContentRevision \
                     that is published there",
                    target.iri
                )
            }
        }
        let site = project.site();
        let within = |target: &DefinedTarget| {
            let place = target
                .destination
                .strip_prefix(&site?.destination)?
                .strip_prefix('/')?;
            (!versions).then(|| place.trim_end_matches('/').to_owned())
        };
        let edition = project
            .targets
            .iter()
            .find(|target| target.is_edition() && within(target).is_none())
            .map(|target| &target.iri);
        project
            .targets
            .iter()
            .filter(|target| site.is_none_or(|site| site.iri != target.iri))
            .map(|target| {
                let kept = within(target);
                let route = match &kept {
                    Some(place) => format!("{place}/"),
                    None if Some(&target.iri) == edition => {
                        folder.as_str().to_owned()
                    },
                    None => {
                        format!(
                            "{}{}/",
                            folder.as_str(),
                            target.destination.trim_end_matches('/')
                        )
                    },
                };
                Ok(Self {
                    target: target.iri.clone(),
                    route:  EditionRoute::try_new(&route).with_context(
                        || {
                            format!(
                                "place {} of {}",
                                target.iri, project.relative
                            )
                        },
                    )?,
                    kept:   kept.is_some(),
                })
            })
            .collect() // bounded: the project's capped targets.
    }

    /// The published address in the website at `site`.
    pub(super) fn address(
        &self,
        site: &url::Url,
    ) -> Result<(NamedNode, PublicationUrl)> {
        let address = site.join(self.route.as_str())?;
        Ok((
            self.target.clone(),
            PublicationUrl::try_new(address.as_str())?,
        ))
    }
}

impl DefinedTarget {
    /// Whether its HTML can be the edition of a specification.
    fn is_edition(&self) -> bool {
        matches!(
            self.renderer,
            Renderer::Specification | Renderer::SpecificationPages
        )
    }
}

impl DefinedProject {
    /// The first target that can be the edition.
    fn edition(&self) -> Option<&DefinedTarget> {
        self.targets.iter().find(|target| target.is_edition())
    }
}
