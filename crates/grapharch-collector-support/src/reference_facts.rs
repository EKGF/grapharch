//! Find every reference an authored Markdown source makes and record it as
//! RDF at collection time: Markdown links and images, HTML `href`, `src`,
//! `srcset` and `<object data>`, and `!include` lines in diagram fences.
//!
//! A relative reference to a file outside the collected pages is checked
//! against the repository: the Git index at the build commit, or the file
//! tree of a copy without Git. The renderer's classifier then knows whether
//! a repository-file link is real or broken without reading sources.
use {
    super::{
        reference_lines::{AuthoredText, can_fail},
        source::FileInput,
        tracked_files::TrackedFiles,
    },
    anyhow::Result,
    grapharch_core::{
        anchor,
        badge,
        content_blocks,
        dataset::identity,
        icon::Icon,
        measure,
        namespace::term,
        ontology,
        reference::ReferenceForm,
        temporal,
    },
    oxrdf::{Literal, Quad},
    pulldown_cmark::{CodeBlockKind, Event, LinkType, Parser, Tag, TagEnd},
    regex::Regex,
    std::{
        collections::BTreeSet,
        path::{Component, Path, PathBuf},
        sync::{LazyLock, OnceLock},
    },
};

/// An HTML attribute whose value refers to another resource.
static REFERENCE_ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(href|src|data|srcset)\s*=\s*["']([^"']*)["']"#)
        .expect("valid pattern")
});

/// Most references recorded per source.
const MAX_REFERENCES: usize = 4096;
/// Fence languages whose `!include` lines name other files.
const DIAGRAM_LANGUAGES: &[&str] =
    &["plantuml", "puml", "mermaid", "dot", "graphviz"];

/// Where in the source a reference was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ReferenceContext {
    Link,
    Image,
    Html,
    DiagramInclude,
    /// A link in a Markdown description held in RDF.
    Description,
}

impl ReferenceContext {
    fn term(self) -> &'static str {
        match self {
            Self::Link => "LinkContext",
            Self::Image => "ImageContext",
            Self::Html => "HtmlContext",
            Self::DiagramInclude => "DiagramIncludeContext",
            Self::Description => "DescriptionContext",
        }
    }
}

/// Every reference in `body`, in source order, deduplicated.
pub(crate) fn find(body: &str) -> Vec<(ReferenceContext, String)> {
    find_with_badges(body, &mut BTreeSet::new())
}

fn find_with_badges(
    body: &str,
    badge_destinations: &mut BTreeSet<String>,
) -> Vec<(ReferenceContext, String)> {
    let mut found = BTreeSet::new(); // bounded: MAX_REFERENCES.
    let mut ordered = Vec::new(); // bounded: MAX_REFERENCES.
    let mut push = |context: ReferenceContext, value: &str| {
        let value = value.trim();
        if !value.is_empty() &&
            ordered.len() < MAX_REFERENCES &&
            found.insert((context, value.to_owned()))
        {
            ordered.push((context, value.to_owned()));
        }
    };
    let mut diagram = false;
    let mut link = None;
    for event in Parser::new_ext(body, grapharch_core::markdown::options()) {
        match event {
            // An identifier between angle brackets, such as `<urn:x>`, is
            // shown as written; no one can follow it.
            Event::Start(Tag::Link {
                link_type: LinkType::Autolink,
                dest_url,
                ..
            }) if ReferenceForm::parse(&dest_url).is_identifier() => {},
            Event::Start(Tag::Link { dest_url, .. }) => {
                if anchor::label(&dest_url).is_none() &&
                    badge::label(&dest_url).is_none() &&
                    temporal::lexical(&dest_url).is_none() &&
                    !measure::semantic(&dest_url) &&
                    content_blocks::table_reference(&dest_url).is_none()
                {
                    push(ReferenceContext::Link, &dest_url);
                    link = Some(dest_url);
                }
            },
            Event::End(TagEnd::Link) => link = None,
            Event::Start(Tag::Image { dest_url, .. }) => {
                if Icon::parse_uri(&dest_url).is_ok_and(|icon| icon.is_some()) {
                    continue;
                }
                push(ReferenceContext::Image, &dest_url);
                if let Some(target) = &link &&
                    badge_destinations.len() < MAX_REFERENCES &&
                    url::Url::parse(&dest_url).is_ok_and(|url| {
                        grapharch_core::reference::is_badge(&url)
                    })
                {
                    badge_destinations.insert(target.trim().to_owned());
                }
            },
            Event::Html(html) | Event::InlineHtml(html) => {
                for capture in REFERENCE_ATTRIBUTE.captures_iter(&html) {
                    if capture[1].eq_ignore_ascii_case("srcset") {
                        for candidate in capture[2].split(',') {
                            if let Some(url) =
                                candidate.split_whitespace().next()
                            {
                                push(ReferenceContext::Html, url);
                            }
                        }
                    } else {
                        push(ReferenceContext::Html, &capture[2]);
                    }
                }
            },
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(language))) => {
                diagram = DIAGRAM_LANGUAGES.contains(
                    &language.split_whitespace().next().unwrap_or_default(),
                );
            },
            Event::End(TagEnd::CodeBlock) => diagram = false,
            Event::Text(text) if diagram => {
                for line in text.lines() {
                    let line = line.trim();
                    if let Some(rest) = line
                        .strip_prefix("!include ")
                        .or_else(|| line.strip_prefix("!includeurl "))
                        .or_else(|| line.strip_prefix("!include_once "))
                    {
                        push(ReferenceContext::DiagramInclude, rest);
                    }
                }
            },
            _ => {},
        }
    }
    ordered
}

