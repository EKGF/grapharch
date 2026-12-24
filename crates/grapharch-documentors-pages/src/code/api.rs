//! API pages read only retained observations, never source files.
mod mounts;
use {
    super::{CodeSection, Index, Node, render::code, segment},
    anyhow::Result,
    grapharch_core::{
        namespace::term,
        plain_text::PlainText,
        view::RevisionView,
    },
    oxigraph::sparql::QuerySolution,
    oxrdf::Term,
    std::fmt::Write,
};
fn value<'a>(row: &'a QuerySolution, name: &str) -> Result<&'a str> {
    match row.get(name) {
        Some(Term::Literal(v)) => Ok(v.value()),
        _ => anyhow::bail!("API observation requires literal {name}"),
    }
}
fn inert(value: &str) -> String {
    // Indented code keeps source evidence inert even if it contains templates
    // or fences.
    value.lines().map(|line| format!("    {line}\n")).collect()
}
/// What the source of one API left unresolved.
struct Unresolved {
    details:   String, // bounded: the findings one source may have.
    omissions: usize,
}

impl Unresolved {
    async fn read(view: &RevisionView, api: &oxrdf::NamedNode) -> Result<Self> {
        let pattern = view.pattern(
            &format!("{api} {} ?message", term("apiDiagnostic")),
            0,
        );
        let omitted = view.pattern(
            &format!("{api} {} ?message", term("apiOmission")),
            1,
        );
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?message ?omitted WHERE {{ {pattern} \
                 BIND(EXISTS {{ {omitted} }} AS ?omitted) }} ORDER BY \
                 DESC(?omitted) ?message LIMIT 4096"
            ))
            .await?;
        let mut unresolved = Self { details: String::new(), omissions: 0 };
        while let Some(row) = rows.next().await? {
            if unresolved.details.is_empty() {
                unresolved.details.push_str("## Unresolved detail\n\n");
            }
            if value(&row, "omitted")? == "true" {
                unresolved.omissions += 1;
            }
            // Each is a code block of its own, which a comment separates.
            writeln!(
                unresolved.details,
                "{}\n<!-- -->\n",
                inert(value(&row, "message")?)
            )?;
        }
        Ok(unresolved)
    }

    /// Says before anything else that the reference is not complete.
    fn warning(&self) -> String {
        match self.omissions {
            0 => String::new(),
            count => {
                format!(
                    "**This API reference is incomplete.** {count} {} of its \
                     source could not be resolved, so operations are missing \
                     here. They are listed under Unresolved detail.\n\n",
                    if count == 1 { "part" } else { "parts" }
                )
            },
        }
    }
}

