//! Keep source navigation valid when a file repeats already-documented
//! subjects: its page lists the files that document them.
use {
    anyhow::Result,
    grapharch_collectors_markdown::MarkdownFile,
    grapharch_core::{
        Collector,
        GeneratedPage,
        dataset::identity,
        writer::ContributionStream,
    },
    grapharch_documentors_things::FileList,
    oxrdf::NamedNode,
    std::collections::BTreeSet,
};

pub(super) async fn produce(
    stream: &mut ContributionStream,
    project: &NamedNode,
    path: &str,
    (title, route): (&str, &str),
    owners: &BTreeSet<String>,
    things: Option<&FileList>,
) -> Result<()> {
    let id = identity("quick-rdf-alias", &[project.as_str(), path]);
    let mut body = format!(
        "# {title}\n\nThe resources in this source are documented in:\n\n"
    );
    for owner in owners {
        body.push_str(&format!("- [{owner}](/{owner})\n"));
    }
    if let Some(things) = things {
        body.push_str("\n## Things in this source\n\n");
        body.extend(things.parts.iter().map(String::as_str));
    }
    MarkdownFile::generated(
        project.as_str(),
        "urn:grapharch:quick-rdf-alias",
        GeneratedPage {
            source: path,
            id: &id,
            path,
            title,
            route,
            body,
            revision: "quick-alias-v3".into(),
        },
    )?
    .produce(stream)
    .await?;
    Ok(())
}