/// Whether repository paths exist at the build's commit.
pub struct RepositoryFiles {
    /// Work-tree root and the paths Git tracks, when the root is a checkout.
    git:     Option<(PathBuf, gix::index::File)>,
    /// The same paths by name, once a reference reaches no file.
    tracked: OnceLock<TrackedFiles>,
}

impl RepositoryFiles {
    pub fn open(root: &Path) -> Self {
        let git = root
            .ancestors()
            .find(|directory| directory.join(".git").exists())
            .and_then(|directory| {
                let repo = gix::open(directory).ok()?;
                let index = repo.index_or_empty().ok()?;
                Some((directory.to_owned(), index.into_owned_or_cloned()))
            });
        Self { git, tracked: OnceLock::new() }
    }

    /// The directory references may not leave: the work tree, else `root`.
    fn boundary<'a>(&'a self, root: &'a Path) -> &'a Path {
        self.git
            .as_ref()
            .map_or(root, |(directory, _)| directory.as_path())
    }

    /// Whether `path`, an absolute normalized path, is part of the repository.
    pub(crate) fn exists(&self, path: &Path) -> bool {
        match &self.git {
            Some((root, index)) => {
                let Ok(relative) = path.strip_prefix(root) else {
                    return false
                };
                let relative = relative.to_string_lossy().replace('\\', "/");
                index.entry_by_path(relative.as_str().into()).is_some() ||
                    index
                        .prefixed_entries(
                            format!("{relative}/").as_str().into(),
                        )
                        .is_some_and(|entries| !entries.is_empty())
            },
            None => path.exists(),
        }
    }
}

impl RepositoryFiles {
    /// The only file of the repository that `value` can mean, which does not
    /// lead to one from where it is written.
    fn elsewhere(&self, value: &str) -> Option<&str> {
        let (_, index) = self.git.as_ref()?;
        let written: PathBuf = relative_path(value)?
            .components()
            .filter(|part| matches!(part, Component::Normal(_)))
            .collect();
        self.tracked
            .get_or_init(|| TrackedFiles::new(index))
            .elsewhere(&written)
    }
}

/// The path that `value` writes, when it is relative.
fn relative_path(value: &str) -> Option<PathBuf> {
    let ReferenceForm::Relative { path, .. } = ReferenceForm::parse(value)
    else {
        return None;
    };
    if path.is_empty() {
        return None;
    }
    let decoded = percent_encoding::percent_decode_str(&path)
        .decode_utf8()
        .ok()?;
    Some(PathBuf::from(decoded.as_ref()))
}

/// Resolve `value`, written in `source`, to an absolute path below `root`;
/// `None` for anything that is not a local relative path or leaves `root`.
fn local_path(root: &Path, source: &Path, value: &str) -> Option<PathBuf> {
    let written = relative_path(value)?;
    let mut resolved = source.parent()?.to_owned();
    for part in written.components() {
        match part {
            Component::Normal(part) => resolved.push(part),
            Component::ParentDir => {
                resolved.pop();
            },
            Component::CurDir => {},
            _ => return None,
        }
    }
    resolved.starts_with(root).then_some(resolved)
}

