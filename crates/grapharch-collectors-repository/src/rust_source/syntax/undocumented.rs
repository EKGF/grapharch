//! Names of items that have no documentation of their own: private ones,
//! macros, and members that a trait implementation or a derive adds. Links to
//! them are told from links to nothing.
use super::*;

/// The members that the derives of the standard library add to a type.
const DERIVED: [(&str, &str); 7] = [
    ("Clone", "clone"),
    ("Debug", "fmt"),
    ("Default", "default"),
    ("Hash", "hash"),
    ("Ord", "cmp"),
    ("PartialEq", "eq"),
    ("PartialOrd", "partial_cmp"),
];

/// Names beneath one owner in a module.
#[derive(Default)]
pub(in crate::rust_source) struct Undocumented {
    /// The type an implementation is for, as written there, or nothing for
    /// the module itself.
    pub(in crate::rust_source) owner:    Option<String>,
    /// Paths beneath the owner, such as `Store` and `Store::open`.
    pub(in crate::rust_source) names:    Vec<String>, /* bounded by the
                                                       * parsed source file. */
    /// Public members, undocumented only if their owner is.
    pub(in crate::rust_source) public:   Vec<String>, /* bounded by the
                                                       * parsed source file. */
    /// Items a macro makes, whose members no source shows.
    pub(in crate::rust_source) made:     BTreeSet<String>, /* bounded by the
                                                            * parsed source
                                                            * file. */
    /// Whether the module includes code from elsewhere, such as what a build
    /// script writes.
    pub(in crate::rust_source) included: bool,
    /// The private type aliases, each with the path it stands for.
    pub(in crate::rust_source) aliases:  Vec<(String, String)>, /* bounded by
                                                                 * the parsed
                                                                 * source
                                                                 * file. */
}

impl Undocumented {
    /// The names among `items`, the declarations of one module.
    pub(super) fn read(items: &[Item]) -> Vec<Self> {
        let mut own = Self::default();
        let mut all = Vec::new(); // bounded by the parsed source file.
        for item in items {
            match item {
                Item::Impl(block) => all.extend(Self::implementation(block)),
                _ => own.declaration(item),
            }
        }
        all.push(own);
        all.retain(|one| one.included || one.len() > 0);
        all
    }

    pub(in crate::rust_source) fn len(&self) -> usize {
        self.names.len() +
            self.public.len() +
            self.made.len() +
            self.aliases.len()
    }

    fn add(&mut self, owner: Option<&syn::Ident>, name: &syn::Ident) {
        let name = name.unraw();
        self.names.push(match owner {
            Some(owner) => format!("{}::{name}", owner.unraw()),
            None => name.to_string(),
        });
    }

    fn declaration(&mut self, item: &Item) {
        let (name, visibility) = match item {
            Item::Const(item) => (&item.ident, &item.vis),
            Item::Enum(item) => (&item.ident, &item.vis),
            Item::Fn(item) if !is_test(&item.attrs) => {
                (&item.sig.ident, &item.vis)
            },
            Item::Static(item) => (&item.ident, &item.vis),
            Item::Struct(item) => (&item.ident, &item.vis),
            Item::Trait(item) => (&item.ident, &item.vis),
            Item::Type(item) => (&item.ident, &item.vis),
            Item::Union(item) => (&item.ident, &item.vis),
            Item::Macro(item) => {
                match &item.ident {
                    Some(name) => self.add(None, name),
                    None if item.mac.path.is_ident("include") => {
                        self.included = true
                    },
                    None => macros::made(&item.mac.tokens, &mut self.made),
                }
                return
            },
            _ => return,
        };
        let public = matches!(visibility, Visibility::Public(_));
        if !public {
            self.add(None, name);
        }
        match item {
            Item::Type(item) if !public => {
                if let Some(path) = type_path(&item.ty) {
                    self.aliases.push((name.unraw().to_string(), path));
                }
            },
            Item::Enum(item) => {
                self.derives(name, &item.attrs);
                if !public {
                    for variant in &item.variants {
                        self.add(Some(name), &variant.ident);
                    }
                }
            },
            Item::Struct(item) => {
                self.derives(name, &item.attrs);
                for field in &item.fields {
                    if let Some(field_name) = &field.ident &&
                        !(public &&
                            matches!(field.vis, Visibility::Public(_)))
                    {
                        self.add(Some(name), field_name);
                    }
                }
            },
            Item::Trait(item) if !public => {
                for member in &item.items {
                    match member {
                        syn::TraitItem::Const(member) => {
                            self.add(Some(name), &member.ident)
                        },
                        syn::TraitItem::Fn(member) => {
                            self.add(Some(name), &member.sig.ident)
                        },
                        syn::TraitItem::Type(member) => {
                            self.add(Some(name), &member.ident)
                        },
                        _ => {},
                    }
                }
            },
            _ => {},
        }
    }

    fn derives(&mut self, owner: &syn::Ident, attrs: &[Attribute]) {
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("derive")) {
            // A derive that cannot be read adds no names.
            let _ = attr.parse_nested_meta(|meta| {
                let derived = meta.path.segments.last();
                for (derive, member) in DERIVED {
                    if derived.is_some_and(|last| last.ident == derive) {
                        self.names.push(format!("{}::{member}", owner.unraw()));
                    }
                }
                Ok(())
            });
        }
    }

    /// The members of `block`; those of a trait are written without a
    /// visibility.
    fn implementation(block: &syn::ItemImpl) -> Option<Self> {
        let mut found = Self {
            owner: Some(type_path(&block.self_ty)?),
            ..Self::default()
        };
        for member in &block.items {
            let (name, visibility) = match member {
                syn::ImplItem::Const(member) => (&member.ident, &member.vis),
                syn::ImplItem::Fn(member) => (&member.sig.ident, &member.vis),
                syn::ImplItem::Type(member) => (&member.ident, &member.vis),
                _ => continue,
            };
            let names = if matches!(visibility, Visibility::Public(_)) {
                &mut found.public
            } else {
                &mut found.names
            };
            names.push(name.unraw().to_string());
        }
        Some(found)
    }
}

/// Whether `attrs` make a function a test, which no documentation can name.
fn is_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|last| last.ident == "test")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_what_has_no_documentation() -> Result<()> {
        let file = syn::parse_file(
            "#[derive(Clone, std::fmt::Debug)] pub struct Berth { pub length: \
             u32, depth: u32 }
             enum Tide { High, Low }
             pub(crate) fn moor() {}
             pub fn sail() {}
             #[tokio::test] async fn floats() {}
             macro_rules! knot { () => {} }
             impl From<u32> for harbour::Berth { fn from(_: u32) -> Self { \
             todo!() } }
             impl Tide { pub fn turn() {} fn wait() {} }
             impl Trait for &str { fn skipped() {} }",
        )?;
        let found = Undocumented::read(&file.items);
        let [conversion, tide, own] = found.as_slice() else {
            panic!("two implementations and the module")
        };
        assert_eq!(
            conversion.owner.as_deref(),
            Some("harbour::Berth")
        );
        assert_eq!(conversion.names, ["from"]);
        assert_eq!(tide.names, ["wait"]);
        assert_eq!(tide.public, ["turn"]);
        assert_eq!(own.owner, None);
        assert_eq!(own.names, [
            "Berth::clone",
            "Berth::fmt",
            "Berth::depth",
            "Tide",
            "Tide::High",
            "Tide::Low",
            "moor",
            "knot",
        ]);
        Ok(())
    }
}
