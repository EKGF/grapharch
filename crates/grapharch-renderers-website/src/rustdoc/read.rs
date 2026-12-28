use {
    super::*,
    anyhow::ensure,
    grapharch_core::{
        CODE_MAX_PAGES as MAX_PAGES,
        dataset::Dataset,
        markdown::heading_ids::HeadingIds,
        namespace::term,
        rustdoc::{scope::Symbols, tree::ModuleTree},
    },
    oxrdf::{NamedNode, Term},
    std::collections::{HashMap, HashSet},
};
/// One module or declaration.
struct Item {
    name:      String,
    kind:      String,
    doc_scope: Option<String>,
    alias_of:  Option<String>,
}
impl Item {
    fn is_module(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "module" | "library" | "binary" | "example" | "test" | "benchmark"
        )
    }
}
/// A page that documents an item.
struct Page {
    id:     NamedNode,
    /// Whether the page is that of the module around the item.
    shared: bool,
}
/// A name one module sees under another.
struct Import {
    alias: String,
    path:  String,
}
impl Index {
    pub(crate) async fn read(plan: &Plan, catalog: &Catalog) -> Result<Self> {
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
        // A file outside every package is a crate of the project.
        let loose = plan.source.pattern(
            &format!(
                "{} {} ?root . ?root {} ?rootName ; {} ?rootKind .",
                plan.project,
                term("rustModule"),
                term("rustQualifiedName"),
                term("rustKind")
            ),
            0,
        );
        let pattern = format!(
            "{{ {native} {manifests} }} UNION {{ {loose} BIND(\"\" AS \
             ?manifest) }}"
        );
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
                id:        node(&row, "root")?,
                name:      literal(&row, "rootName")?,
                kind:      literal(&row, "rootKind")?,
                directory: manifest
                    .rsplit_once('/')
                    .map(|(dir, _)| format!("{dir}/"))
                    .unwrap_or_default(),
            };
            index.account(
                root.id.as_str().len() +
                    root.name.len() +
                    root.directory.len() +
                    root.kind.len(),
            )?;
            index.names.root(
                root.id.to_string(),
                root.name.clone(),
                root.kind.clone(),
            )?;
            index.roots.push(root);
        }
        if index.roots.is_empty() {
            return Ok(index)
        }
        let items = Self::items(plan).await?;
        let pages = Self::documented(plan, catalog).await?;
        let imports = Self::imports(plan).await?;
        let tests = Self::tests(plan).await?;
        let including = Self::including(plan).await?;
        let tree = ModuleTree::read(&plan.source).await?;
        let roots: Vec<NamedNode> =
            index.roots.iter().map(|root| root.id.clone()).collect(); // bounded: collected crate roots.
        for root in &roots {
            // bounded: the memberships of the tree.
            let mut seen = HashSet::new();
            // bounded: the memberships of the tree.
            let mut in_tests = HashSet::new();
            for member in tree.walk(root) {
                // A walk gives every owner before what it holds.
                if tests.contains(member.item) ||
                    member
                        .owner
                        .is_some_and(|owner| in_tests.contains(owner))
                {
                    in_tests.insert(member.item);
                }
                if !seen.insert(member.item) {
                    continue
                }
                let Some(item) = items.get(member.item) else {
                    continue
                };
                if in_tests.contains(member.item) && item.is_module() {
                    index.tests.insert((root.to_string(), item.name.clone()));
                }
                if including.contains(member.item) {
                    index.names.includes(&root.to_string(), &item.name);
                }
                for page in pages.get(member.item).into_iter().flatten() {
                    index.item(
                        &root.to_string(),
                        member.item,
                        item,
                        page,
                        catalog,
                    )?;
                }
                for import in imports.get(member.item).into_iter().flatten() {
                    index.import(&root.to_string(), &item.name, import)?;
                }
            }
        }
        index.undocumented(plan).await?;
        index.dependencies(plan).await?;
        index.included(plan).await?;
        index.partial(plan).await?;
        Ok(index)
    }

    /// Read the names that exist without documentation, and those of other
    /// crates.
    async fn undocumented(&mut self, plan: &Plan) -> Result<()> {
        for property in ["rustUndocumentedName", "rustDependency"] {
            let pattern = plan
                .source
                .pattern(&format!("?root {} ?name", term(property)), 0);
            let mut rows = plan
                .dataset
                .select(format!(
                    "SELECT ?root ?name WHERE {{ {pattern} }}"
                ))
                .await?;
            while let Some(row) = rows.next().await? {
                let root = node(&row, "root")?.to_string();
                let name = literal(&row, "name")?;
                if property == "rustDependency" {
                    self.names.dependency(&root, &name)?;
                } else {
                    self.names.undocumented(&root, &name);
                }
            }
        }
        Ok(())
    }

    /// The items that only the tests of their crate have.
    async fn tests(plan: &Plan) -> Result<HashSet<NamedNode>> {
        let pattern = plan.source.pattern(
            &format!("?item {} ?condition", term("rustCondition")),
            0,
        );
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT ?item ?condition WHERE {{ {pattern} }}"
            ))
            .await?;
        let mut tests = HashSet::new(); // bounded: the items the collector admits.
        while let Some(row) = rows.next().await? {
            if grapharch_core::rustdoc::is_test_only(&literal(
                &row,
                "condition",
            )?) {
                tests.insert(node(&row, "item")?);
            }
        }
        Ok(tests)
    }

    /// The modules of which not all code is read.
    async fn including(plan: &Plan) -> Result<HashSet<NamedNode>> {
        let mut including = HashSet::new(); // bounded: the items the collector admits.
        for property in ["rustIncludesCode", "rustModuleStatus"] {
            let pattern = plan
                .source
                .pattern(&format!("?item {} ?noted", term(property)), 0);
            let mut rows = plan
                .dataset
                .select(format!("SELECT ?item WHERE {{ {pattern} }}"))
                .await?;
            while let Some(row) = rows.next().await? {
                including.insert(node(&row, "item")?);
            }
        }
        Ok(including)
    }

    /// Read of which crates not every name is stated.
    async fn partial(&mut self, plan: &Plan) -> Result<()> {
        let pattern = plan.source.pattern(
            &format!("?root {} ?partial", term("rustNamesIncomplete")),
            0,
        );
        let mut rows = plan
            .dataset
            .select(format!("SELECT ?root WHERE {{ {pattern} }}"))
            .await?;
        while let Some(row) = rows.next().await? {
            self.partial.insert(node(&row, "root")?.to_string());
        }
        Ok(())
    }

    /// Read where the dependencies of each crate are documented.
    async fn dependencies(&mut self, plan: &Plan) -> Result<()> {
        let pattern = plan.source.pattern(
            &format!(
                "?root {} ?dependency . ?dependency {} ?name ; {} ?page",
                term("rustDocumentedDependency"),
                term("rustDependencyName"),
                term("rustDependencyDocumentation")
            ),
            0,
        );
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT ?root ?name ?page WHERE {{ {pattern} }}"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            self.dependencies.insert(
                (
                    node(&row, "root")?.to_string(),
                    literal(&row, "name")?,
                ),
                Url::parse(node(&row, "page")?.as_str())?,
            );
        }
        Ok(())
    }

    /// Read which files the crates include as their documentation.
    async fn included(&mut self, plan: &Plan) -> Result<()> {
        let pattern = plan.source.pattern(
            &format!("?file {} ?path", term("rustDocInclude")),
            0,
        );
        let mut rows = plan
            .dataset
            .select(format!("SELECT ?path WHERE {{ {pattern} }}"))
            .await?;
        while let Some(row) = rows.next().await? {
            self.included.insert(literal(&row, "path")?);
        }
        Ok(())
    }

    /// Record that `page` documents `item`.
    fn item(
        &mut self,
        root: &str,
        id: &NamedNode,
        item: &Item,
        page: &Page,
        catalog: &Catalog,
    ) -> Result<()> {
        self.count += 1;
        ensure!(
            self.count <= Symbols::ENTRIES,
            "Rustdoc symbol index exceeds budget"
        );
        let (root, name, kind) = (
            root.to_owned(),
            item.name.clone(),
            item.kind.clone(),
        );
        self.account(
            root.len() +
                name.len() * 4 +
                kind.len() +
                page.id.as_str().len() * 2 +
                id.as_str().len() * 3,
        )?;
        let module = item.is_module();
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
        let context = Context {
            root: root.clone(),
            scope: item.doc_scope.clone().unwrap_or(scope),
            self_type,
        };
        // An item that shares the page of its module has a section there, and
        // its comment still sees the names around the item.
        let place = if page.shared {
            self.sections.insert(id.as_str().into(), context);
            let anchor =
                HeadingIds::default().next(&name, catalog.heading_rule);
            let known = catalog
                .pages
                .get(page.id.as_str())
                .is_some_and(|page| page.headings.contains(&anchor));
            Place {
                page:   page.id.as_str().into(),
                anchor: known.then_some(anchor),
            }
        } else {
            self.pages.insert(page.id.as_str().into(), context);
            Place { page: page.id.as_str().into(), anchor: None }
        };
        self.places.insert(id.as_str().into(), place);
        if let Some(path) = &item.alias_of {
            self.names.alias(&root, &name, path)?;
        }
        self.names.symbol(root, name, kind, id.as_str().into())
    }

    fn import(
        &mut self,
        root: &str,
        scope: &str,
        import: &Import,
    ) -> Result<()> {
        self.imports += 1;
        ensure!(
            self.imports <= Symbols::ENTRIES,
            "Rustdoc import index exceeds budget"
        );
        self.account(
            root.len() + scope.len() + import.alias.len() + import.path.len(),
        )?;
        self.names.import(
            root.to_owned(),
            scope.to_owned(),
            import.alias.clone(),
            import.path.clone(),
        )
    }

    /// The names of every collected module and declaration.
    async fn items(plan: &Plan) -> Result<HashMap<NamedNode, Item>> {
        let pattern = plan.source.pattern(
            &format!(
                "?item {} ?name ; {} ?kind",
                term("rustQualifiedName"),
                term("rustKind")
            ),
            0,
        );
        let scope = Dataset::logical_optional(
            &format!("?item {} ?docScope", term("rustDocScope")),
            0,
        );
        let alias = Dataset::logical_optional(
            &format!("?item {} ?aliasOf", term("rustAliasOf")),
            1,
        );
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT ?item ?name ?kind ?docScope ?aliasOf WHERE {{ \
                 {pattern} {scope} {alias} }}"
            ))
            .await?;
        let mut items = HashMap::new(); // bounded: the items the collector admits.
        while let Some(row) = rows.next().await? {
            items.insert(node(&row, "item")?, Item {
                name:      literal(&row, "name")?,
                kind:      literal(&row, "kind")?,
                doc_scope: optional(&row, "docScope")?,
                alias_of:  optional(&row, "aliasOf")?,
            });
        }
        Ok(items)
    }

    /// The published Code pages of each item.
    async fn documented(
        plan: &Plan,
        catalog: &Catalog,
    ) -> Result<HashMap<NamedNode, Vec<Page>>> {
        let mut pages = HashMap::<_, Vec<Page>>::new(); // bounded: Symbols::ENTRIES.
        for (relation, shared) in [("subject", false), ("documentsItem", true)]
        {
            let pattern = plan.source.pattern(
                &format!(
                    "?page a {} ; {} ?item",
                    term("CodeReferencePage"),
                    term(relation)
                ),
                0,
            );
            let mut rows = plan
                .dataset
                .select(format!(
                    "SELECT ?page ?item WHERE {{ {pattern} }}"
                ))
                .await?;
            while let Some(row) = rows.next().await? {
                let id = node(&row, "page")?;
                if catalog.pages.contains_key(id.as_str()) {
                    pages
                        .entry(node(&row, "item")?)
                        .or_default()
                        .push(Page { id, shared });
                }
            }
        }
        Ok(pages)
    }

    /// The names each module imports.
    async fn imports(plan: &Plan) -> Result<HashMap<NamedNode, Vec<Import>>> {
        let pattern = plan.source.pattern(
            &format!(
                "?module {} ?import . ?import {} ?alias ; {} ?path",
                term("rustImport"),
                term("rustImportName"),
                term("rustImportPath")
            ),
            0,
        );
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?module ?alias ?path WHERE {{ {pattern} }}"
            ))
            .await?;
        let mut imports = HashMap::<_, Vec<Import>>::new(); // bounded: Symbols::ENTRIES.
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            count += 1;
            ensure!(
                count <= Symbols::ENTRIES,
                "Rustdoc import index exceeds budget"
            );
            imports
                .entry(node(&row, "module")?)
                .or_default()
                .push(Import {
                    alias: literal(&row, "alias")?,
                    path:  literal(&row, "path")?,
                });
        }
        Ok(imports)
    }

    fn account(&mut self, bytes: usize) -> Result<()> {
        self.bytes += bytes;
        ensure!(
            self.bytes <= 2 * Symbols::BYTES,
            "Rustdoc metadata exceeds byte budget"
        );
        Ok(())
    }
}
fn node(
    row: &oxigraph::sparql::QuerySolution,
    name: &str,
) -> Result<NamedNode> {
    match &row[name] {
        Term::NamedNode(value) => Ok(value.clone()),
        _ => anyhow::bail!("Rustdoc metadata requires IRI {name}"),
    }
}
fn optional(
    row: &oxigraph::sparql::QuerySolution,
    name: &str,
) -> Result<Option<String>> {
    row.get(name).map(|_| literal(row, name)).transpose()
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
