//! The site overlay's vendoring declarations: `ga:authoritativeFor`,
//! `ga:vendored` with `ga:upstreamSpec`, and `ga:vendoredOntologies`.
use {
    crate::publication::core::{namespace::term, view::RevisionView},
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

/// The most IRIs an overlay may declare authoritative or vendored.
const MAX_DECLARATIONS: usize = 256;

/// How a site presents its vendored ontologies (`ga:vendoredOntologies`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum VendoredOntologies {
    /// Listed apart, linking the official specification (`ga:Link`).
    #[default]
    Link,
    /// Listed apart, and republished with a specification and PDF of the
    /// site's own (`ga:Publish`).
    Publish,
}

impl VendoredOntologies {
    fn from_term(value: &Term) -> Result<Self> {
        match value {
            Term::NamedNode(mode) if *mode == term("Link") => Ok(Self::Link),
            Term::NamedNode(mode) if *mode == term("Publish") => {
                Ok(Self::Publish)
            },
            other => {
                bail!(
                    "ga:vendoredOntologies must be ga:Link or ga:Publish, not \
                     {other}"
                )
            },
        }
    }

    /// Whether vendored ontologies are republished.
    pub(crate) fn publishes(self) -> bool { self == Self::Publish }
}

/// The overlay's declarations; empty without an overlay.
#[derive(Clone, Debug, Default)]
pub(crate) struct VendoringOverrides {
    // bounded: MAX_DECLARATIONS each.
    authoritative: Vec<NamedNode>,
    vendored:      Vec<NamedNode>,
    upstream_spec: Option<NamedNode>,
    mode:          VendoredOntologies,
}

impl VendoringOverrides {
    /// The declarations `profile` makes.
    pub(crate) async fn read(
        view: &RevisionView,
        profile: &NamedNode,
    ) -> Result<Self> {
        let authoritative =
            Self::iris(view, profile, "authoritativeFor").await?;
        let vendored = Self::iris(view, profile, "vendored").await?;
        if let Some(both) =
            authoritative.iter().find(|iri| vendored.contains(iri))
        {
            bail!(
                "overlay {profile} declares {both} both ga:authoritativeFor \
                 and ga:vendored"
            );
        }
        let upstream_spec = match view.optional(profile, "upstreamSpec").await?
        {
            None => None,
            Some(Term::NamedNode(spec)) => Some(spec),
            Some(other) => bail!("ga:upstreamSpec must be an IRI, not {other}"),
        };
        ensure!(
            upstream_spec.is_none() || !vendored.is_empty(),
            "overlay {profile} gives ga:upstreamSpec without ga:vendored"
        );
        let mode = match view.optional(profile, "vendoredOntologies").await? {
            None => VendoredOntologies::default(),
            Some(value) => VendoredOntologies::from_term(&value)?,
        };
        Ok(Self { authoritative, vendored, upstream_spec, mode })
    }

    async fn iris(
        view: &RevisionView,
        profile: &NamedNode,
        property: &str,
    ) -> Result<Vec<NamedNode>> {
        let mut found = Vec::new();
        let mut rows = view.objects(profile, property).await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(iri) = &row["value"] else {
                bail!("ga:{property} must be an ontology or namespace IRI")
            };
            ensure!(
                found.len() < MAX_DECLARATIONS,
                "overlay {profile} declares more than {MAX_DECLARATIONS} \
                 ga:{property} IRIs"
            );
            found.push(iri.clone());
        }
        found.sort();
        Ok(found)
    }

    /// Declarations made in code, for tests.
    #[cfg(test)]
    pub(crate) fn declared(
        authoritative: Vec<NamedNode>,
        vendored: Vec<NamedNode>,
        upstream_spec: Option<NamedNode>,
    ) -> Self {
        Self {
            authoritative,
            vendored,
            upstream_spec,
            mode: VendoredOntologies::default(),
        }
    }

    /// The declaration making `ontology` the project's own.
    pub(crate) fn authoritative_for(
        &self,
        ontology: &NamedNode,
    ) -> Option<&NamedNode> {
        self.authoritative.iter().find(|iri| covers(iri, ontology))
    }

    /// The declaration making `ontology` vendored.
    pub(crate) fn vendored(&self, ontology: &NamedNode) -> Option<&NamedNode> {
        self.vendored.iter().find(|iri| covers(iri, ontology))
    }

    pub(crate) fn upstream_spec(&self) -> Option<&NamedNode> {
        self.upstream_spec.as_ref()
    }

    /// How the site presents its vendored ontologies.
    pub(crate) fn mode(&self) -> VendoredOntologies { self.mode }
}

/// Whether the declared ontology or namespace IRI identifies `ontology`.
fn covers(declared: &NamedNode, ontology: &NamedNode) -> bool {
    let declared = declared.as_str();
    let ontology = ontology.as_str();
    declared.trim_end_matches(['#', '/']) ==
        ontology.trim_end_matches(['#', '/']) ||
        (declared.ends_with(['#', '/']) && ontology.starts_with(declared))
}
