//! Read only the selected collected snapshot, never source files.
use {
    super::{Index, Node, segment},
    anyhow::{Context, Result, ensure},
    grapharch_core::{dataset::Dataset, namespace::term, view::RevisionView},
    oxigraph::sparql::QuerySolution,
    oxrdf::{NamedNode, Term},
    sha2::{Digest, Sha256},
    std::collections::BTreeSet,
};
fn text<'a>(row: &'a QuerySolution, name: &str) -> Result<&'a str> {
    match row.get(name) {
        Some(Term::Literal(value)) => Ok(value.value()),
        _ => anyhow::bail!("code observation requires literal {name}"),
    }
}
fn optional(row: &QuerySolution, name: &str) -> Result<String> {
    if row.get(name).is_none() {
        Ok(String::new())
    } else {
        Ok(text(row, name)?.into())
    }
}
pub(super) async fn rust(view: &RevisionView, index: &mut Index) -> Result<()> {
    let mut routes = std::collections::BTreeMap::new(); // bounded by MAX_PAGES observations.
    let conditions = view.pattern(
        &format!("?item {} ?condition", term("rustCondition")),
        2,
    );
    let packages = view.pattern(&format!("?software {} ?package . ?package <http://usefulinc.com/ns/doap#name> ?packageName", term("codePackage")), 0);
    let module = term("rustModule");
    let member = format!("({module}|{})", term("rustDeclaration"));
    let name = term("rustQualifiedName");
    let kind = term("rustKind");
    let doc = term("rustDocComment");
    let structure = view.pattern(
        &format!(
            "?package {module} ?root . ?root {name} ?rootName ; {kind} \
             ?target . ?root {member}* ?item . ?item {name} ?name ; {kind} \
             ?kind ; {file} ?file ; {line} ?line . ?file {path} ?path",
            file = term("rustSourceFile"),
            line = term("sourceLine"),
            path = term("sourcePath"),
        ),
        1,
    );
    let details = [
        format!("?file {} ?commit", term("rustSourceCommit")),
        format!("?item {} ?status", term("rustModuleStatus")),
        format!("?item {} ?signature", term("rustSignature")),
        format!("?item {doc} ?itemDoc"),
        format!(
            "?item {} ?body . ?body {doc} ?fileDoc",
            term("rustModuleBody")
        ),
        format!("?memberOwner {member} ?item"),
    ]
    .map(|detail| Dataset::logical_optional(&detail, 1))
    .join(" "); // bounded: the six details above.
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?item ?packageName ?rootName ?target ?name ?kind \
             ?path ?line ?signature ?doc ?commit ?status ?memberOwner \
             ?conditions WHERE {{ {packages} {structure} {details} \
             BIND(COALESCE(?itemDoc, ?fileDoc) AS ?doc) OPTIONAL {{ SELECT \
             ?item (GROUP_CONCAT(DISTINCT ?condition; SEPARATOR=\"\\n\") AS \
             ?conditions) WHERE {{ {conditions} }} GROUP BY ?item }} }} ORDER \
             BY ?packageName ?target ?name ?kind ?item LIMIT {limit}",
            limit = super::MAX_PAGES + 1
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        let name = text(&row, "name")?;
        let package = text(&row, "packageName")?;
        let kind = text(&row, "kind")?;
        let module = matches!(
            kind,
            "module" |
                "library" |
                "binary" |
                "example" |
                "test" |
                "bench" |
                "proc-macro"
        );
        let base = format!(
            "code/rust/{}/{}/",
            segment(package)?,
            segment(text(&row, "target")?)?
        );
        let qualified = name
            .split("::")
            .map(segment)
            .collect::<Result<Vec<_>>>()?
            .join("/"); // bounded by a collected qualified name.
        let category = if module {
            "modules".into()
        } else {
            segment(kind)?
        };
        let (parent, mut guards) = if name == text(&row, "rootName")? {
            ("code/modules/".into(), BTreeSet::new())
        } else {
            routes
                .get(&(base.clone(), iri(&row, "memberOwner")?))
                .cloned()
                .context("Rust code item has no collected owner")?
        };
        let own = optional(&row, "conditions")?;
        guards.extend(
            own.lines()
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
        );
        // Stable semantic identity comes from the lexical guard set, including
        // implicit guards on enclosing modules and implementations.
        let conditions = guards
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        let suffix = if guards.is_empty() {
            String::new()
        } else {
            let hash = hex::encode(Sha256::digest(conditions.as_bytes()));
            format!("--cfg-{}", &hash[..16])
        };
        let route = format!("{base}{category}/{qualified}{suffix}/");
        routes.insert(
            (base, iri(&row, "item")?),
            (route.clone(), guards),
        );
        let condition_note = if conditions.is_empty() {
            String::new()
        } else {
            format!(
                "Rust configuration conditions:\n\n```rust\n{conditions}\n```"
            )
        };
        index.insert(Node {
            route,
            observation: Some(iri(&row, "item")?),
            name: if name == text(&row, "rootName")? {
                let label = if package.replace('-', "_") == name {
                    package.to_owned()
                } else {
                    format!("{package} / {name}")
                };
                format!("{label} ({})", text(&row, "target")?)
            } else {
                name.into()
            },
            kind: kind.into(),
            language: "Rust".into(),
            parent: Some(parent),
            source: format!("{}:{}", text(&row, "path")?, text(&row, "line")?),
            commit: optional(&row, "commit")?,
            signature: optional(&row, "signature")?,
            doc: [
                optional(&row, "doc")?,
                optional(&row, "status")?,
                condition_note,
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"), // bounded: two observed text fields.
            module,
            ..Node::default()
        })?;
    }
    Ok(())
}
pub(super) async fn python(
    view: &RevisionView,
    project: &NamedNode,
    index: &mut Index,
) -> Result<()> {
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
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?module ?item ?path ?moduleName ?name ?kind \
             ?line WHERE {{ {modules} OPTIONAL {{ {declarations} }} }} ORDER \
             BY ?path ?line LIMIT {limit}",
            limit = super::MAX_PAGES + 1
        ))
        .await?;
    let mut previous = String::new();
    while let Some(row) = rows.next().await? {
        let path = text(&row, "path")?;
        ensure!(
            path.ends_with(".py"),
            "Python module source is not a .py file"
        );
        let parts: Vec<_> = text(&row, "moduleName")?.split('.').collect(); // bounded by one collected module name.
        ensure!(
            !parts.is_empty(),
            "Python root __init__ has no package identity"
        );
        let mut parent = "code/modules/".to_owned();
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
        if previous != path {
            let module = index.nodes.get_mut(&module_route).unwrap();
            ensure!(
                module.source.is_empty(),
                "ambiguous Python module identity at {path}"
            );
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
            index.insert(Node {
                observation: Some(iri(&row, "item")?),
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

fn iri(row: &QuerySolution, name: &str) -> Result<NamedNode> {
    match row.get(name) {
        Some(Term::NamedNode(id)) => Ok(id.clone()),
        _ => anyhow::bail!("code observation requires IRI {name}"),
    }
}
