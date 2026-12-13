//! Keep source navigation valid when a file repeats already-documented
//! subjects: its page lists the files that document them.
use {
    crate::publication::{
        collectors::markdown::MarkdownFile,
        core::{
            Collector,
            GeneratedPage,
            dataset::identity,
            writer::ContributionStream,
        },
    },
    anyhow::Result,
    oxrdf::NamedNode,
    std::collections::BTreeSet,
};

pub(super) async fn produce(
    stream: &mut ContributionStream,
    project: &NamedNode,
    path: &str,
    (title, route): (&str, &str),
    owners: &BTreeSet<String>,
) -> Result<()> {
    let id = identity("quick-rdf-alias", &[project.as_str(), path]);
    let mut body = format!(
        "# {title}\n\nThe resources in this source are documented in:\n\n"
    );
    for owner in owners {
        body.push_str(&format!("- [{owner}](/{owner})\n"));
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
            revision: "quick-alias-v2".into(),
        },
    )?
    .produce(stream)
    .await?;
    Ok(())
}