/// The `ga:Reference` records of one source: of `body`, the Markdown made from
/// `authored`, whose lines a link that a build can report gets.
pub async fn describe(
    input: &FileInput,
    root: &Path,
    relative: &str,
    (authored, body): (&str, &str),
    files: &RepositoryFiles,
    repository_readme: bool,
) -> Result<Vec<Quad>> {
    let mut quads = Vec::new(); // bounded: MAX_REFERENCES references.
    let mut badge_destinations = BTreeSet::new(); // bounded: MAX_REFERENCES.
    let authored = AuthoredText::new(authored);
    for (context, value) in find_with_badges(body, &mut badge_destinations) {
        let node = identity("reference", &[relative, &value]);
        quads.extend([
            input.quad(&node, "type", term("Reference")),
            input.quad(
                &node,
                "referenceSource",
                Literal::new_simple_literal(relative),
            ),
            input.quad(
                &node,
                "originalReference",
                Literal::new_simple_literal(&value),
            ),
            input.quad(
                &node,
                "referenceForm",
                term(ReferenceForm::parse(&value).term()),
            ),
            input.quad(&node, "referenceContext", term(context.term())),
        ]);
        if repository_readme &&
            context == ReferenceContext::Link &&
            let Some(url) =
                grapharch_core::repository::resources::listing(&value)
        {
            let listing = oxrdf::NamedNode::new(url.as_str())?;
            // A badge presents the listing as the project's own; a plain link
            // may name a dependency, so it only confirms a listing that a
            // manifest of this repository declares.
            if badge_destinations.contains(&value) {
                quads.extend([
                    input.quad(
                        &listing,
                        "type",
                        term("PackageRegistryListing"),
                    ),
                    input.quad(
                        &input.project,
                        "repositoryResource",
                        listing.clone(),
                    ),
                ]);
            }
            quads.push(input.quad(&node, "linkedRegistryListing", listing));
        }
        let mut found = None;
        if let Some(path) =
            local_path(files.boundary(root), input.path(), &value)
        {
            // A copy of GraphArch's own ontology is passed over.
            let exists =
                files.exists(&path) && !ontology::is_copy(&path).await?;
            found = Some(exists);
            quads.push(input.quad(
                &node,
                "repositoryFileExists",
                Literal::from(exists),
            ));
            if !exists &&
                let Some(path) = files.elsewhere(&value) &&
                !ontology::is_copy(&files.boundary(root).join(path)).await?
            {
                quads.push(input.quad(
                    &node,
                    "repositoryFileElsewhere",
                    Literal::new_simple_literal(path),
                ));
            }
        }
        if can_fail(&value, found) &&
            let Some(line) = authored.line(&value)
        {
            quads.push(input.quad(
                &node,
                "sourceLine",
                Literal::new_typed_literal(
                    line.to_string(),
                    oxrdf::vocab::xsd::POSITIVE_INTEGER,
                ),
            ));
        }
    }
    Ok(quads)
}

/// The `ga:Reference` records of the Markdown description of `subject` in
/// an RDF source; `ga:referenceSource` is the described subject's IRI.
pub fn describe_description(
    input: &FileInput,
    subject: &str,
    body: &str,
) -> Vec<Quad> {
    let mut quads = Vec::new(); // bounded: MAX_REFERENCES references.
    for (context, value) in find(body) {
        let context = if context == ReferenceContext::Link {
            ReferenceContext::Description
        } else {
            context
        };
        let node = identity("reference", &[subject, &value]);
        quads.extend([
            input.quad(&node, "type", term("Reference")),
            input.quad(
                &node,
                "referenceSource",
                Literal::new_simple_literal(subject),
            ),
            input.quad(
                &node,
                "originalReference",
                Literal::new_simple_literal(&value),
            ),
            input.quad(
                &node,
                "referenceForm",
                term(ReferenceForm::parse(&value).term()),
            ),
            input.quad(&node, "referenceContext", term(context.term())),
        ]);
    }
    quads
}

#[cfg(test)]
mod tests {
    use super::{ReferenceContext, find};

    #[test]
    fn every_reference_syntax_is_found() {
        let body = "[a](a.md) ![i](i.png) [r][ref]\n\n[ref]: https://x.example/\n\n\
            <p><a href=\"../b.json\">b</a><img src=\"c.svg\" srcset=\"c1.png 1x, c2.png 2x\">\
            <object data=\"d.svg\"></object></p>\n\n```plantuml\n@startuml\n!include common.puml\n\
            @enduml\n```\n";
        let found = find(body);
        let expected = [
            (ReferenceContext::Link, "a.md"),
            (ReferenceContext::Image, "i.png"),
            (ReferenceContext::Link, "https://x.example/"),
            (ReferenceContext::Html, "../b.json"),
            (ReferenceContext::Html, "c.svg"),
            (ReferenceContext::Html, "c1.png"),
            (ReferenceContext::Html, "c2.png"),
            (ReferenceContext::Html, "d.svg"),
            (ReferenceContext::DiagramInclude, "common.puml"),
        ];
        for (context, value) in expected {
            assert!(
                found.iter().any(|(c, v)| *c == context && v == value),
                "{context:?} {value} in {found:?}"
            );
        }
    }
}
