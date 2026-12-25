//! What a Rust path names in the module where it is written.
use {
    super::{Context, Resolution, Symbols, Target},
    crate::rustdoc::Path,
    anyhow::{Result, bail, ensure},
    std::collections::{BTreeMap, BTreeSet},
};

/// The crates every toolchain has.
const TOOLCHAIN: [&str; 5] = ["alloc", "core", "proc_macro", "std", "test"];
/// Names of the standard library that need no import.
const PRELUDE: [&str; 63] = [
    "AsMut",
    "AsRef",
    "AsyncFn",
    "AsyncFnMut",
    "AsyncFnOnce",
    "Box",
    "Clone",
    "Copy",
    "Debug",
    "Default",
    "DoubleEndedIterator",
    "Drop",
    "Eq",
    "Err",
    "ExactSizeIterator",
    "Extend",
    "Fn",
    "FnMut",
    "FnOnce",
    "From",
    "FromIterator",
    "Future",
    "Hash",
    "Into",
    "IntoFuture",
    "IntoIterator",
    "Iterator",
    "None",
    "Ok",
    "Option",
    "Ord",
    "PartialEq",
    "PartialOrd",
    "Result",
    "Send",
    "Sized",
    "Some",
    "String",
    "Sync",
    "ToOwned",
    "ToString",
    "TryFrom",
    "TryInto",
    "Unpin",
    "Vec",
    "bool",
    "char",
    "f32",
    "f64",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "isize",
    "slice",
    "str",
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
];

impl Symbols {
    pub fn resolve(
        &self,
        reference: &str,
        context: &Context,
    ) -> Result<Resolution> {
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
        let mut found = search.found.into_values();
        let Some(first) = found.next() else {
            return Ok(match (search.undocumented, search.external) {
                (Some(name), _) => Resolution::Undocumented(name),
                (None, Some(name)) => Resolution::External(name),
                (None, None) => self.crate_or_prelude(&path.name, context),
            })
        };
        // Declarations of one name and kind are alternatives for different
        // configurations, of which a build has one.
        let others = found
            .filter(|other| {
                (&other.root, &other.name, &other.kind) !=
                    (&first.root, &first.name, &first.kind)
            })
            .count();
        ensure!(
            others == 0,
            "ambiguous Rustdoc reference {reference} in {} ({} observed \
             targets)",
            context.scope,
            others + 1
        );
        Ok(Resolution::Item(first))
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
                        kind: symbol.kind.clone(),
                    });
                }
            }
        }
        if self
            .undocumented
            .contains(&(root.into(), qualified.clone()))
        {
            search.undocumented.get_or_insert(qualified);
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
                    // The crate compiles, so what it imports by name exists,
                    // even when a macro makes it.
                    if alias == first && rest.is_empty() && search.is_empty() {
                        search.undocumented = Some(target);
                    }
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
            if self.is_external(root, scope, first) {
                search.external.get_or_insert(first.to_owned());
            }
        }
        Ok(())
    }

    /// The crate that `name` is, or the standard library when it needs no
    /// import from there.
    fn crate_or_prelude(&self, name: &str, context: &Context) -> Resolution {
        let first = name.split("::").next().unwrap_or(name);
        if let Some((id, root)) = self
            .roots
            .iter()
            .find(|(_, root)| root.name == name && root.kind == "library") &&
            let Some(symbol) = self
                .symbols
                .get(&(id.clone(), name.to_owned()))
                .and_then(|symbols| symbols.first())
        {
            Resolution::Item(Target {
                id:   symbol.id.clone(),
                name: root.name.clone(),
                root: id.clone(),
                kind: symbol.kind.clone(),
            })
        } else if self.is_external(&context.root, &context.scope, name) {
            Resolution::External(name.to_owned())
        } else if PRELUDE.contains(&first) {
            Resolution::External("std".into())
        } else {
            Resolution::Missing
        }
    }

    /// Whether `name`, written in `scope`, is a crate from elsewhere: one of
    /// the toolchain, or a dependency that the repository has no source of.
    fn is_external(&self, root: &str, scope: &str, name: &str) -> bool {
        TOOLCHAIN.contains(&name) ||
            self.dependencies.contains(&(root.into(), name.into())) &&
                !self.roots.values().any(|root| root.name == name) &&
                !self.names_item(root, &format!("{scope}::{name}")) &&
                !self.imports.contains_key(&(
                    root.into(),
                    scope.into(),
                    name.into(),
                ))
    }

    fn names_item(&self, root: &str, name: &str) -> bool {
        let key = (root.to_owned(), name.to_owned());
        self.symbols.contains_key(&key) || self.undocumented.contains(&key)
    }
}

impl Search {
    fn is_empty(&self) -> bool {
        self.found.is_empty() &&
            self.undocumented.is_none() &&
            self.external.is_none()
    }
}

#[derive(Default)]
struct Search {
    // bounded: 256 lexical expansions and at most 64,000 observed
    // candidates.
    visited:      BTreeSet<(String, String, String)>,
    found:        BTreeMap<String, Target>,
    /// The first match without documentation.
    undocumented: Option<String>,
    /// The first other crate a path leads to.
    external:     Option<String>,
}
