//! One login variable: where it is, and what it says.
use {
    base64::{Engine, engine::general_purpose::STANDARD},
    dotenvage::{FolderVariable, SecretManager, SecretsError},
    grapharch_core::sparql,
    reqwest::header::HeaderValue,
    std::{fmt, path::Path},
    url::Url,
};

/// Where a login variable is. Its text names no folder, because it can
/// appear in a published report.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Place {
    Environment {
        name: String,
    },
    File {
        name: String,
        file: String,
    },
    /// A `.env` file that cannot be read at all.
    WholeFile {
        file: String,
    },
}

impl Place {
    /// Whether this is the variable `name`.
    pub(super) fn is(&self, name: &str) -> bool {
        match self {
            Self::Environment { name: own } | Self::File { name: own, .. } => {
                own == name
            },
            Self::WholeFile { .. } => false,
        }
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Environment { name } => {
                write!(f, "{name} in the environment")
            },
            Self::File { name, file } => write!(f, "{name} in {file}"),
            Self::WholeFile { file } => write!(f, "The file {file}"),
        }
    }
}

/// Why a login variable is of no use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    NoKey,
    WrongKey,
    Encrypted,
    Form,
    File,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoKey => {
                "is encrypted, and this build has no usable dotenvage key"
            },
            Self::WrongKey => {
                "cannot be decrypted with the dotenvage key of this build"
            },
            Self::Encrypted => {
                "is encrypted; only a value in a .env file is decrypted"
            },
            Self::Form => {
                "does not have the form \"<endpoint> bearer <token>\" or \
                 \"<endpoint> basic <user>:<password>\""
            },
            Self::File => "cannot be read",
        })
    }
}

/// A login, and the one endpoint that may receive it.
pub(crate) struct Login {
    pub(super) endpoint: Url,
    pub(super) place:    Place,
    authorization:       HeaderValue,
}

impl Login {
    /// The value of the `Authorization` header, marked as sensitive.
    pub(crate) fn authorization(&self) -> HeaderValue {
        self.authorization.clone()
    }

    fn parse(place: &Place, value: &str) -> Result<Self, Fault> {
        let word = |text: &str| {
            text.trim()
                .split_once(char::is_whitespace)
                .map(|(word, rest)| (word.to_owned(), rest.trim().to_owned()))
                .ok_or(Fault::Form)
        };
        let (endpoint, rest) = word(value)?;
        let (kind, secret) = word(&rest)?;
        let authorization = match kind.to_ascii_lowercase().as_str() {
            "bearer" if !secret.contains(char::is_whitespace) => {
                format!("Bearer {secret}")
            },
            "basic"
                if secret
                    .split_once(':')
                    .is_some_and(|(user, _)| !user.is_empty()) =>
            {
                format!("Basic {}", STANDARD.encode(secret))
            },
            _ => return Err(Fault::Form),
        };
        let mut authorization =
            HeaderValue::try_from(authorization).map_err(|_| Fault::Form)?;
        authorization.set_sensitive(true);
        Ok(Self {
            endpoint: sparql::endpoint(&endpoint).map_err(|_| Fault::Form)?,
            place: place.clone(),
            authorization,
        })
    }
}

impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Login")
            .field("endpoint", &self.endpoint.as_str())
            .field("place", &self.place)
            .finish_non_exhaustive()
    }
}

/// One variable whose name says that it is a login.
#[derive(Debug)]
pub(super) struct Entry {
    pub(super) place: Place,
    pub(super) login: Result<Login, Fault>,
}

impl Entry {
    fn new(place: Place, value: Result<&str, Fault>) -> Self {
        let login = value.and_then(|value| Login::parse(&place, value));
        Self { place, login }
    }

    pub(super) fn of_environment(name: String, value: &str) -> Self {
        let value = if SecretManager::is_encrypted(value) {
            Err(Fault::Encrypted)
        } else {
            Ok(value)
        };
        Self::new(Place::Environment { name }, value)
    }

    pub(super) fn of_file(variable: &FolderVariable) -> Self {
        let place = Place::File {
            name: variable.name().to_owned(),
            file: file_name(variable.path()),
        };
        let value = variable.value().map_err(|error| {
            match error {
                SecretsError::KeyLoadFailed(_) => Fault::NoKey,
                SecretsError::UndecryptableValue { .. } => Fault::WrongKey,
                _ => Fault::Form,
            }
        });
        Self::new(place, value)
    }

    pub(super) fn unreadable_file(error: &SecretsError) -> Self {
        let file = match error {
            SecretsError::EnvFileReadFailed { path, .. } |
            SecretsError::EnvFileParseFailed { path, .. } => {
                file_name(Path::new(path))
            },
            _ => ".env".to_owned(),
        };
        Self::new(Place::WholeFile { file }, Err(Fault::File))
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
