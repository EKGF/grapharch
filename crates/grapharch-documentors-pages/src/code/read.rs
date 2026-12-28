//! Read only the selected collected snapshot, never source files.
use {
    super::{Index, Node, segment, variants::Variants},
    anyhow::{Result, ensure},
    grapharch_core::{
        diagnostics::{Diagnostic, Severity, SourceLocation},
        namespace::term,
        view::RevisionView,
    },
    oxigraph::sparql::QuerySolution,
    oxrdf::{NamedNode, Term},
};
pub(super) fn text<'a>(row: &'a QuerySolution, name: &str) -> Result<&'a str> {
    match row.get(name) {
        Some(Term::Literal(value)) => Ok(value.value()),
        _ => anyhow::bail!("code observation requires literal {name}"),
    }
}
pub(super) fn optional(row: &QuerySolution, name: &str) -> Result<String> {
    if row.get(name).is_none() {
        Ok(String::new())
    } else {
        Ok(text(row, name)?.into())
    }
}
pub(super) async fn python(
    view: &RevisionView,
    project: &NamedNode,
    index: &mut Index,
) -> Result<()> {
    let mut variants = Variants::read(view, index).await?;
    let modules = view.pattern(
        &format!(
            "{project} {} ?module . ?module {} ?path ; {} ?moduleName",
            term("pythonCodeModule"),
            term("sourcePath"),
            term("pythonQualifiedName")
        ),
        0,
    );
    let declarations = view.pattern(
        &format!(
            "?module {} ?item . ?item {} ?name ; {} ?kind ; {} ?line",
            term("pythonCodeDeclaration"),
            term("declarationName"),
            term("declarationKind"),
            term("declarationLine")
        ),
        1,
    );
    let conditions = view.pattern(
        &format!(
            "?item {} ?condition",
            term("declarationCondition")
        ),
        2,
    );
    let checkers = view.pattern(
        &format!("?item {} ?checkers", term("forTypeCheckersOnly")),
        3,
    );
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?module ?item ?path ?moduleName ?name ?kind \
             ?line ?condition ?checkers WHERE {{ {modules} OPTIONAL {{ \
             {declarations} OPTIONAL {{ {conditions} }} OPTIONAL {{ \
             {checkers} }} }} }} ORDER BY ?path ?line LIMIT {limit}",
            limit = super::OBSERVATIONS + 1
        ))
        .await?;
    let mut previous = String::new();
    let mut shadowed = String::new();
    while let Some(row) = rows.next().await? {
        let path = text(&row, "path")?;
        ensure!(
            path.ends_with(".py"),
            "Python module source is not a .py file"
        );
        let parts: Vec<_> = text(&row, "moduleName")?.split('.').collect(); // bounded by one collected module name.
        let mut parent = super::MODULES.to_owned();
        let mut qualified = String::new();
        let mut module_route = String::new();
        for part in &parts {
            if !qualified.is_empty() {
                qualified.push('/');
            }
            qualified.push_str(&segment(part)?);
            let route = format!("code/python/modules/{qualified}/");
            if !index.nodes.contains_key(&route) {
                index.insert(Node {
                    observation: None,
                    route: route.clone(),
                    name: qualified.replace('/', "."),
                    kind: "module".into(),
                    language: "Python".into(),
                    parent: Some(parent),
                    source: String::new(),
                    commit: String::new(),
                    signature: String::new(),
                    doc: String::new(),
                    module: true,
                    ..Node::default()
                })?;
            }
            parent = route.clone();
            module_route = route;
        }
        if index.full {
            break
        }
        if previous != path {
            let Some(module) = index
                .nodes
                .get_mut(&module_route)
                .filter(|module| module.source.is_empty())
            else {
                if shadowed != path {
                    index.report(
                        Diagnostic::new(
                            Severity::Warning,
                            "code-reference-ambiguous",
                            format!(
                                "{path} has the same Python module name as \
                                 another file, which is documented instead"
                            ),
                            path,
                        )
                        .at(SourceLocation::file(path)),
                    );
                    shadowed = path.into();
                }
                continue
            };
            module.observation = Some(iri(&row, "module")?);
            module.source = path.into();
            previous = path.into();
        }
        if row.get("name").is_some() {
            let name = text(&row, "name")?;
            let qualified = name
                .split('.')
                .map(segment)
                .collect::<Result<Vec<_>>>()?
                .join("/"); // bounded by declaration name.
            let kind = text(&row, "kind")?;
            let base = module_route.trim_end_matches('/');
            let item = iri(&row, "item")?;
            index.insert(Node {
                listing: variants.take(
                    &item,
                    &optional(&row, "condition")?,
                    optional(&row, "checkers")? == "true",
                ),
                observation: Some(item),
                route: format!("{base}/{}/{qualified}/", segment(kind)?),
                name: name.into(),
                kind: kind.into(),
                language: "Python".into(),
                parent: Some(module_route),
                source: format!("{path}:{}", text(&row, "line")?),
                commit: String::new(),
                signature: String::new(),
                doc: String::new(),
                module: false,
                ..Node::default()
            })?;
        }
    }
    Ok(())
}

pub(super) fn iri(row: &QuerySolution, name: &str) -> Result<NamedNode> {
    match row.get(name) {
        Some(Term::NamedNode(id)) => Ok(id.clone()),
        _ => anyhow::bail!("code observation requires IRI {name}"),
    }
}
