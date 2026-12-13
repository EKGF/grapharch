use {
    super::*,
    crate::publication::core::{CODE_MAX_PAGES as MAX_PAGES, namespace::term},
    anyhow::ensure,
    oxrdf::Term,
};
impl Index {
    pub(in crate::publication::renderers::engine::website) async fn read(
        plan: &Plan,
        catalog: &Catalog,
    ) -> Result<Self> {
        let mut index = Self::default();
        let native = plan.source.pattern(
            &format!(
                "?package {} ?root . ?root {} ?rootName ; {} ?rootKind .",
                term("rustModule"),
                term("rustQualifiedName"),
                term("rustKind")
            ),
            0,
        );
        let manifests = plan.source.pattern(
            &format!("?package {} ?manifest", term("manifestPath")),
            1,
        );
        let pattern = format!("{native} {manifests}");
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?root ?rootName ?rootKind ?manifest WHERE {{ \
                 {pattern} }}"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                index.roots.len() < MAX_PAGES,
                "Rustdoc crate index exceeds budget"
            );
            let manifest = literal(&row, "manifest")?;
            let root = Root {
                id:        row["root"].to_string(),
                name:      literal(&row, "rootName")?,
                kind:      literal(&row, "rootKind")?,
                directory: manifest
                    .rsplit_once('/')
                    .map(|(dir, _)| format!("{dir}/"))
                    .unwrap_or_default(),
            };
            index.account(
                root.id.len() +
                    root.name.len() +
                    root.directory.len() +
                    root.kind.len(),
            )?;
            index.names.root(
                root.id.clone(),
                root.name.clone(),
                root.kind.clone(),
            )?;
            index.roots.push(root);
        }
        let roots = index
            .roots
            .iter()
            .map(|root| root.id.as_str())
            .collect::<Vec<_>>()
            .join(" "); // bounded: collected crate roots.
        let native = plan.source.pattern(
            &format!(
                "?package {m} ?root . ?root ({m}|{d})* ?item . ?item {name} \
                 ?name ; {kind} ?kind . OPTIONAL {{ ?item {docscope} \
                 ?docScope }}",
                m = term("rustModule"),
                d = term("rustDeclaration"),
                name = term("rustQualifiedName"),
                kind = term("rustKind"),
                docscope = term("rustDocScope")
            ),
            0,
        );
        let pages = plan.source.pattern(
            &format!(
                "?page a {}; {} ?item",
                term("CodeReferencePage"),
                term("subject")
            ),
            1,
        );
        let pattern = format!("{native} {pages}");
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?root ?name ?kind ?page ?docScope WHERE {{ \
                 VALUES ?root {{ {roots} }} {pattern} }}"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(page) = &row["page"] else {
                anyhow::bail!("Rustdoc page must be an IRI")
            };
            if !catalog.pages.contains_key(page.as_str()) {
                continue
            }
            index.count += 1;
            ensure!(
                index.count <= MAX_PAGES,
                "Rustdoc symbol index exceeds budget"
            );
            let root = row["root"].to_string();
            let name = literal(&row, "name")?;
            let kind = literal(&row, "kind")?;
            index.account(
                root.len() +
                    name.len() * 3 +
                    kind.len() +
                    page.as_str().len() * 2,
            )?;
            let module = matches!(
                kind.as_str(),
                "module" |
                    "library" |
                    "binary" |
                    "example" |
                    "test" |
                    "benchmark"
            );
            let owner = name
                .rsplit_once("::")
                .map(|(p, _)| p.to_owned())
                .unwrap_or_else(|| name.clone());
            let (scope, self_type) = if module {
                (name.clone(), None)
            } else if matches!(
                kind.as_str(),
                "method" |
                    "associated constant" |
                    "associated type" |
                    "field" |
                    "variant"
            ) {
                (
                    owner
                        .rsplit_once("::")
                        .map(|(p, _)| p.to_owned())
                        .unwrap_or_else(|| owner.clone()),
                    Some(owner),
                )
            } else {
                (owner, Some(name.clone()))
            };
            index.pages.insert(page.as_str().into(), Context {
                root: root.clone(),
                scope: match row.get("docScope") {
                    Some(Term::Literal(value)) => value.value().into(),
                    None => scope,
                    _ => {
                        anyhow::bail!(
                            "Rust documentation scope must be literal"
                        )
                    },
                },
                self_type,
            });
            index.names.symbol(root, name, kind, page.as_str().into())?;
        }
        let pattern = plan.source.pattern(
            &format!(
                "?package {m} ?root . ?root {m}* ?module . ?module {name} \
                 ?scope ; {imports} ?import . ?import {alias} ?alias ; {path} \
                 ?path .",
                m = term("rustModule"),
                name = term("rustQualifiedName"),
                imports = term("rustImport"),
                alias = term("rustImportName"),
                path = term("rustImportPath")
            ),
            0,
        );
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?root ?scope ?alias ?path WHERE {{ VALUES \
                 ?root {{ {roots} }} {pattern} }}"
            ))
            .await?;
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            count += 1;
            ensure!(
                count <=
                    crate::publication::core::family_limits::LINK_INDEX_ENTRIES,
                "Rustdoc import index exceeds budget"
            );
            let root = row["root"].to_string();
            let scope = literal(&row, "scope")?;
            let alias = literal(&row, "alias")?;
            let path = literal(&row, "path")?;
            index
                .account(root.len() + scope.len() + alias.len() + path.len())?;
            index.names.import(root, scope, alias, path)?;
        }
        Ok(index)
    }

    fn account(&mut self, bytes: usize) -> Result<()> {
        self.bytes += bytes;
        ensure!(
            self.bytes <=
                crate::publication::core::family_limits::REFERENCE_INDEX_BYTES,
            "Rustdoc metadata exceeds byte budget"
        );
        Ok(())
    }
}
fn literal(
    row: &oxigraph::sparql::QuerySolution,
    name: &str,
) -> Result<String> {
    match &row[name] {
        Term::Literal(value) => Ok(value.value().into()),
        _ => anyhow::bail!("Rustdoc metadata requires literal {name}"),
    }
}
