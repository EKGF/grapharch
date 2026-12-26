//! Which edition of a publication a build makes, found out from the CI run
//! and from Git, without a network request. What the run says about its own
//! repository comes first, because its checkout is often detached and shallow.
//! Whatever is not certain gives the default edition, and nothing here fails
//! a build.
mod checkout;
mod ci_run;
mod named_reference;

use {
    checkout::Checkout,
    ci_run::CiRun,
    grapharch_core::pdf_name::{Edition, Slug},
    named_reference::NamedReference,
    sha2::{Digest, Sha256},
    std::path::{Path, PathBuf},
};

/// The name of a branch, such as `feature/search`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BranchName(String);

impl BranchName {
    fn new(name: &str) -> Option<Self> {
        (!name.is_empty()).then(|| Self(name.to_owned()))
    }

    /// The branch that a full reference such as `refs/heads/main` names.
    fn of_reference(reference: &str) -> Option<Self> {
        Self::new(reference.strip_prefix("refs/heads/")?)
    }

    /// The edition of this branch, when `default` is the default branch.
    /// Without a known default branch it is not certain that this is another.
    fn edition(&self, default: Option<&Self>) -> Edition {
        match default {
            Some(default) if default != self => {
                Edition::Named(NameSlug::of(&self.0).0)
            },
            _ => Edition::Default,
        }
    }
}

/// The name of a tag, such as `v1.2.0`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TagName(String);

impl TagName {
    fn new(name: &str) -> Option<Self> {
        (!name.is_empty()).then(|| Self(name.to_owned()))
    }

    /// The version that the tag names: `v1.2.0` is the edition `1-2-0`.
    fn edition(&self) -> Edition {
        let version = self
            .0
            .strip_prefix(['v', 'V'])
            .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
            .unwrap_or(&self.0);
        Edition::Named(NameSlug::of(version).0)
    }
}

/// The slug of the name of a branch or tag.
struct NameSlug(Slug);

impl NameSlug {
    /// The letters and digits of `name`. A name without any, which only other
    /// scripts give, becomes a digest: it is another edition all the same.
    fn of(name: &str) -> Self {
        Self(Slug::from_text(name).unwrap_or_else(|_| {
            let digest = hex::encode(Sha256::digest(name.as_bytes()));
            Slug::try_new(&digest[..12]).expect("hexadecimal digits")
        }))
    }
}

/// What the CI run and Git say about the edition of one source.
#[derive(Clone, Debug, Default)]
pub struct EditionEvidence {
    checkout: Option<Checkout>,
    run:      Option<CiRun>,
}

impl EditionEvidence {
    /// Read the evidence for `source`, a file or directory. What cannot be
    /// read is no evidence.
    pub async fn read(source: &Path) -> Self {
        Self::from_lookup(source, |name| std::env::var(name).ok()).await
    }

    async fn from_lookup(
        source: &Path,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Self {
        let checkout = match Checkout::enclosing(source).await {
            Ok(checkout) => checkout,
            Err(error) => {
                tracing::debug!("Git does not give the edition: {error:#}");
                None
            },
        };
        // Outside its own repository, a run says nothing about the source.
        let run = match &checkout {
            Some(checkout) => {
                CiRun::from_lookup(lookup)
                    .await
                    .filter(|run| run.is_of(checkout))
            },
            None => None,
        };
        Self { checkout, run }
    }

    /// The edition that a build of the source makes.
    pub fn edition(&self) -> Edition {
        let Some(checkout) = &self.checkout else {
            return Edition::Default;
        };
        match &self.run {
            Some(run) => run.edition(checkout),
            None => checkout.edition(),
        }
    }

    /// The edition of the content at `reference`, a branch or tag of the
    /// repository that holds `source`. A build that publishes several
    /// revisions gives each of them its own edition, whatever is checked out.
    pub async fn edition_at(&self, source: &Path, reference: &str) -> Edition {
        let Some(checkout) = &self.checkout else {
            return Edition::Default;
        };
        let default = self
            .run
            .as_ref()
            .and_then(CiRun::default_branch)
            .or(checkout.default.as_ref());
        match NamedReference::find(source, reference).await {
            Ok(Some(NamedReference::Branch(branch))) => branch.edition(default),
            Ok(Some(NamedReference::Tag(tag))) => tag.edition(),
            Ok(None) => Edition::Default,
            Err(error) => {
                tracing::debug!(
                    "Git does not give the edition of {reference}: {error:#}"
                );
                Edition::Default
            },
        }
    }

    /// The directory where Git keeps which branch is checked out.
    pub fn git_directory(&self) -> Option<PathBuf> {
        Some(self.checkout.as_ref()?.git_directory.clone())
    }
}

#[cfg(test)]
mod tests;
