//! Bounded lexical Rust names shared by collection and publication resolution.
use {
    super::Path,
    anyhow::{Result, bail, ensure},
    std::collections::{BTreeMap, BTreeSet},
};
#[derive(Default)]
pub struct Symbols {
    // bounded: at most ENTRIES observations and BYTES of metadata.
    roots:   BTreeMap<String, Root>,
    symbols: BTreeMap<(String, String), Vec<Symbol>>,
    imports: BTreeMap<(String, String, String), Vec<String>>,
    count:   usize,
    bytes:   usize,
}
struct Root {
    name: String,
    kind: String,
}
struct Symbol {
    id:   String,
    kind: String,
}
pub struct Target {
    pub id:   String,
    pub name: String,
    pub root: String,
}
#[derive(Clone)]
pub struct Context {
    pub root:      String,
    pub scope:     String,
    pub self_type: Option<String>,
}
impl Symbols {
    /// Most text of those names.
    pub const BYTES: usize = 256 * 1024 * 1024;
    /// Most names of one repository's Rust crates: their roots, declarations
    /// and imports. An entry takes some 250 bytes.
    pub const ENTRIES: usize = 524_288;

    /// Whether `entries` further names with `bytes` of text fit.
    pub fn fits(&self, entries: usize, bytes: usize) -> bool {
        self.count + entries <= Self::ENTRIES &&
            self.bytes + bytes <= Self::BYTES
    }

    pub fn account(&mut self, bytes: usize) -> Result<()> {
        self.bytes += bytes;
        ensure!(
            self.bytes <= Self::BYTES,
            "Rust lexical metadata exceeds {} bytes",
            Self::BYTES
        );
        Ok(())
    }

    fn row(&mut self) -> Result<()> {
        self.count += 1;
        ensure!(
            self.count <= Self::ENTRIES,
            "Rust lexical index exceeds {} observations",
            Self::ENTRIES
        );
        Ok(())
    }

    pub fn root(
        &mut self,
        id: String,
        name: String,
        kind: String,
    ) -> Result<()> {
        self.row()?;
        self.account(id.len() + name.len() + kind.len())?;
        ensure!(
            !self.roots.contains_key(&id),
            "duplicate Rust crate root"
        );
        self.roots.insert(id, Root { name, kind });
        Ok(())
    }

    pub fn symbol(
        &mut self,
        root: String,
        name: String,
        kind: String,
        id: String,
    ) -> Result<()> {
        self.row()?;
        self.account(root.len() + name.len() + kind.len() + id.len())?;
        self.symbols
            .entry((root, name))
            .or_default()
            .push(Symbol { id, kind });
        Ok(())
    }

    pub fn import(
        &mut self,
        root: String,
        scope: String,
        alias: String,
        path: String,
    ) -> Result<()> {
        let key = (root, scope, alias);
        if self
            .imports
            .get(&key)
            .is_some_and(|paths| paths.contains(&path))
        {
            return Ok(())
        }
        self.row()?;
        self.account(key.0.len() + key.1.len() + key.2.len() + path.len())?;
        self.imports.entry(key).or_default().push(path);
        Ok(())
    }
}
impl Symbols {
    pub fn resolve(
        &self,
        reference: &str,
        context: &Context,
    ) -> Result<Option<Target>> {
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
            1 => Ok(search.found.into_iter().next().map(|(_, target)| target)),
            0 => Ok(None),
            _ => {
                bail!(
                    "ambiguous Rustdoc reference {reference} in {} ({} \
                     observed targets)",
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
        let Some(crate_root) = self.roots.get(root) else {
            bail!("Rustdoc crate root is absent")
        };
        let (base, tail) = if path == "crate" {
            (crate_root.name.as_str(), "")
        } else if path == "self" {
            (scope, "")
        } else if path == "super" {
            let Some((parent, _)) = scope.rsplit_once("::") else {
                return Ok(())
            };
            return self.lookup(root, parent, "self", None, kind, search)
        } else if let Some(tail) = path.strip_prefix("crate::") {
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
        if let Some(symbols) =
            self.symbols.get(&(root.into(), qualified.clone()))
        {
            for symbol in symbols {
                if kind.as_ref().is_none_or(|kind| {
                    match kind.as_str() {
                        "constant" => {
                            matches!(
                                symbol.kind.as_str(),
                                "constant" | "associated constant"
                            )
                        },
                        "module" => {
                            matches!(
                                symbol.kind.as_str(),
                                "module" |
                                    "library" |
                                    "binary" |
                                    "example" |
                                    "test" |
                                    "benchmark"
                            )
                        },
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
                    search.found.insert(symbol.id.clone(), Target {
                        id:   symbol.id.clone(),
                        name: qualified.clone(),
                        root: root.into(),
                    });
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
            // A concrete module binds the first segment. Looking through
            // globs in its parent again can repeatedly prepend module paths
            // when re-exports form a cycle.
            return self.lookup(root, &module, rest, None, kind, search);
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
            for (id, other) in self.roots.iter().filter(|(id, other)| {
                *id != root && other.name == first && other.kind == "library"
            }) {
                self.lookup(id, &other.name, rest, None, kind, search)?;
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Search {
    // bounded: 256 lexical expansions and at most 64,000 observed
    // candidates.
    visited: BTreeSet<(String, String, String)>,
    found:   BTreeMap<String, Target>,
}

#[cfg(test)]
mod tests {
    use {
        super::{Context, Symbols},
        anyhow::Result,
    };

    #[test]
    fn cyclic_glob_reexports_resolve_without_growing_paths() -> Result<()> {
        let root = "crate-root";
        let mut symbols = Symbols::default();
        symbols.root(root.into(), "example".into(), "library".into())?;
        for module in ["first", "second"] {
            symbols.symbol(
                root.into(),
                format!("example::{module}"),
                "module".into(),
                module.into(),
            )?;
        }
        symbols.symbol(
            root.into(),
            "example::second::Item".into(),
            "struct".into(),
            "item".into(),
        )?;
        symbols.import(
            root.into(),
            "example".into(),
            "*".into(),
            "first".into(),
        )?;
        symbols.import(
            root.into(),
            "example::first".into(),
            "*".into(),
            "crate::second".into(),
        )?;
        symbols.import(
            root.into(),
            "example::second".into(),
            "*".into(),
            "crate::first".into(),
        )?;
        let context = Context {
            root:      root.into(),
            scope:     "example".into(),
            self_type: None,
        };
        let target = symbols.resolve("Item", &context)?.unwrap();
        assert_eq!(target.id, "item");
        assert!(symbols.resolve("Missing", &context)?.is_none());
        Ok(())
    }
}
