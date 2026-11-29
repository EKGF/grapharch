//! Build the human view of collected Rust observations from a retained graph.
use {
    crate::publication::{
        collect::{Collector, GeneratedPage, MarkdownFile},
        dataset::{Dataset, Stage, identity},
        document::plain_text::PlainText,
        source_link::SourceLinks,
        term,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::Result,
    oxigraph::sparql::QuerySolution,
    oxrdf::{NamedNode, Term},
    percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode},
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    std::fmt::Write,
};

const PROCESSOR: &str = "urn:grapharch:quick-rust-source-page";
const PAGE_PATH: &str = "reference/rust-source.md";
const MAX_ENTRIES: usize = 512;
const MAX_BODY_BYTES: usize = 200 * 1024;

/// Publish an overview when the snapshot contains Rust observations.
pub(crate) async fn overview(
    dataset: &Dataset,
    view: &RevisionView,
    writer: &GraphWriter,
    project: &NamedNode,
    snapshot: &NamedNode,
) -> Result<bool> {
    let mut rows = dataset
        .select(format!(
            "SELECT ?name ?kind ?path ?line ?signature ?doc ?status ?commit \
             WHERE {{
                VALUES ?class {{ {module} {declaration} }}
                {observations}
             }} ORDER BY ?name ?path ?line ?kind ?item LIMIT {limit}",
            module = term("RustModule"),
            declaration = term("RustDeclaration"),
            observations = view.pattern(
                &format!(
                    "?item a ?class ; {name} ?name ; {kind} ?kind ; {file} \
                     ?file ; {line} ?line .
                     ?file {path} ?path .
                     OPTIONAL {{ ?file {commit} ?commit }}
                     OPTIONAL {{ ?item {signature} ?signature }}
                     OPTIONAL {{ ?item {doc} ?itemDoc }}
                     OPTIONAL {{ ?item {status} ?status }}
                     OPTIONAL {{ ?item {body} ?body . ?body {doc} ?fileDoc }}
                     BIND(COALESCE(?itemDoc, ?fileDoc) AS ?doc)",
                    name = term("rustQualifiedName"),
                    kind = term("rustKind"),
                    file = term("rustSourceFile"),
                    line = term("sourceLine"),
                    path = term("sourcePath"),
                    commit = term("rustSourceCommit"),
                    signature = term("rustSignature"),
                    doc = term("rustDocComment"),
                    status = term("rustModuleStatus"),
                    body = term("rustModuleBody"),
                ),
                0,
            ),
            limit = MAX_ENTRIES + 1,
        ))
        .await?;
    let Some(first) = rows.next().await? else {
        return Ok(false)
    };
    let links = SourceLinks::read(view, project).await?;
    let mut body = String::from(
        "Rust crate roots, modules, and public declarations observed in the \
         selected source. Names are lexical. Conditional compilation, macro \
         expansion, and public re-exports have not been resolved.\n\n",
    );
    let mut current = Some(first);
    let mut count = 0;
    while let Some(row) = current {
        let section = Observation::read(&row)?.section(links.as_ref())?;
        if count == MAX_ENTRIES || body.len() + section.len() > MAX_BODY_BYTES {
            body.push_str(
                "Additional observations are available in the retained \
                 graph.\n",
            );
            break;
        }
        body.push_str(&section);
        count += 1;
        current = rows.next().await?;
    }
    let project = project.as_str();
    let page = identity("quick-rust-source-page", &[project]);
    let revision = format!("rust-source-page-v1:{snapshot}");
    let markdown =
        MarkdownFile::generated(project, PROCESSOR, GeneratedPage {
            source: project,
            id: &page,
            path: PAGE_PATH,
            title: "Rust source",
            route: "reference/rust-source/",
            body,
            revision: revision.clone(),
        })?;
    let mut stream = writer
        .begin_stage(
            project,
            PROCESSOR,
            project,
            &revision,
            Stage::Document,
        )
        .await?;
    if let Err(error) = markdown.produce(&mut stream).await {
        stream.abort().await?;
        return Err(error);
    }
    stream.complete().await?;
    Ok(true)
}

fn literal(term: &Term) -> Option<&str> {
    match term {
        Term::Literal(value) => Some(value.value()),
        _ => None,
    }
}

struct Observation<'a> {
    name:      &'a str,
    kind:      &'a str,
    path:      &'a str,
    line:      &'a str,
    signature: Option<&'a str>,
    doc:       Option<&'a str>,
    status:    Option<&'a str>,
    commit:    Option<&'a str>,
}

impl<'a> Observation<'a> {
    fn read(row: &'a QuerySolution) -> Result<Self> {
        let required = |name| {
            row.get(name).and_then(literal).ok_or_else(|| {
                anyhow::anyhow!(
                    "collected Rust observation requires a literal {name}"
                )
            })
        };
        Ok(Self {
            name:      required("name")?,
            kind:      required("kind")?,
            path:      required("path")?,
            line:      required("line")?,
            signature: row.get("signature").and_then(literal),
            doc:       row.get("doc").and_then(literal),
            status:    row.get("status").and_then(literal),
            commit:    row.get("commit").and_then(literal),
        })
    }

    fn section(&self, links: Option<&SourceLinks>) -> Result<String> {
        let mut body = format!("## {}\n\n", code(self.name));
        let location = code(&format!("{}:{}", self.path, self.line));
        let kind = self.kind;
        if let Some((links, revision)) = links.zip(self.commit) &&
            links.matches_revision(revision)
        {
            let target = utf8_percent_encode(self.path, NON_ALPHANUMERIC);
            let href = links.href(
                "rust-source.md",
                &format!("{target}#L{}", self.line),
            )?;
            writeln!(body, "{kind} · [{location}](<{href}>)\n")?;
        } else {
            writeln!(body, "{kind} · {location}\n")?;
        }
        if let Some(signature) = self.signature {
            writeln!(body, "{}\n", code(&short(signature)))?;
        }
        if let Some(doc) = self.doc {
            let summary = summary(doc);
            if !summary.is_empty() {
                writeln!(body, "{}\n", PlainText::new(&summary).prose())?;
            }
        }
        if let Some(status) = self.status {
            writeln!(body, "{}\n", PlainText::new(status).prose())?;
        }
        Ok(body)
    }
}

fn summary(doc: &str) -> String {
    let mut text = String::new(); // bounded by the recorded doc comment.
    let mut paragraph = false;
    for event in Parser::new(doc) {
        match event {
            Event::Start(Tag::Paragraph) => paragraph = true,
            Event::End(TagEnd::Paragraph) if !text.is_empty() => break,
            Event::End(TagEnd::Paragraph) => paragraph = false,
            Event::Text(value) | Event::Code(value) if paragraph => {
                text.push_str(&value)
            },
            Event::SoftBreak | Event::HardBreak if paragraph => text.push(' '),
            _ => {},
        }
    }
    short(&text)
}

fn short(text: &str) -> String {
    text.char_indices().nth(500).map_or_else(
        || text.to_owned(),
        |(index, _)| format!("{}…", &text[..index]),
    )
}

fn code(text: &str) -> String {
    let delimiter = "`"
        .repeat(text.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1);
    format!(
        "{delimiter} {} {delimiter}",
        text.replace(['\r', '\n'], " ")
    )
}
