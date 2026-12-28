//! The Rust modules and declarations of the selected collected snapshot.
use {
    super::{
        Index,
        Node,
        read::{iri, optional, text},
        segment,
    },
    anyhow::Result,
    grapharch_core::{
        dataset::Dataset,
        namespace::term,
        rustdoc::tree::ModuleTree,
        view::RevisionView,
    },
    oxrdf::NamedNode,
    sha2::{Digest, Sha256},
    std::collections::{BTreeMap, BTreeSet, HashMap},
};

/// One target of a package: a library, a binary, a test.
struct Crate {
    /// The name of the package, or the path of a file that is in none.
    package: String,
    loose:   bool,
    module:  NamedNode,
    name:    String,
    target:  String,
}

/// One module or declaration, as collected.
struct Item {
    name:      String,
    kind:      String,
    path:      String,
    line:      u64,
    commit:    String,
    status:    String,
    signature: String,
    doc:       String,
}

/// One place of an item in a crate.
struct Row<'a> {
    root:  &'a Crate,
    id:    &'a NamedNode,
    owner: Option<&'a NamedNode>,
    item:  &'a Item,
}

/// Every crate of the snapshot.
async fn crates(
    view: &RevisionView,
    project: &NamedNode,
) -> Result<Vec<Crate>> {
    let packages = view.pattern(
        &format!(
            "?software {} ?package . ?package \
             <http://usefulinc.com/ns/doap#name> ?packageName",
            term("codePackage")
        ),
        0,
    );
    let roots = view.pattern(
        &format!(
            "?package {} ?root . ?root {} ?rootName ; {} ?target",
            term("rustModule"),
            term("rustQualifiedName"),
            term("rustKind")
        ),
        1,
    );
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?packageName ?root ?rootName ?target WHERE {{ \
             {packages} {roots} }}"
        ))
        .await?;
    let mut crates = Vec::new(); // bounded: the collected crates.
    while let Some(row) = rows.next().await? {
        crates.push(Crate {
            package: text(&row, "packageName")?.into(),
            loose:   false,
            module:  iri(&row, "root")?,
            name:    text(&row, "rootName")?.into(),
            target:  text(&row, "target")?.into(),
        });
    }
    let loose = view.pattern(
        &format!(
            "{project} {} ?root . ?root {} ?rootName ; {} ?target ; {} ?file \
             . ?file {} ?path",
            term("rustModule"),
            term("rustQualifiedName"),
            term("rustKind"),
            term("rustSourceFile"),
            term("sourcePath")
        ),
        0,
    );
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?path ?root ?rootName ?target WHERE {{ {loose} }}"
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        crates.push(Crate {
            package: text(&row, "path")?.into(),
            loose:   true,
            module:  iri(&row, "root")?,
            name:    text(&row, "rootName")?.into(),
            target:  text(&row, "target")?.into(),
        });
    }
    Ok(crates)
}

/// Every collected module and declaration.
async fn items(view: &RevisionView) -> Result<HashMap<NamedNode, Item>> {
    let pattern = view.pattern(
        &format!(
            "?item {name} ?name ; {kind} ?kind ; {file} ?file ; {line} ?line \
             . ?file {path} ?path",
            name = term("rustQualifiedName"),
            kind = term("rustKind"),
            file = term("rustSourceFile"),
            line = term("sourceLine"),
            path = term("sourcePath")
        ),
        0,
    );
    let doc = term("rustDocComment");
    let details = [
        format!(
            "?file {} ?version . ?version {} ?commit",
            term("fileVersion"),
            term("rustSourceCommit")
        ),
        format!("?item {} ?status", term("rustModuleStatus")),
        format!("?item {} ?signature", term("rustSignature")),
        format!("?item {doc} ?itemDoc"),
        format!(
            "?item {} ?body . ?body {doc} ?fileDoc",
            term("rustModuleBody")
        ),
    ]
    .map(|detail| Dataset::logical_optional(&detail, 0))
    .join(" "); // bounded: the five details above.
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT ?item ?name ?kind ?path ?line ?commit ?status ?signature \
             ?itemDoc ?fileDoc WHERE {{ {pattern} {details} }}"
        ))
        .await?;
    let mut items = HashMap::new(); // bounded: the items the collector admits.
    while let Some(row) = rows.next().await? {
        let doc = if row.get("itemDoc").is_some() {
            "itemDoc"
        } else {
            "fileDoc"
        };
        items.insert(iri(&row, "item")?, Item {
            name:      text(&row, "name")?.into(),
            kind:      text(&row, "kind")?.into(),
            path:      text(&row, "path")?.into(),
            line:      text(&row, "line")?.parse()?,
            commit:    optional(&row, "commit")?,
            status:    optional(&row, "status")?,
            signature: optional(&row, "signature")?,
            doc:       optional(&row, doc)?,
        });
    }
    Ok(items)
}

