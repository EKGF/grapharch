//! Logins for configured SPARQL endpoints.
//!
//! A project's definitions say which endpoint to ask, and anyone who can
//! propose a change can change them. So a definition cannot name a login.
//! Each login names the one endpoint that may receive it, inside the value
//! that its owner wrote or encrypted, and only variables with [`PREFIX`]
//! are read.
mod entry;

#[cfg(test)]
mod tests;

pub(crate) use entry::Login;
use {
    anyhow::{Result, bail, ensure},
    dotenvage::{EnvFolder, FolderVariable, SecretManager, SecretsError},
    entry::{Entry, Place},
    grapharch_core::diagnostics::{Diagnostic, Severity},
    std::path::Path,
    url::{Host, Url},
};

/// What the name of every login variable starts with. dotenvage encrypts such
/// a variable without being asked, because of the word `CREDENTIAL`.
const PREFIX: &str = "GRAPHARCH_CREDENTIAL_";
/// Stable diagnostic code of a login that nobody can read.
const UNREADABLE: &str = "endpoint-login-unreadable";

/// The logins of one build: those of its process environment, then those of
/// the `.env` files beside its sources.
#[derive(Debug, Default)]
pub struct EndpointLogins {
    environment: Vec<Entry>, // bounded: the variables with the prefix.
    files:       Vec<Entry>, // bounded: the same, of one folder.
}

impl EndpointLogins {
    /// Read the logins of the process environment and of the `.env` files in
    /// `folder`, as dotenvage layers them. A login that cannot be read is
    /// kept as such, for the message about an endpoint that lacks one.
    pub async fn read(folder: &Path) -> Result<Self> {
        let folder = EnvFolder::new(folder);
        let files = tokio::task::spawn_blocking(move || {
            folder.variables(|name| name.starts_with(PREFIX))
        })
        .await?;
        let environment = std::env::vars_os().filter_map(|(name, value)| {
            let name = name.into_string().ok()?;
            // A value that is not text has the wrong form.
            name.starts_with(PREFIX)
                .then(|| (name, value.into_string().unwrap_or_default()))
        });
        Ok(Self::layered(environment, files))
    }

    fn layered(
        environment: impl IntoIterator<Item = (String, String)>,
        files: Result<Vec<FolderVariable>, SecretsError>,
    ) -> Self {
        let mut files: Vec<Entry> = match files {
            Ok(variables) => variables.iter().map(Entry::of_file).collect(),
            Err(error) => vec![Entry::unreadable_file(&error)],
        };
        let mut kept = Vec::new(); // bounded: the variables with the prefix.
        for (name, value) in environment {
            let in_files = files.iter().position(|entry| entry.place.is(&name));
            // A shell that copies a `.env` file into its environment copies
            // the encrypted value: the file has the readable one.
            if SecretManager::is_encrypted(&value) && in_files.is_some() {
                continue;
            }
            if let Some(position) = in_files {
                files.remove(position);
            }
            kept.push(Entry::of_environment(name, &value));
        }
        kept.sort_by(|a, b| a.place.cmp(&b.place));
        Self { environment: kept, files }
    }

    /// The login for exactly `endpoint`: the same scheme, host, port and
    /// path.
    pub(crate) fn of(&self, endpoint: &Url) -> Result<Option<&Login>> {
        for layer in [&self.environment, &self.files] {
            let mut found = layer
                .iter()
                .filter_map(|entry| entry.login.as_ref().ok())
                .filter(|login| login.endpoint == *endpoint);
            let Some(login) = found.next() else { continue };
            if let Some(other) = found.next() {
                bail!(
                    "{} and {} are both logins for {endpoint}; keep one of \
                     them",
                    login.place,
                    other.place
                )
            }
            ensure!(
                endpoint.scheme() == "https" || is_this_computer(endpoint),
                "{} is a login for {endpoint}, which would send it over the \
                 network unencrypted; use an https address in both places",
                login.place
            );
            return Ok(Some(login));
        }
        Ok(None)
    }

    /// Why `endpoint` refused a request that carried `login`.
    pub(crate) fn refusal(
        &self,
        endpoint: &Url,
        login: Option<&Login>,
    ) -> String {
        if let Some(login) = login {
            return format!("{endpoint} refuses the login in {}", login.place);
        }
        let mut message = format!(
            "{endpoint} asks for a login, and this build has none for that \
             address. Set a variable in the environment of the build or in a \
             .env file beside the sources, with a name that starts with \
             {PREFIX} and one of these values: \"{endpoint} bearer <token>\" \
             or \"{endpoint} basic <user>:<password>\""
        );
        for (place, fault) in self.unreadable() {
            message.push_str(&format!(". {place} {fault}"));
        }
        message
    }

    /// What the answer of `endpoint` to a request without a login may lack,
    /// if any login could not be read.
    pub(crate) fn doubt(&self, endpoint: &Url) -> Option<Diagnostic> {
        let mut faults = String::new();
        for (place, fault) in self.unreadable() {
            if !faults.is_empty() {
                faults.push_str("; ");
            }
            faults.push_str(&format!("{place} {fault}"));
        }
        (!faults.is_empty()).then(|| {
            Diagnostic::new(
                Severity::Warning,
                UNREADABLE,
                format!(
                    "{endpoint} answered without a login. If one of these is \
                     its login, the answer may be incomplete: {faults}"
                ),
                endpoint.as_str(),
            )
            .suggest(
                "Give this build the key or a readable value, or remove the \
                 variable",
            )
        })
    }

    fn unreadable(&self) -> impl Iterator<Item = (&Place, &entry::Fault)> {
        self.environment
            .iter()
            .chain(&self.files)
            .filter_map(|entry| {
                Some((&entry.place, entry.login.as_ref().err()?))
            })
    }
}

/// Whether a request to `endpoint` stays on this computer.
pub(crate) fn is_this_computer(endpoint: &Url) -> bool {
    match endpoint.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}
