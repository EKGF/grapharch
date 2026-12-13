//! The remote image allowlist and delivery of one website profile: declared
//! on the profile, else by the nearest theme of its lineage declaring them.
use {
    super::{Delivery, RemoteImageSource},
    crate::publication::core::{
        theme::{Builtin, Lineage},
        view::RevisionView,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    url::Url,
};

/// Most allowlist entries one profile or theme declares.
const MAX_SOURCES: usize = 32;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RemoteImagePolicy {
    // bounded: at most MAX_SOURCES entries.
    sources:  Vec<RemoteImageSource>,
    delivery: Delivery,
}

impl RemoteImagePolicy {
    /// The policy of `profile`: empty, so no remote image, unless declared.
    pub(crate) async fn read(
        view: &RevisionView,
        profile: &NamedNode,
    ) -> Result<Self> {
        let lineage = Lineage::read(view, profile, Builtin::Reader).await?;
        let subjects: Vec<&NamedNode> =
            std::iter::once(profile).chain(lineage.themes()).collect(); // bounded: the profile and at most eight themes.
        let mut policy = Self::default();
        for subject in &subjects {
            let mut rows = view.objects(subject, "remoteImageSource").await?;
            let mut found = false;
            while let Some(row) = rows.next().await? {
                found = true;
                ensure!(
                    policy.sources.len() < MAX_SOURCES,
                    "{subject} exceeds {MAX_SOURCES} remote image sources"
                );
                policy
                    .sources
                    .push(Self::source(view, &row["value"]).await?);
            }
            if found {
                break;
            }
        }
        for subject in &subjects {
            match view.optional(subject, "remoteImageDelivery").await? {
                None => continue,
                Some(Term::Literal(value)) => {
                    policy.delivery = Delivery::parse(value.value())?;
                    break;
                },
                Some(_) => {
                    bail!("{subject} ga:remoteImageDelivery must be a literal")
                },
            }
        }
        Ok(policy)
    }

    async fn source(
        view: &RevisionView,
        value: &Term,
    ) -> Result<RemoteImageSource> {
        let Term::NamedNode(source) = value else {
            bail!("ga:remoteImageSource must be an identified resource")
        };
        let host = view.text(source, "hostPattern").await?;
        let prefix = match view.optional(source, "pathPrefix").await? {
            None => None,
            Some(Term::Literal(prefix)) => Some(prefix.value().to_owned()),
            Some(_) => bail!("{source} ga:pathPrefix must be a literal"),
        };
        RemoteImageSource::try_new(&host, prefix.as_deref())
    }

    /// The merged allowlist of every profile the project's targets use: an
    /// image any of them allows is collected.
    pub(crate) async fn for_project(
        view: &RevisionView,
        project: &str,
    ) -> Result<Self> {
        let pattern = view.pattern(
            &format!(
                "<{project}> {} ?target . ?target {} ?profile",
                crate::publication::core::namespace::term("target"),
                crate::publication::core::namespace::term("profile")
            ),
            0,
        );
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?profile WHERE {{ {pattern} }} LIMIT 64"
            ))
            .await?;
        let mut policy = Self::default();
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(profile) = &row["profile"] {
                policy.merge(Self::read(view, profile).await?);
            }
        }
        Ok(policy)
    }

    /// Several profiles' policies merged: an image any of them allows.
    pub(crate) fn merge(&mut self, other: Self) {
        for source in other.sources {
            if !self.sources.contains(&source) {
                self.sources.push(source);
            }
        }
        if other.delivery == Delivery::Vendor {
            self.delivery = Delivery::Vendor;
        }
    }

    pub(crate) fn allows(&self, url: &Url) -> bool {
        self.sources.iter().any(|source| source.allows(url))
    }

    /// Whether `value` is an absolute URL this policy allows.
    pub(crate) fn allows_text(&self, value: &str) -> bool {
        Url::parse(value).is_ok_and(|url| self.allows(&url))
    }

    pub(crate) fn delivery(&self) -> Delivery { self.delivery }

    #[cfg(test)]
    pub(crate) fn with_sources(
        sources: Vec<RemoteImageSource>,
        delivery: Delivery,
    ) -> Self {
        Self { sources, delivery }
    }
}
