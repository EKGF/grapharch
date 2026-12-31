use {
    super::{
        plugins::Plugin,
        warning::ImportWarning,
        yaml_tags::PythonReference,
    },
    anyhow::Result,
    grapharch_core::source_discovery::exclusions::SourceExclusions,
    grapharch_yaml::Value,
    std::path::{Component, Path},
};
#[derive(Default)]
pub(super) struct Hints {
    pub roots:            Vec<String>,
    pub dictionaries:     Vec<String>,
    /// Globs of `exclude_docs` and the `exclude` plugin, published as
    /// `ga:excludeSourcePattern`.
    pub exclude_patterns: Vec<String>,
    pub plantuml:         Option<super::plantuml_hint::PlantUmlHint>,
}

impl Hints {
    /// Most patterns of a configuration; a project has room for 64
    /// exclusions, and hints and dictionaries need some of them.
    const MAX_PATTERNS: usize = 48;

    /// Leave out the files that `glob` matches in the documentation
    /// directory, as `setting` asks.
    pub(super) fn exclude(
        &mut self,
        setting: &str,
        glob: &str,
        warnings: &mut Vec<ImportWarning>,
    ) {
        if self.exclude_patterns.iter().any(|known| known == glob) {
            return;
        }
        if self.exclude_patterns.len() < Self::MAX_PATTERNS &&
            SourceExclusions::of_pattern(Path::new(""), glob).is_ok()
        {
            self.exclude_patterns.push(glob.to_owned());
        } else {
            warnings.push(ImportWarning::not_used(format!(
                "{setting}: GraphArch cannot use the pattern {glob}, so the \
                 files that it names are still shown; it reads at most {} \
                 relative patterns",
                Self::MAX_PATTERNS
            )));
        }
    }
}

/// The lists of `mkdocs.yml` that name Python packages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum List {
    Extensions,
    Plugins,
}

impl List {
    const fn key(self) -> &'static str {
        match self {
            Self::Extensions => "markdown_extensions",
            Self::Plugins => "plugins",
        }
    }

    /// The names in the list `value`, each with its options. An entry of
    /// another form is reported and has no effect.
    pub(super) fn entries<'v>(
        self,
        value: Option<&'v Value>,
        warnings: &mut Vec<ImportWarning>,
    ) -> Vec<(&'v str, Option<&'v Value>)> {
        let mut entries = Vec::new(); // bounded: validated YAML node budget.
        let mut unreadable = 0;
        match value {
            None | Some(Value::Null) => {},
            Some(Value::Sequence(values)) => {
                for item in values {
                    let options = item
                        .as_mapping()
                        .filter(|map| map.len() == 1)
                        .and_then(|map| map.iter().next());
                    match (item.as_str(), options) {
                        (Some(name), _) => entries.push((name, None)),
                        (None, Some((name, options))) => {
                            match name.as_str() {
                                Some(name) => {
                                    entries.push((name, Some(options)))
                                },
                                None => unreadable += 1,
                            }
                        },
                        (None, None) => unreadable += 1,
                    }
                }
            },
            Some(Value::Mapping(map)) => {
                for (name, options) in map {
                    match name.as_str() {
                        Some(name) => entries.push((name, Some(options))),
                        None => unreadable += 1,
                    }
                }
            },
            Some(_) => unreadable += 1,
        }
        if unreadable > 0 {
            warnings.push(ImportWarning::not_used(format!(
                "{}: {unreadable} of its entries are neither a name nor a \
                 name with options",
                self.key()
            )));
        }
        entries
    }

    /// Read the list `value` into hints. Nothing in it can fail the import.
    pub(super) fn read(
        self,
        value: Option<&Value>,
        warnings: &mut Vec<ImportWarning>,
        hints: &mut Hints,
    ) {
        for (name, options) in self.entries(value, warnings) {
            let options = options.filter(|options| !options.is_null());
            match self {
                Self::Extensions => {
                    Extension(name).apply(options, warnings, hints)
                },
                Self::Plugins => {
                    match Plugin::named(name) {
                        Some(plugin) => {
                            if let Err(error) =
                                plugin.apply(name, options, hints, warnings)
                            {
                                warnings.push(ImportWarning::not_used(
                                    format!("{error:#}"),
                                ));
                            }
                        },
                        None => {
                            warnings.push(ImportWarning::not_executed(format!(
                                "{name}: unknown plugin; no Python plugin is \
                                 executed"
                            )))
                        },
                    }
                },
            }
        }
    }
}

