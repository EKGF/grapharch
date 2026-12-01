use {
    super::*,
    crate::publication::rustdoc::Path,
    anyhow::{bail, ensure},
};
impl Index {
    pub(super) fn resolve(
        &self,
        reference: &str,
        context: &Context,
    ) -> Result<String> {
        let path = Path::parse(reference).ok_or_else(|| {
            anyhow::anyhow!("unsupported Rustdoc path: {reference}")
        })?;
        let mut search = Search::default();
        self.lookup(
            &context.root,
            &context.scope,
            &path.name,
            context.self_type.as_deref(),
            &path.kind,
            &mut search,
        )?;
        match search.found.len() {
            1 => Ok(search.found.into_iter().next().unwrap()),
            0 => {
                bail!(
                    "unresolved Rustdoc reference {reference} in {}",
                    context.scope
                )
            },
            _ => {
                bail!(
                    "ambiguous Rustdoc reference {reference} in {} ({} \
                     selected targets)",
                    context.scope,
                    search.found.len()
                )
            },
        }
    }

    fn lookup(
        &self,
        root: &str,
        scope: &str,
        path: &str,
        self_type: Option<&str>,
        kind: &Option<String>,
        search: &mut Search,
    ) -> Result<()> {
        let state = (root.to_owned(), scope.to_owned(), path.to_owned());
        if search.visited.contains(&state) {
            return Ok(())
        }
        ensure!(
            search.visited.len() < 256,
            "Rustdoc alias expansion exceeds 256 bindings"
        );
        search.visited.insert(state);
        let Some(crate_root) =
            self.roots.iter().find(|candidate| candidate.id == root)
        else {
            bail!("Rustdoc crate root is absent")
        };
        let (base, tail) = if let Some(tail) = path.strip_prefix("crate::") {
            (crate_root.name.as_str(), tail)
        } else if let Some(tail) = path.strip_prefix("self::") {
            (scope, tail)
        } else if path == "Self" || path.starts_with("Self::") {
            let Some(owner) = self_type else {
                return Ok(())
            };
            (owner, path.strip_prefix("Self::").unwrap_or(""))
        } else if let Some(tail) = path.strip_prefix("super::") {
            let Some((parent, _)) = scope.rsplit_once("::") else {
                return Ok(())
            };
            return self.lookup(root, parent, tail, None, kind, search)
        } else if path == crate_root.name ||
            path.starts_with(&format!("{}::", crate_root.name))
        {
            (
                crate_root.name.as_str(),
                path.strip_prefix(&crate_root.name)
                    .unwrap()
                    .trim_start_matches("::"),
            )
        } else {
            (scope, path)
        };
        let qualified = if tail.is_empty() {
            base.to_owned()
        } else {
            format!("{base}::{tail}")
        };
        if let Some(symbols) = self.symbols.get(&(root.into(), qualified)) {
            for symbol in symbols {
                if kind.as_ref().is_none_or(|kind| {
                    match kind.as_str() {
                        "function" => {
                            matches!(
                                symbol.kind.as_str(),
                                "function" | "method"
                            )
                        },
                        "type" => {
                            matches!(
                                symbol.kind.as_str(),
                                "struct" |
                                    "enum" |
                                    "trait" |
                                    "union" |
                                    "type alias" |
                                    "associated type"
                            )
                        },
                        _ => symbol.kind == *kind,
                    }
                }) {
                    search.found.insert(symbol.id.clone());
                }
            }
        }
        let (first, rest) = tail.split_once("::").unwrap_or((tail, ""));
        let module = format!("{base}::{first}");
        if !rest.is_empty() &&
            self.symbols
                .get(&(root.into(), module.clone()))
                .is_some_and(|symbols| {
                    symbols.iter().any(|symbol| symbol.kind == "module")
                })
        {
            self.lookup(root, &module, rest, None, kind, search)?;
        }

        for alias in [first, "*"] {
            if let Some(paths) =
                self.imports.get(&(root.into(), base.into(), alias.into()))
            {
                for imported in paths {
                    let suffix = if alias == "*" { tail } else { rest };
                    let target = if suffix.is_empty() {
                        imported.clone()
                    } else {
                        format!("{imported}::{suffix}")
                    };
                    self.lookup(root, base, &target, None, kind, search)?;
                }
            }
        }
        // An explicitly named other workspace crate resolves only through its
        // library target.
        if base == scope &&
            !path.starts_with("crate::") &&
            let Some((first, rest)) = path.split_once("::")
        {
            for other in self.roots.iter().filter(|other| {
                other.id != root &&
                    other.name == first &&
                    other.kind == "library"
            }) {
                self.lookup(&other.id, &other.name, rest, None, kind, search)?;
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Search {
    // bounded: 256 lexical expansions and at most MAX_PAGES selected
    // candidates.
    visited: BTreeSet<(String, String, String)>,
    found:   BTreeSet<String>,
}
