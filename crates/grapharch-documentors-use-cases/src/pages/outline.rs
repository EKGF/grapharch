//! The chapter page: a table of every use case, beneath the one it is part
//! of.
use {
    super::{
        facts::Facts,
        quality::says,
        routes::ROOT,
        site::{Site, link},
        tables::rows,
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
    let mut body = format!(
        "{}, each use case beneath the one it is part of.\n\n",
        counts(model.cases.len(), model.stories.len())
    );
    // A column that is empty for every use case says nothing.
    let stories = model.cases.values().any(|case| !case.stories.is_empty());
    if !model.cases.is_empty() {
        body.push_str(&Boundary::Outline.markdown()?);
        body.push_str(
            if stories {
                "| Use case | Stereotype | Description | Stories |\n| --- | \
                 --- | --- | ---: |\n"
            } else {
                "| Use case | Stereotype | Description |\n| --- | --- | --- |\n"
            },
        );
        let mut pending: Vec<(usize, &NamedNode)> =
            model.roots.iter().rev().map(|iri| (0, iri)).collect(); // bounded: the use cases.
        while let Some((depth, iri)) = pending.pop() {
            let Some(case) = model.cases.get(iri) else {
                continue
            };
            write!(
                body,
                "| {}{} | {} | {} |",
                OUTLINE_LEVEL.to_string().repeat(depth),
                link(&case.object.title, ROOT, &case.object.route),
                case.object.badge.as_deref().map(cell).unwrap_or_default(),
                brief(site.facts, iri, LONGEST)
            )?;
            match case.stories.len() {
                _ if !stories => {},
                0 => body.push_str(" |"),
                count => write!(body, " {count} |")?,
            }
            body.push('\n');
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

/// How many use cases there are, and how many stories if any.
pub(super) fn counts(cases: usize, stories: usize) -> String {
    let mut counts = counted(cases, "use case", "use cases");
    if stories > 0 {
        counts.push_str(" and ");
        counts.push_str(&counted(stories, "story", "stories"));
    }
    counts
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
    use super::counts;

    #[test]
    fn one_is_singular_and_no_stories_are_not_counted() {
        assert_eq!(counts(1, 1), "1 use case and 1 story");
        assert_eq!(counts(2, 3), "2 use cases and 3 stories");
        assert_eq!(counts(2, 0), "2 use cases");
    }
}