/// How far GraphArch shows what an extension adds to Markdown.
enum Support {
    Shown,
    /// What stays as written.
    Partly(&'static str),
    /// Shown because GraphArch reads Markdown that way.
    Native(&'static str),
    NotExecuted(&'static str),
    Unknown,
}

/// A Markdown extension by the name that the configuration uses.
#[derive(Clone, Copy, Debug)]
pub(super) struct Extension<'a>(pub(super) &'a str);

impl<'a> Extension<'a> {
    /// The name without the package of the extensions that Python-Markdown
    /// itself has, which can be left out.
    fn name(self) -> &'a str {
        self.0
            .strip_prefix("markdown.extensions.")
            .unwrap_or(self.0)
    }

    /// Whether the extension asks for typographic symbols.
    pub(super) fn is_typographic(self) -> bool {
        matches!(
            self.name(),
            "pymdownx.smartsymbols" | "mdx_emdash" | "smarty"
        )
    }

    // An extension that a renderer learns to show moves to `Shown`.
    fn support(self) -> Support {
        match self.name() {
            "admonition" |
            "codehilite" |
            "fenced_code" |
            "footnotes" |
            "md_in_html" |
            "mdx_emdash" |
            "meta" |
            "pymdownx.details" |
            "pymdownx.highlight" |
            "pymdownx.smartsymbols" |
            "pymdownx.snippets" |
            "pymdownx.superfences" |
            "pymdownx.tabbed" |
            "pymdownx.tasklist" |
            "smarty" |
            "tables" |
            "toc" => Support::Shown,
            "abbr" => {
                Support::Partly(
                    "a definition in a page, such as *[HTML]: Hypertext; the \
                     files of pymdownx.snippets.auto_append do work",
                )
            },
            "attr_list" => {
                Support::Partly(
                    "an attribute list, such as { .button }, that is not \
                     about an icon, a colour scheme or a figure",
                )
            },
            "def_list" => Support::Partly("a definition list"),
            "extra" | "pymdownx.extra" => {
                Support::Partly(
                    "a definition list, an abbreviation and most attribute \
                     lists",
                )
            },
            "pymdownx.caret" => {
                Support::Partly("^^inserted^^ and ^superscript^ text")
            },
            "pymdownx.critic" => Support::Partly("CriticMarkup"),
            "pymdownx.emoji" => {
                Support::Partly(
                    "an emoji such as :smile:; icons such as :material-eye: \
                     do work",
                )
            },
            "pymdownx.magiclink" => {
                Support::Partly(
                    "a web address without angle brackets, which is no link",
                )
            },
            "pymdownx.mark" => Support::Partly("==marked== text"),
            "pymdownx.tilde" => {
                Support::Partly("~subscript~ text; ~~deleted~~ text does work")
            },
            "sane_lists" | "pymdownx.betterem" => {
                Support::Native(
                    "GraphArch reads lists and emphasis by the rules of \
                     CommonMark",
                )
            },
            "mkdocs_graphviz" => {
                Support::NotExecuted(
                    "graphviz/dot fences are kept as highlighted source; no \
                     Graphviz executable or browser script is run",
                )
            },
            _ => Support::Unknown,
        }
    }

    fn apply(
        self,
        options: Option<&Value>,
        warnings: &mut Vec<ImportWarning>,
        hints: &mut Hints,
    ) {
        let written = self.0;
        match self.support() {
            Support::Shown => {},
            Support::Partly(left) => {
                warnings.push(ImportWarning::not_shown(format!(
                    "{written}: GraphArch does not show this yet: {left}"
                )))
            },
            Support::Native(reason) => {
                warnings.push(ImportWarning::native(format!(
                    "{written}: {reason}"
                )));
                return;
            },
            Support::NotExecuted(reason) => {
                warnings.push(ImportWarning::not_executed(format!(
                    "{written}: {reason}"
                )));
                return;
            },
            Support::Unknown => {
                warnings.push(ImportWarning::not_shown(format!(
                    "{written}: GraphArch does not show what this extension \
                     adds, and runs no Python; pages have it as written"
                )));
                return;
            },
        }
        if self.name() == "pymdownx.snippets" &&
            !hints.roots.iter().any(|path| path == ".")
        {
            hints.roots.push(".".into());
        }
        let Some(options) = options else {
            return;
        };
        let Some(options) = options.as_mapping() else {
            warnings.push(ImportWarning::not_used(format!(
                "{written}: its options are not a mapping"
            )));
            return;
        };
        let mut unused = Vec::new(); // bounded: validated YAML node budget.
        for (key, value) in options {
            let Some(key) = key.as_str() else {
                unused.push("an option without a name");
                continue;
            };
            // An unknown YAML tag was already reported and dropped.
            if value.is_null() {
                continue;
            }
            match self.option(key, value, warnings, hints) {
                Ok(true) => {},
                Ok(false) => unused.push(key),
                Err(error) => {
                    warnings.push(ImportWarning::not_used(format!(
                        "{written}.{key}: {error:#}"
                    )))
                },
            }
        }
        if !unused.is_empty() {
            warnings.push(ImportWarning::not_used(format!(
                "{written}: GraphArch does not use {}",
                unused.join(", ")
            )));
        }
    }

    /// Read one option; `false` when GraphArch has no use for it.
    fn option(
        self,
        key: &str,
        value: &Value,
        warnings: &mut Vec<ImportWarning>,
        hints: &mut Hints,
    ) -> Result<bool> {
        Ok(match (self.name(), key) {
            ("pymdownx.snippets", "base_path") => {
                let paths = SnippetPaths::read(value)?;
                paths.warn(self.0, key, warnings);
                if !paths.usable.is_empty() {
                    hints.roots = paths.usable;
                }
                true
            },
            ("pymdownx.snippets", "auto_append") => {
                let paths = SnippetPaths::read(value)?;
                paths.warn(self.0, key, warnings);
                hints.dictionaries = paths.usable;
                true
            },
            ("pymdownx.emoji", "emoji_generator") => {
                PythonReference::EmojiToSvg.is(value)
            },
            ("pymdownx.emoji", "emoji_index") => {
                PythonReference::EmojiTwemoji.is(value)
            },
            ("pymdownx.emoji", "options") => {
                warnings.push(ImportWarning::substituted(
                    "pymdownx.emoji.options: custom icon sets are not \
                     imported; GraphArch renders its built-in icons",
                ));
                true
            },
            ("pymdownx.superfences", "custom_fences") => custom_fences(value)?,
            ("pymdownx.tabbed", "slugify") => slugify(value),
            ("pymdownx.tabbed", "separator") => {
                value.as_str().is_some_and(|s| s.chars().count() == 1)
            },
            ("toc", "permalink") => value.is_bool() || value.is_string(),
            ("pymdownx.snippets", "check_paths") |
            ("pymdownx.tabbed", "alternate_style") |
            ("pymdownx.tasklist", "custom_checkbox") => {
                value == &Value::Bool(true)
            },
            ("codehilite", "css_class") => value.as_str() == Some("highlight"),
            _ => false,
        })
    }
}

/// Material's Mermaid integration: a `mermaid` fence kept verbatim, which
/// GraphArch renders natively.
fn custom_fences(value: &Value) -> Result<bool> {
    let fences = value
        .as_sequence()
        .ok_or_else(|| anyhow::anyhow!("custom_fences must be a list"))?;
    Ok(fences.iter().all(|fence| {
        fence.get("name").and_then(Value::as_str) == Some("mermaid") &&
            fence.get("class").and_then(Value::as_str) == Some("mermaid") &&
            fence
                .get("format")
                .is_some_and(|f| PythonReference::FenceCodeFormat.is(f))
    }))
}

/// `pymdownx.slugs.slugify` with data-only keyword options. GraphArch derives
/// tab anchors with its own lower-case slugs.
fn slugify(value: &Value) -> bool {
    let Some(kwds) = value.get("kwds").and_then(Value::as_mapping) else {
        return false;
    };
    kwds.iter().all(|(key, value)| {
        matches!(
            (key.as_str(), value),
            (Some("case"), Value::String(_)) |
                (Some("percent_encode" | "normalize"), _)
        )
    })
}

/// Paths of `pymdownx.snippets`, which stay in the project.
struct SnippetPaths {
    // bounded: SnippetPaths::MAX.
    usable:  Vec<String>,
    // bounded: validated YAML node budget.
    refused: Vec<String>,
}

impl SnippetPaths {
    const MAX: usize = 8;

