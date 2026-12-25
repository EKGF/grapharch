//! Classify authored decision records in the collected website and group their
//! existing pages without changing their routes, content or source identity.
use {
    super::MarkdownFile,
    anyhow::{Result, ensure},
    grapharch_core::{
        Collector,
        GeneratedPage,
        dataset::{Dataset, Stage, identity},
        namespace::{RDF_TYPE, term},
        plain_text::PlainText,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, NamedNode, Quad, Term},
    std::fmt::Write,
};

const PROCESSOR: &str = "urn:grapharch:adr-collector";
const INDEX_ROUTE: &str = "adrs/";
const MAX_RECORDS: usize = 1024;
pub(crate) use grapharch_core::{
    ADR_INDEX_CLASS as INDEX_CLASS,
    ADR_RECORD_CLASS as RECORD_CLASS,
};

struct Page {
    id:       NamedNode,
    title:    String,
    parented: bool,
}

fn folder(path: &str) -> bool {
    let mut previous = "";
    for part in path.split('/') {
        if matches!(
            part,
            "adr" | "adrs" | "architecture-decision-records"
        ) || (part == "decisions" &&
            matches!(previous, "architecture" | "doc" | "docs"))
        {
            return true;
        }
        previous = part;
    }
    false
}

fn numbered(stem: &str) -> bool {
    let end = stem.bytes().take_while(u8::is_ascii_digit).count();
    end > 0 &&
        (end == stem.len() || matches!(stem.as_bytes()[end], b'-' | b'_'))
}

pub fn recognizes(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let (directory, file) = path.rsplit_once('/').unwrap_or(("", &path));
    let Some(stem) = grapharch_core::page::PageFormat::stem(file) else {
        return false;
    };
    stem.strip_prefix("adr-")
        .or_else(|| stem.strip_prefix("adr_"))
        .is_some_and(numbered) ||
        (folder(directory) && numbered(stem))
}

pub async fn collect(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
) -> Result<()> {
    let snapshot = dataset.snapshot_collected_for(project).await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    let mut rows = dataset.select(format!(
        "SELECT DISTINCT ?page ?path ?route ?title ?parent ?parentTitle WHERE {{ {}
         OPTIONAL {{ {} }} OPTIONAL {{ {} }} }} ORDER BY ?path ?page",
        view.pattern(&format!("?page a {} ; {} ?path ; {} ?route ; <http://purl.org/dc/terms/title> ?title", term("Page"), term("sourcePath"), term("route")), 0),
        view.pattern(&format!("?page {} ?parent", term("parentTopic")), 1),
        view.pattern(&format!("?page {} ?parentTitle", term("parentTitle")), 2),
    )).await?;
    let mut records = Vec::new(); // bounded by MAX_RECORDS.
    let mut authored_index = None;
    let mut reserved_route = None;
    while let Some(row) = rows.next().await? {
        let (
            Term::NamedNode(id),
            Term::Literal(path),
            Term::Literal(route),
            Term::Literal(title),
        ) = (
            &row["page"],
            &row["path"],
            &row["route"],
            &row["title"],
        )
        else {
            anyhow::bail!("ADR collector encountered incomplete page metadata");
        };
        let path = path.value();
        let route = route.value();
        if route == INDEX_ROUTE {
            reserved_route = Some(path.to_owned());
            let lower = path.to_ascii_lowercase();
            if lower.rsplit_once('/').is_some_and(|(dir, file)| {
                folder(dir) &&
                    matches!(
                        grapharch_core::page::PageFormat::stem(file),
                        Some("readme" | "index")
                    )
            }) {
                authored_index = Some(id.clone());
            }
        }
        if recognizes(path) {
            ensure!(
                records.len() < MAX_RECORDS,
                "ADR collector exceeds {MAX_RECORDS} records"
            );
            records.push(Page {
                id:       id.clone(),
                title:    title.value().into(),
                parented: row.get("parent").is_some() ||
                    row.get("parentTitle").is_some(),
            });
        }
    }
    let mut stream = writer
        .begin_stage(
            project,
            PROCESSOR,
            project,
            snapshot.as_str(),
            Stage::Document,
        )
        .await?;
    let result: Result<()> = async {
        if records.is_empty() {
            return Ok(());
        }
        let index = match authored_index {
            Some(index) => index,
            None => {
                ensure!(
                    reserved_route.is_none(),
                    "ADR index route {INDEX_ROUTE} conflicts with {}",
                    reserved_route.as_deref().unwrap_or_default()
                );
                let index = identity("adr-index", &[project]);
                let mut body = String::from(
                    "Architecture decision records for this repository.\n\n",
                );
                for record in &records {
                    writeln!(
                        body,
                        "- [{}]({})",
                        PlainText::new(&record.title).cell(),
                        record.id.as_str()
                    )?;
                }
                MarkdownFile::generated(project, PROCESSOR, GeneratedPage {
                    source: index.as_str(),
                    id: &index,
                    path: "adrs/index.md",
                    title: "ADRs",
                    route: INDEX_ROUTE,
                    body,
                    revision: snapshot.as_str().into(),
                })?
                .produce(&mut stream)
                .await?;
                index
            },
        };
        stream
            .write(Quad::new(
                index.clone(),
                NamedNode::new_unchecked(RDF_TYPE),
                term(INDEX_CLASS),
                GraphName::DefaultGraph,
            ))
            .await?;
        for record in records {
            stream
                .write(Quad::new(
                    record.id.clone(),
                    NamedNode::new_unchecked(RDF_TYPE),
                    term(RECORD_CLASS),
                    GraphName::DefaultGraph,
                ))
                .await?;
            if !record.parented {
                stream
                    .write(Quad::new(
                        record.id,
                        term("parentTopic"),
                        index.clone(),
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
        }
        Ok(())
    }
    .await;
    if let Err(error) = result {
        stream.abort().await?;
        return Err(error);
    }
    stream.complete().await
}
