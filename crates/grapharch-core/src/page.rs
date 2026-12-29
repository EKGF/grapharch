//! Normalized page hints for one Markdown source, independent of rendering.
mod format;
mod rank;
use {
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    serde::Deserialize,
    std::path::{Component, Path},
};
pub use {format::PageFormat, rank::PageRank};

#[derive(Default, Deserialize)]
pub struct PageHints {
    pub permalink:   Option<String>,
    #[serde(default)]
    pub aliases:     Vec<String>,
    pub parent:      Option<String>,
    pub nav_order:   Option<u32>,
    #[serde(default)]
    pub nav_exclude: bool,
    #[serde(default)]
    pub noindex:     bool,
}

/// The place in the navigation of the page at `route` when its file states
/// none.
pub fn default_navigation_order(route: &str) -> u32 {
    if route.is_empty() { 0 } else { 999 }
}

/// Whether GraphArch makes the page `id`, which then has an identity derived
/// from what it is about. That of an authored page is derived from its file, or
/// is one that the page states.
pub fn is_generated(id: &NamedNode) -> bool {
    id.as_str()
        .strip_prefix("urn:grapharch:")
        .is_some_and(|rest| {
            rest.split_once(':')
                .is_some_and(|(kind, _)| kind != "fragment")
        })
}

/// The placement that a build makes for `page` on the website `target`.
pub fn website_placement(target: &NamedNode, page: &NamedNode) -> NamedNode {
    crate::dataset::identity("website-placement", &[
        target.as_str(),
        page.as_str(),
    ])
}

pub fn source_path(root: &Path, path: &Path) -> Result<String> {
    let relative = path.strip_prefix(root)?;
    ensure!(
        relative
            .components()
            .all(|p| matches!(p, Component::Normal(_))),
        "source escapes documentation root"
    );
    Ok(relative
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("source path must be UTF-8"))?
        .replace('\\', "/"))
}

pub fn route(source: &str, permalink: Option<&str>) -> Result<String> {
    let value = if let Some(permalink) = permalink {
        permalink.trim_matches('/').to_owned()
    } else {
        let stem = PageFormat::stem(source)
            .ok_or_else(|| anyhow::anyhow!("page must be Markdown"))?;
        match stem.rsplit_once('/') {
            Some((directory, "index" | "README")) => directory,
            None if matches!(stem, "index" | "README") => "",
            _ => stem,
        }
        .to_owned()
    };
    ensure!(
        value.is_empty() ||
            value.split('/').all(|part| {
                !part.is_empty() &&
                    part != "." &&
                    part != ".." &&
                    part.chars().all(|c| {
                        c.is_ascii_alphanumeric() ||
                            matches!(c, '-' | '_' | '.' | '~')
                    })
            }),
        "invalid publication route {value}"
    );
    Ok(if value.is_empty() {
        value
    } else {
        format!("{value}/")
    })
}

/// A heading's anchor: lower-case words joined by hyphens. The colon of a
/// compact IRI such as `ga:Project` separates its words too, so the anchor is
/// `ga-project`; a colon followed by a space, as in a title, is dropped.
pub fn slug(text: &str) -> String {
    let mut output = String::new();
    let lower = text.to_lowercase();
    let mut characters = lower.chars().peekable();
    while let Some(character) = characters.next() {
        let curie = character == ':' &&
            characters.peek().is_some_and(|next| next.is_alphanumeric());
        if character.is_alphanumeric() || character == '_' {
            output.push(character);
        } else if (character.is_whitespace() || character == '-' || curie) &&
            !output.ends_with('-')
        {
            output.push('-');
        }
    }
    let value = output.trim_matches('-');
    if value.is_empty() {
        "heading".into()
    } else {
        value.into()
    }
}

pub fn default_title(body: &str, path: &Path) -> String {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let mut heading = None;
    for event in Parser::new(body) {
        match event {
            Event::Start(Tag::Heading { .. }) => heading = Some(String::new()),
            Event::Text(text) | Event::Code(text) if heading.is_some() => {
                heading.as_mut().unwrap().push_str(&text);
            },
            Event::End(TagEnd::Heading(_)) => {
                if let Some(title) =
                    heading.take().filter(|title| !title.trim().is_empty())
                {
                    return title;
                }
            },
            _ => {},
        }
    }
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("Documentation");
    // A README or index page without a heading is named after its folder.
    let name = if stem.eq_ignore_ascii_case("readme") ||
        stem.eq_ignore_ascii_case("index")
    {
        path.parent()
            .and_then(|folder| folder.file_name())
            .and_then(|folder| folder.to_str())
            .unwrap_or(stem)
    } else {
        stem
    };
    humanised(name)
}

/// A file or folder name as words: separators become spaces and the first
/// letter is capitalised.
pub fn humanised(name: &str) -> String {
    let words = name.replace(['-', '_'], " ");
    let mut characters = words.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => words,
    }
}
