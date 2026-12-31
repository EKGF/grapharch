//! GitHub Actions workflows, parsed as typed YAML and never run: the steps
//! that publish packages, push images or attach release assets.
use {
    super::{
        image::{ImageReference, dockerfile},
        model::{Evidence, RepositoryPath},
        workflow_call::{Call, Secrets},
        workflow_run,
    },
    anyhow::{Context, Result},
    grapharch_core::repository::{forge::ForgeRepository, package::Ecosystem},
    serde::Deserialize,
    std::collections::BTreeMap,
};

/// Environment variables that only a registry upload reads. npm's tokens are
/// absent: installing private packages needs them too.
pub(super) const UPLOAD_TOKENS: &[(&str, Ecosystem)] = &[
    ("CARGO_REGISTRY_TOKEN", Ecosystem::Cargo),
    ("MATURIN_PYPI_TOKEN", Ecosystem::PyPI),
    ("UV_PUBLISH_TOKEN", Ecosystem::PyPI),
];

/// A workflow input or environment value.
#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
pub(super) enum Scalar {
    Bool(bool),
    Integer(i64),
    Float(f64),
    Text(String),
}

impl Scalar {
    pub(super) fn text(&self) -> String {
        match self {
            Self::Bool(value) => value.to_string(),
            Self::Integer(value) => value.to_string(),
            Self::Float(value) => value.to_string(),
            Self::Text(value) => value.clone(),
        }
    }
}

pub(super) type Inputs = BTreeMap<String, Scalar>; // bounded: one YAML mapping in a size-capped file.

#[derive(Deserialize)]
struct Step {
    id:                Option<String>,
    name:              Option<String>,
    uses:              Option<String>,
    run:               Option<String>,
    #[serde(rename = "working-directory")]
    working_directory: Option<String>,
    #[serde(default)]
    with:              Inputs,
    #[serde(default)]
    env:               Inputs,
}

#[derive(Deserialize)]
struct Job {
    #[serde(default)]
    env:     Inputs,
    #[serde(default)]
    steps:   Vec<Step>,
    /// The reusable workflow the job calls instead of running steps.
    uses:    Option<String>,
    #[serde(default)]
    with:    Inputs,
    #[serde(default)]
    secrets: Secrets,
}

#[derive(Deserialize)]
struct Workflow {
    #[serde(default)]
    env:  Inputs,
    #[serde(default)]
    jobs: BTreeMap<String, Job>,
}

/// What one workflow step publishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Signal {
    /// A registry upload of the package in `directory` (the root when
    /// `None`), or of the named `package` in a workspace.
    Publish {
        ecosystem: Ecosystem,
        directory: Option<RepositoryPath>,
        package:   Option<String>,
    },
    Maven,
    Image {
        image:      ImageReference,
        dockerfile: Option<RepositoryPath>,
    },
    ReleaseAsset {
        pattern: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Observation {
    pub(super) signal:   Signal,
    pub(super) evidence: Evidence,
}

/// Values `${{ … }}` expressions may resolve to statically.
pub(super) struct Expressions<'a> {
    forge: Option<&'a ForgeRepository>,
    env:   BTreeMap<String, String>, /* bounded: workflow, job and step env
                                      * maps. */
}

impl Expressions<'_> {
    /// `value` with every resolvable expression substituted; `None` when
    /// any expression stays unknown.
    pub(super) fn resolve(&self, value: &str) -> Option<String> {
        let pattern = regex::Regex::new(r"\$\{\{\s*([^}]+?)\s*\}\}")
            .expect("valid expression pattern");
        let mut unresolved = false;
        let out = pattern.replace_all(value, |capture: &regex::Captures| {
            let expression = capture[1].trim();
            let known = match expression {
                "github.repository" => {
                    self.forge
                        .map(|f| format!("{}/{}", f.namespace(), f.name()))
                },
                "github.repository_owner" => {
                    self.forge.map(|f| f.namespace().to_owned())
                },
                "github.event.repository.name" => {
                    self.forge.map(|f| f.name().to_owned())
                },
                other => {
                    other
                        .strip_prefix("env.")
                        .and_then(|name| self.env.get(name).cloned())
                },
            };
            known.unwrap_or_else(|| {
                unresolved = true;
                String::new()
            })
        });
        (!unresolved).then(|| out.into_owned())
    }
}

