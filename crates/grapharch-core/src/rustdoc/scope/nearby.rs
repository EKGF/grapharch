//! The items a reference may mean that names nothing where it is written.
use {
    super::{Context, Resolution, Symbols, Target},
    crate::rustdoc::Path,
    std::collections::BTreeSet,
};

/// What a repository has under a name that is not in scope.
pub enum Nearby {
    /// The only documented item it can mean, and the path to write. There is
    /// none to an item of a crate that this one does not depend on.
    One { target: Target, path: Option<String> },
    /// The first of several documented items it can mean, and their number.
    Several { names: Vec<String>, count: usize },
    /// An item without documentation.
    Undocumented(String),
    /// Nothing.
    Nowhere,
}

impl Nearby {
    /// Most candidates that are named.
    const NAMED: usize = 3;
}

/// What a reference says about the item it means.
struct Sought {
    /// The name, from the type on when there is one.
    name:    String,
    /// The modules that the item must be in.
    modules: Vec<String>, // bounded: one parsed path.
}

/// Names that match, first those with documentation.
#[derive(Default)]
struct Matches<'a> {
    // bounded: the items that share a last name.
    documented:   Vec<&'a (String, String)>,
    undocumented: Option<&'a str>,
}

impl Symbols {
    /// Find what `reference`, which resolves to nothing in `context`, can
    /// mean: an item of the same crate, or else one of the repository.
    pub fn nearby(&self, reference: &str, context: &Context) -> Nearby {
        let Some(path) = Path::parse(reference) else {
            return Nearby::Nowhere
        };
        let Some(sought) = self.sought(&path.name, context) else {
            return Nearby::Nowhere
        };
        let local =
            self.matches(&sought, &path.kind, |root| root == context.root);
        let found = if local.is_empty() {
            // Only a library has items for other crates.
            self.matches(&sought, &path.kind, |root| {
                self.roots
                    .get(root)
                    .is_some_and(|crate_| crate_.kind == "library")
            })
        } else {
            local
        };
        match found.documented.as_slice() {
            [] => {
                found.undocumented.map_or(Nearby::Nowhere, |name| {
                    Nearby::Undocumented(name.to_owned())
                })
            },
            [(root, name)] => {
                let Some(symbol) = self
                    .symbols
                    .get(&(root.clone(), name.clone()))
                    .and_then(|symbols| symbols.first())
                else {
                    return Nearby::Nowhere
                };
                let target = Target {
                    id:   symbol.id.clone(),
                    name: name.clone(),
                    root: root.clone(),
                    kind: symbol.kind.clone(),
                };
                let path = self.path_to(&target, context);
                Nearby::One { target, path }
            },
            several => {
                Nearby::Several {
                    names: several
                        .iter()
                        .take(Nearby::NAMED)
                        .map(|(_, name)| name.clone())
                        .collect(),
                    count: several.len(),
                }
            },
        }
    }

    /// What `name` says about the item: the part that tells an item from
    /// others: without the modules around it when a type is named, since a type
    /// may have moved.
    fn sought(&self, name: &str, context: &Context) -> Option<Sought> {
        let own;
        let name = if let Some(member) = name.strip_prefix("Self::") {
            let owner = context.self_type.as_deref()?;
            let owner = owner.rsplit("::").next().unwrap_or(owner);
            own = format!("{owner}::{member}");
            own.as_str()
        } else {
            name
        };
        let mut segments: Vec<_> = name.split("::").collect(); // bounded: one parsed path.
        let mut modules = Vec::new(); // bounded: one parsed path.
        if let Some(at) = segments
            .iter()
            .position(|part| part.starts_with(char::is_uppercase))
        {
            modules.extend(segments.drain(..at).map(str::to_owned));
            // From a known crate the type is told by its name, wherever it
            // is now. Any other module may be that of an unknown crate.
            if modules.first().is_some_and(|first| {
                matches!(first.as_str(), "crate" | "self" | "super") ||
                    self.roots.values().any(|root| root.name == *first)
            }) {
                modules.clear();
            }
        } else if segments.len() > 1 || self.is_crate(name) {
            // A function or module is too often named like another for its
            // path to be ignored, and a crate is no item.
            return None
        }
        Some(Sought { name: segments.join("::"), modules })
    }

    /// Whether a crate of the repository, or one it depends on, is `name`.
    fn is_crate(&self, name: &str) -> bool {
        self.roots.values().any(|root| root.name == name) ||
            self.dependencies.iter().any(|(_, crate_)| crate_ == name)
    }

    fn matches(
        &self,
        sought: &Sought,
        kind: &Option<String>,
        within: impl Fn(&str) -> bool,
    ) -> Matches<'_> {
        let name = &sought.name;
        let last = name.rsplit("::").next().unwrap_or(name);
        let end = format!("::{name}");
        let mut seen = BTreeSet::new(); // bounded: the items that share a last name.
        let mut found = Matches::default();
        for key in self.by_last.get(last).into_iter().flatten() {
            let (root, qualified) = key;
            if !within(root) ||
                !qualified.ends_with(&end) ||
                !sought.modules.iter().all(|module| {
                    qualified.split("::").any(|at| at == module)
                })
            {
                continue
            }
            let Some(symbols) = self.symbols.get(key) else {
                found.undocumented.get_or_insert(qualified);
                continue
            };
            if symbols.iter().any(|symbol| {
                kind.as_ref().is_none_or(|kind| symbol.is_a(kind))
            }) && seen.insert(qualified)
            {
                found.documented.push(key);
            }
        }
        // A plain name is that of an item of a module rather than of a member
        // that a type happens to have.
        if !name.contains("::") {
            let in_module = |(_, name): &&(String, String)| {
                name.rsplit("::")
                    .nth(1)
                    .is_none_or(|owner| !owner.starts_with(char::is_uppercase))
            };
            if found.documented.iter().any(&in_module) {
                found.documented.retain(|key| in_module(key));
            }
        }
        found
    }

    /// The shortest path that names `target` in `context`: from the root of
    /// its crate when that re-exports it.
    fn path_to(&self, target: &Target, context: &Context) -> Option<String> {
        let (krate, rest) =
            target.name.split_once("::").unwrap_or((&target.name, ""));
        let krate = if target.root == context.root {
            "crate"
        } else if self
            .dependencies
            .contains(&(context.root.clone(), krate.to_owned()))
        {
            krate
        } else {
            return None
        };
        let mut start = rest;
        // A member keeps the type before it.
        while let Some((module, tail)) = start.split_once("::") &&
            module.starts_with(char::is_lowercase)
        {
            start = tail;
        }
        let short = format!("{krate}::{start}");
        Some(match self.resolve(&short, context) {
            Ok(Resolution::Item(found)) if found.id == target.id => short,
            _ => format!("{krate}::{rest}"),
        })
    }
}

impl Matches<'_> {
    fn is_empty(&self) -> bool {
        self.documented.is_empty() && self.undocumented.is_none()
    }
}