pub(super) async fn read(view: &RevisionView, index: &mut Index) -> Result<()> {
    let pattern = view.pattern(
        &format!(
            "?api a {} ; {} ?key ; {} ?title ; {} ?framework ; {} ?source ; \
             {} ?contract .",
            term("Api"),
            term("apiKey"),
            term("apiTitle"),
            term("apiFramework"),
            term("sourcePath"),
            term("apiContract")
        ),
        0,
    );
    let mut apis = view
        .dataset()
        .select(format!(
            "SELECT ?api ?key ?title ?framework ?source ?contract WHERE {{ \
             {pattern} }} ORDER BY ?source ?key LIMIT {}",
            super::MAX_PAGES + 1
        ))
        .await?;
    let mut found = false;
    let mut overview = String::new();
    while let Some(row) = apis.next().await? {
        let Some(Term::NamedNode(id)) = row.get("api") else {
            anyhow::bail!("API requires an IRI")
        };
        let source = value(&row, "source")?;
        let key = value(&row, "key")?;
        let route = format!("code/api/{}/{}/", segment(source)?, segment(key)?);
        let framework = value(&row, "framework")?;
        let title = value(&row, "title")?;
        let mut listing = format!(
            "Observed in {} ({framework}). These are static declarations, not \
             a guarantee of deployed behaviour.\n\n",
            code(source)
        );
        let unresolved = Unresolved::read(view, id).await?;
        listing.push_str(&unresolved.warning());
        let details = value(&row, "contract")?;
        if !details.trim().is_empty() {
            writeln!(listing, "## API contract\n\n{}", inert(details))?;
        }
        listing.push_str(&unresolved.details);
        let pattern = view.pattern(
            &format!(
                "{id} {} ?operation . ?operation {} ?method ; {} ?path ; {} \
                 ?summary ; {} ?detail ; {} ?handler . OPTIONAL {{ ?operation \
                 {} ?observedLine }} BIND(COALESCE(?observedLine, 0) AS ?line)",
                term("apiOperation"),
                term("httpMethod"),
                term("httpPath"),
                term("apiSummary"),
                term("apiContract"),
                term("apiHandler"),
                term("sourceLine")
            ),
            0,
        );
        let mut operations = view
            .dataset()
            .select(format!(
                "SELECT ?operation ?method ?path ?summary ?detail ?handler \
                 ?line WHERE {{ {pattern} }} ORDER BY ?path ?method LIMIT 4097"
            ))
            .await?;
        let partial = if unresolved.omissions > 0 {
            ", incomplete reference"
        } else {
            ""
        };
        while let Some(op) = operations.next().await? {
            let method = value(&op, "method")?;
            let path = value(&op, "path")?;
            let op_route = format!(
                "{route}{}/{}/",
                segment(&method.to_ascii_lowercase())?,
                segment(path)?
            );
            let name = format!("{method} {path}");
            writeln!(
                overview,
                "- [{}](<../../{op_route}>) — {} ({framework}{partial})",
                PlainText::new(&name).prose(),
                PlainText::new(title).prose()
            )?;
            let mut body = format!(
                "{}\n\n",
                PlainText::new(value(&op, "summary")?).prose()
            );
            let handler = value(&op, "handler")?;
            if !handler.is_empty() {
                let line = value(&op, "line")?;
                let location = if line == "0" {
                    source.to_owned()
                } else {
                    format!("{source}:{line}")
                };
                let matches: Vec<_> = index
                    .nodes
                    .values()
                    .filter(|node| {
                        node.source == location &&
                            node.name.rsplit("::").next().is_some_and(|n| {
                                n.rsplit('.').next() == Some(handler)
                            })
                    })
                    .collect(); // bounded: MAX_PAGES.
                if matches.len() == 1 {
                    let prefix = "../".repeat(op_route.matches('/').count());
                    writeln!(
                        body,
                        "Handler [{}](<{prefix}{}>) at {}\n",
                        code(handler),
                        matches[0].route,
                        code(&location)
                    )?;
                } else {
                    writeln!(
                        body,
                        "Handler {} at {}\n",
                        code(handler),
                        code(&location)
                    )?;
                }
            }
            writeln!(
                body,
                "## Observed contract\n\n{}",
                inert(value(&op, "detail")?)
            )?;
            let Some(Term::NamedNode(operation)) = op.get("operation") else {
                anyhow::bail!("API operation requires IRI")
            };
            index.insert(Node {
                observation: Some(operation.clone()),
                route: op_route,
                name,
                kind: "operation".into(),
                parent: Some(route.clone()),
                section: CodeSection::Api,
                listing: body,
                ..Node::default()
            })?;
        }
        index.insert(Node {
            observation: Some(id.clone()),
            route,
            name: title.into(),
            kind: "API".into(),
            parent: Some("code/api/".into()),
            section: CodeSection::Api,
            listing,
            ..Node::default()
        })?;
        found = true;
        anyhow::ensure!(
            overview.len() <= 200 * 1024,
            "API overview exceeds 200 KiB"
        );
    }
    mounts::apply(view, index, &mut overview).await?;
    if found {
        index.insert(Node {
            route: "code/api/".into(),
            name: "API".into(),
            kind: "API index".into(),
            index: true,
            section: CodeSection::Api,
            listing: overview,
            ..Node::default()
        })?;
    }
    Ok(())
}

impl Index {
    fn issue(
        &mut self,
        route: &str,
        issue: grapharch_core::diagnostics::Diagnostic,
    ) -> Result<()> {
        self.bytes += issue.message.len() +
            issue.code.len() +
            issue.reference.len() +
            issue
                .location
                .as_ref()
                .map_or(0, |location| location.file.len()) +
            issue.suggestion.as_ref().map_or(0, String::len);
        anyhow::ensure!(
            self.bytes <= super::MAX_BYTES,
            "API issue metadata exceeds Code budget"
        );
        self.nodes
            .get_mut(route)
            .ok_or_else(|| anyhow::anyhow!("API issue has no page"))?
            .issues
            .push(issue);
        Ok(())
    }
}