/// Every publish signal in one workflow file.
pub(super) fn observe(
    path: &RepositoryPath,
    text: &str,
    forge: Option<&ForgeRepository>,
) -> Result<Vec<Observation>> {
    let workflow: Workflow = grapharch_yaml::from_str(text)
        .with_context(|| format!("parse {}", path.as_str()))?;
    let mut out = Vec::new(); // bounded: steps of one size-capped workflow.
    for (job_id, job) in &workflow.jobs {
        if let Some(uses) = &job.uses {
            let call = Call { uses, with: &job.with, secrets: &job.secrets };
            for (signal, detail) in call.signals() {
                out.push(Observation {
                    signal,
                    evidence: Evidence::new(
                        path.clone(),
                        format!("job {job_id}: {detail}"),
                    ),
                });
            }
        }
        let mut images = BTreeMap::<&str, Vec<String>>::new(); // bounded: steps of one job.
        for (index, step) in job.steps.iter().enumerate() {
            let mut expressions = Expressions { forge, env: BTreeMap::new() };
            for (name, value) in
                [&workflow.env, &job.env, &step.env].into_iter().flatten()
            {
                if let Some(value) = expressions.resolve(&value.text()) {
                    expressions.env.insert(name.clone(), value);
                }
            }
            let label = step
                .name
                .clone()
                .or_else(|| step.id.clone())
                .unwrap_or_else(|| format!("step {}", index + 1));
            let evidence = |detail: String| {
                Evidence::new(
                    path.clone(),
                    format!("job {job_id}, {label}: {detail}"),
                )
            };
            let input = |name: &str| step.with.get(name).map(Scalar::text);
            let mut push = |signal: Signal, detail: String| {
                out.push(Observation { signal, evidence: evidence(detail) });
            };
            if let Some(run) = &step.run {
                let directory = step
                    .working_directory
                    .as_deref()
                    .and_then(|d| expressions.resolve(d))
                    .filter(|d| d != ".")
                    .and_then(|d| RepositoryPath::try_new(&d).ok());
                for (signal, detail) in
                    workflow_run::signals(run, directory, &expressions)
                {
                    push(signal, detail);
                }
            }
            // An upload token is only handed to a step that publishes, even
            // when the step runs a script or an action unknown here.
            for (token, ecosystem) in UPLOAD_TOKENS {
                if step.env.contains_key(*token) {
                    push(
                        Signal::Publish {
                            ecosystem: *ecosystem,
                            directory: None,
                            package:   None,
                        },
                        format!("receives the upload token {token}"),
                    );
                }
            }
            let Some(uses) = &step.uses else { continue };
            let action = uses.split('@').next().unwrap_or_default();
            match action {
                "docker/metadata-action" => {
                    if let (Some(id), Some(list)) = (&step.id, input("images"))
                    {
                        images.insert(id, lines(&list));
                    }
                },
                "docker/build-push-action" => {
                    let pushes = input("push").is_some_and(|p| p != "false");
                    let tags = input("tags").unwrap_or_default();
                    let mut references = Vec::new(); // bounded: one step's tags.
                    for tag in lines(&tags) {
                        if let Some(id) = tag
                            .trim()
                            .strip_prefix("${{")
                            .and_then(|t| t.trim().strip_prefix("steps."))
                            .and_then(|t| t.split('.').next())
                        {
                            references.extend(
                                images.get(id).cloned().unwrap_or_default(),
                            );
                        } else {
                            references.push(tag);
                        }
                    }
                    let file = dockerfile(
                        input("file").as_deref(),
                        input("context").as_deref(),
                    );
                    for reference in references.iter().filter(|_| pushes) {
                        let Some(resolved) = expressions.resolve(reference)
                        else {
                            continue
                        };
                        let Ok(image) = ImageReference::parse(&resolved) else {
                            continue
                        };
                        push(
                            Signal::Image { image, dockerfile: file.clone() },
                            format!("{action} pushes {resolved}"),
                        );
                    }
                },
                "softprops/action-gh-release" |
                "ncipollo/release-action" |
                "svenstaro/upload-release-action" => {
                    let files = ["files", "artifacts", "file"]
                        .into_iter()
                        .find_map(input)
                        .unwrap_or_default();
                    for pattern in lines(&files) {
                        push(
                            Signal::ReleaseAsset { pattern: pattern.clone() },
                            format!("{action} attaches {pattern}"),
                        );
                    }
                },
                "pypa/gh-action-pypi-publish" => {
                    push(
                        Signal::Publish {
                            ecosystem: Ecosystem::PyPI,
                            directory: None,
                            package:   None,
                        },
                        format!("{action} uploads Python distributions"),
                    )
                },
                "katyo/publish-crates" => {
                    push(
                        Signal::Publish {
                            ecosystem: Ecosystem::Cargo,
                            directory: None,
                            package:   None,
                        },
                        format!("{action} publishes the workspace crates"),
                    )
                },
                "JS-DevTools/npm-publish" => {
                    push(
                        Signal::Publish {
                            ecosystem: Ecosystem::Npm,
                            directory: input("package")
                                .map(|p| {
                                    p.trim_end_matches("package.json")
                                        .to_owned()
                                })
                                .filter(|p| {
                                    !p.trim_matches('/').is_empty() && p != "."
                                })
                                .and_then(|p| RepositoryPath::try_new(&p).ok()),
                            package:   None,
                        },
                        format!("{action} publishes an npm package"),
                    )
                },
                _ => {},
            }
        }
    }
    Ok(out)
}

/// A multi-line or comma-separated action input as trimmed entries.
fn lines(value: &str) -> Vec<String> {
    value
        .lines()
        .flat_map(|line| line.split(','))
        .map(str::trim)
        .filter(|entry| !entry.is_empty() && !entry.starts_with('#'))
        .take(64)
        .map(str::to_owned)
        .collect()
}