    fn read(value: &Value) -> Result<Self> {
        let values = match value {
            Value::Sequence(values) => values.as_slice(),
            // One path needs no list.
            Value::String(_) => std::slice::from_ref(value),
            _ => anyhow::bail!("snippet paths must be a list"),
        };
        let mut paths = Self { usable: Vec::new(), refused: Vec::new() };
        for value in values {
            match value.as_str() {
                Some(path)
                    if paths.usable.len() < Self::MAX && Self::stays(path) =>
                {
                    paths.usable.push(path.to_owned())
                },
                Some(path) => paths.refused.push(format!("{path:?}")),
                None => paths.refused.push("an entry without text".into()),
            }
        }
        Ok(paths)
    }

    fn stays(path: &str) -> bool {
        !path.is_empty() &&
            path.len() <= 2048 &&
            Path::new(path).components().all(|part| {
                matches!(part, Component::Normal(_) | Component::CurDir)
            })
    }

    fn warn(
        &self,
        extension: &str,
        key: &str,
        warnings: &mut Vec<ImportWarning>,
    ) {
        if !self.refused.is_empty() {
            warnings.push(ImportWarning::not_used(format!(
                "{extension}.{key}: GraphArch does not use {}; it reads at \
                 most {} paths, all within the project",
                self.refused.join(", "),
                Self::MAX
            )));
        }
    }
}
