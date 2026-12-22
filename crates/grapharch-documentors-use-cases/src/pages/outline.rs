//! The chapter page: a table of every use case, beneath the one it is part
//! of.
use {
    super::{
        body::rows,
        facts::Facts,
        quality::says,
        routes::ROOT,
        site::{Site, link},
        text::{cell, paragraph, shortened},
    },
    anyhow::Result,
    grapharch_core::content_blocks::{Boundary, OUTLINE_LEVEL},
    oxrdf::NamedNode,
    std::fmt::Write,
};

/// Characters of a description, about two lines of its column.
const LONGEST: usize = 130;

pub(super) fn index(site: &Site<'_>) -> Result<String> {
    let model = site.model;
    let mut body = introduction(model.cases.len(), model.stories.len());
    if !model.cases.is_empty() {
        body.push_str(&Boundary::Outline.markdown()?);
        body.push_str(
            "| Use case | Stereotype | Description | Stories |\n| --- | --- | \
             --- | ---: |\n",
        );
        let mut pending: Vec<(usize, &NamedNode)> =
            model.roots.iter().rev().map(|iri| (0, iri)).collect(); // bounded: the use cases.
        while let Some((depth, iri)) = pending.pop() {
            let Some(case) = model.cases.get(iri) else {
                continue
            };
            writeln!(
                body,
                "| {}{} | {} | {} | {} |",
                OUTLINE_LEVEL.to_string().repeat(depth),
                link(&case.title, ROOT, &case.route),
                case.stereotype.as_deref().map(cell).unwrap_or_default(),
                brief(site.facts, iri, LONGEST),
                match case.stories.len() {
                    0 => String::new(),
                    stories => stories.to_string(),
                }
            )?;
            pending
                .extend(case.children.iter().rev().map(|iri| (depth + 1, iri)));
        }
        body.push_str(&Boundary::End.markdown()?);
    }
    if !model.unclaimed.is_empty() {
        body.push_str("\n## Stories without a use case\n\n");
        rows(&mut body, &model.unclaimed, |body, story| {
            writeln!(body, "- {}", cell(&site.facts.title(story)))?;
            Ok(())
        })?;
    }
    Ok(body)
}

fn introduction(cases: usize, stories: usize) -> String {
    format!(
        "{} and {}, each use case beneath the one it is part of.\n\n",
        counted(cases, "use case", "use cases"),
        counted(stories, "story", "stories")
    )
}

/// One short paragraph that says what the use case is: its first text that
/// says something, in at most `longest` characters.
pub(super) fn brief(facts: &Facts, iri: &NamedNode, longest: usize) -> String {
    [facts.description(iri), facts.subtitle(iri)]
        .into_iter()
        .flatten()
        .map(str::to_owned)
        .chain(facts.markdown(iri).and_then(paragraph))
        .find(|text| says(text))
        .map_or_else(
            || "*Not described yet.*".to_owned(),
            |text| shortened(&text, longest),
        )
}

pub(super) fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::introduction;

    #[test]
    fn one_use_case_and_one_story_are_singular() {
        assert!(introduction(1, 1).starts_with("1 use case and 1 story, "));
        assert!(introduction(2, 0).starts_with("2 use cases and 0 stories, "));
    }
}
