//! Bounded lexical Rust names shared by collection and publication resolution.
mod external;
mod kinds;
mod lookup;
mod nearby;
pub use {external::ExternalItem, nearby::Nearby};
#[cfg(test)]
mod tests;
use {
    anyhow::{Result, ensure},
    std::collections::{BTreeMap, BTreeSet},
};
#[derive(Default)]
pub struct Symbols {
    // bounded: at most ENTRIES observations and BYTES of metadata.
    roots:        BTreeMap<String, Root>,
    symbols:      BTreeMap<(String, String), Vec<Symbol>>,
    imports:      BTreeMap<(String, String, String), Vec<String>>,
    /// Names that exist without documentation, such as private items.
    undocumented: BTreeSet<(String, String)>,
    /// The crates each crate depends on, as its source names them.
    dependencies: BTreeSet<(String, String)>,
    /// The modules that include code which is not read.
    including:    BTreeSet<(String, String)>,
    /// The path each type alias stands for, as written beside it.
    aliases:      BTreeMap<(String, String), String>,
    /// The crate and name of every item, by the last segment of its name.
    by_last:      BTreeMap<String, BTreeSet<(String, String)>>,
    count:        usize,
    bytes:        usize,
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
    pub kind: String,
}
/// What a reference names.
pub enum Resolution {
    /// A documented item.
    Item(Target),
    /// An item of this qualified name that exists without documentation,
    /// because it is not public or a macro or trait implementation makes it.
    Undocumented(String),
    /// An item of another crate, which is no part of the repository.
    External(ExternalItem),
    /// Both a type and a value of one name, which rustdoc tells apart only by
    /// a disambiguator such as `fn@`.
    Ambiguous(Vec<Target>),
    /// Unknown, because more imports lead on than are followed.
    Unsettled,
    /// Nothing that is known.
    Missing,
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
    /// Most names kept without documentation. A link to one beyond them is
    /// reported as if its item did not exist.
    pub const UNDOCUMENTED: usize = 262_144;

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
        self.last(&root, &name);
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

    /// Note that `name` can be found by its last segment.
    fn last(&mut self, root: &str, name: &str) {
        if let Some((_, last)) = name.rsplit_once("::") {
            self.by_last
                .entry(last.to_owned())
                .or_default()
                .insert((root.to_owned(), name.to_owned()));
        }
    }

    /// Note that the module `name` includes code which is not read, so that
    /// what is not found in it may still exist.
    pub fn includes(&mut self, root: &str, name: &str) {
        self.including.insert((root.to_owned(), name.to_owned()));
    }

    /// Note that the type alias `name` stands for the type at `path`, as
    /// written in the module of the alias.
    pub fn alias(&mut self, root: &str, name: &str, path: &str) -> Result<()> {
        self.row()?;
        self.account(root.len() + name.len() + path.len())?;
        self.aliases.insert(
            (root.to_owned(), name.to_owned()),
            path.to_owned(),
        );
        Ok(())
    }

    /// Note that the crate `root` depends on the crate it calls `name`.
    pub fn dependency(&mut self, root: &str, name: &str) -> Result<()> {
        self.row()?;
        self.account(root.len() + name.len())?;
        self.dependencies.insert((root.to_owned(), name.to_owned()));
        Ok(())
    }

    /// Note that the crate `root` has an item `name` that is not documented,
    /// and whether there was room to.
    pub fn undocumented(&mut self, root: &str, name: &str) -> bool {
        let bytes = root.len() + name.len();
        if self.undocumented.len() >= Self::UNDOCUMENTED ||
            self.bytes + bytes > Self::BYTES / 2
        {
            return false
        }
        let new = self.undocumented.insert((root.to_owned(), name.to_owned()));
        if new {
            self.bytes += bytes;
            self.last(root, name);
        }
        new
    }
}
