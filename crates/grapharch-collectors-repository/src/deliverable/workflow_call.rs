//! Jobs that call a reusable workflow. The called workflow is often in
//! another repository and is not read: what the caller hands it says what it
//! publishes.
use {
    super::workflow::{Inputs, Signal, UPLOAD_TOKENS},
    grapharch_core::repository::package::Ecosystem,
    serde::Deserialize,
};

/// Words of an input name that say the called workflow uploads something.
const PUBLISH_WORDS: &[&str] = &["publish", "upload"];

/// Words of an input name that name a registry.
const REGISTRY_WORDS: &[(&str, Ecosystem)] = &[
    ("crate", Ecosystem::Cargo),
    ("crates", Ecosystem::Cargo),
    ("cargo", Ecosystem::Cargo),
    ("pypi", Ecosystem::PyPI),
    ("npm", Ecosystem::Npm),
];

/// The secrets a job hands to the workflow it calls.
#[derive(Deserialize, Default)]
#[serde(untagged)]
pub(super) enum Secrets {
    /// No `secrets` key.
    #[default]
    None,
    /// `secrets: inherit`: every secret, so no single one says anything.
    Inherit(
        #[expect(dead_code, reason = "only read by the deserializer")] String,
    ),
    Named(Inputs),
}

/// A job's call of a reusable workflow.
pub(super) struct Call<'a> {
    pub(super) uses:    &'a str,
    pub(super) with:    &'a Inputs,
    pub(super) secrets: &'a Secrets,
}

impl Call<'_> {
    /// The registry an input such as `publish-crates` switches on.
    fn registry(input: &str) -> Option<Ecosystem> {
        let name = input.to_ascii_lowercase();
        let mut words = name.split(['-', '_']);
        if !PUBLISH_WORDS.contains(&words.next()?) {
            return None;
        }
        words.find_map(|word| {
            REGISTRY_WORDS
                .iter()
                .find(|(registry, _)| *registry == word)
                .map(|(_, ecosystem)| *ecosystem)
        })
    }

    /// The uploads the call switches on with an input that is literally
    /// `true`, or pays for with an upload token.
    pub(super) fn signals(&self) -> Vec<(Signal, String)> {
        let workflow = self.uses.split('@').next().unwrap_or_default();
        let publish = |ecosystem| {
            Signal::Publish { ecosystem, directory: None, package: None }
        };
        let mut out = Vec::new(); // bounded: inputs and secrets of one job.
        for (name, value) in self.with {
            if value.text() == "true" &&
                let Some(ecosystem) = Self::registry(name)
            {
                out.push((
                    publish(ecosystem),
                    format!("calls {workflow} with {name}: true"),
                ));
            }
        }
        if let Secrets::Named(secrets) = self.secrets {
            for (token, ecosystem) in UPLOAD_TOKENS {
                if secrets.contains_key(*token) {
                    out.push((
                        publish(*ecosystem),
                        format!(
                            "calls {workflow} with the upload token {token}"
                        ),
                    ));
                }
            }
        }
        out
    }
}