/// The configuration conditions stated on each item.
async fn conditions(
    view: &RevisionView,
) -> Result<HashMap<NamedNode, BTreeSet<String>>> {
    let pattern = view.pattern(
        &format!("?item {} ?condition", term("rustCondition")),
        0,
    );
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT ?item ?condition WHERE {{ {pattern} }}"
        ))
        .await?;
    // bounded: the items the collector admits.
    let mut conditions = HashMap::<_, BTreeSet<String>>::new();
    while let Some(row) = rows.next().await? {
        conditions.entry(iri(&row, "item")?).or_default().extend(
            text(&row, "condition")?
                .lines()
                .filter(|line| !line.is_empty())
                .map(str::to_owned),
        );
    }
    Ok(conditions)
}

/// Add a node for every module and declaration, owners first.
pub(super) async fn read(
    view: &RevisionView,
    project: &NamedNode,
    index: &mut Index,
) -> Result<()> {
    let crates = crates(view, project).await?;
    if crates.is_empty() {
        return Ok(())
    }
    let tree = ModuleTree::read(view).await?;
    let items = items(view).await?;
    let conditions = conditions(view).await?;
    let mut rows = Vec::new(); // bounded: the memberships of the tree.
    for root in &crates {
        for member in tree.walk(&root.module) {
            if let Some(item) = items.get(member.item) {
                rows.push(Row {
                    root,
                    id: member.item,
                    owner: member.owner,
                    item,
                });
            }
        }
    }
    // The name of an owner is the beginning of the names it holds. Of two
    // declarations with one name, the first in the source comes first.
    rows.sort_by_key(|row| {
        (
            &row.root.package,
            &row.root.target,
            &row.item.name,
            &row.item.kind,
            &row.item.path,
            row.item.line,
            row.id.as_str(),
        )
    });
    let mut routes =
        BTreeMap::<(String, NamedNode), (String, BTreeSet<String>)>::new(); // bounded: OBSERVATIONS.
    for Row { root, id, owner, item } in &rows {
        let name = item.name.as_str();
        let package = root.package.as_str();
        let kind = item.kind.as_str();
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
            segment(&root.target)?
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
        let (parent, mut guards) = if name == root.name {
            (super::MODULES.into(), BTreeSet::new())
        } else {
            let Some(owner) = owner else { continue };
            match routes.get(&(base.clone(), (*owner).clone())) {
                Some(owner) => owner.clone(),
                // The owner is ambiguous, which is reported.
                None => continue,
            }
        };
        guards.extend(conditions.get(*id).into_iter().flatten().cloned());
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
        let condition_note = if conditions.is_empty() {
            String::new()
        } else {
            format!(
                "Rust configuration conditions:\n\n```rust\n{conditions}\n```"
            )
        };
        let added = index.insert(Node {
            route: route.clone(),
            observation: Some((*id).clone()),
            name: if name == root.name && root.loose {
                package.to_owned()
            } else if name == root.name {
                let label = if package.replace('-', "_") == name {
                    package.to_owned()
                } else {
                    format!("{package} / {name}")
                };
                format!("{label} ({})", root.target)
            } else {
                name.into()
            },
            kind: kind.into(),
            language: "Rust".into(),
            parent: Some(parent),
            source: format!("{}:{}", item.path, item.line),
            commit: item.commit.clone(),
            signature: item.signature.clone(),
            doc: [item.doc.clone(), item.status.clone(), condition_note]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n"), // bounded: two observed text fields.
            module,
            ..Node::default()
        })?;
        if added {
            routes.insert((base, (*id).clone()), (route, guards));
        } else if index.full {
            break
        }
    }
    Ok(())
}
