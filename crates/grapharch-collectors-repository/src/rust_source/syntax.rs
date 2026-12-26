//! Rust text is parsed locally. AST values are converted to owned observations
//! before the collector performs asynchronous I/O.
mod associated;
mod imports;
mod macros;
mod undocumented;
pub(super) use undocumented::Undocumented;
use {
    anyhow::{Result, ensure},
    quote::ToTokens,
    std::{collections::BTreeSet, path::PathBuf},
    syn::{
        AttrStyle,
        Attribute,
        Expr,
        Item,
        Lit,
        Meta,
        Visibility,
        ext::IdentExt,
        spanned::Spanned,
    },
};

const MAX_INLINE_DEPTH: usize = 48;

pub(super) struct Syntax {
    pub(super) doc:          String,
    /// The files included as documentation, as the source names them.
    pub(super) includes:     Vec<PathBuf>, // bounded by the input file size.
    pub(super) items:        Vec<ItemFact>, // bounded by the input file size.
    pub(super) undocumented: Vec<Undocumented>, /* bounded by the input file
                                             * size. */
}

pub(super) struct ItemFact {
    pub(super) name:        String,
    pub(super) kind:        &'static str,
    pub(super) line:        u32,
    pub(super) column:      u32,
    pub(super) visibility:  String,
    pub(super) doc:         String,
    /// Whether the comment starts before the item and not in its body, so
    /// that it sees the names around the item.
    pub(super) doc_outside: bool,
    pub(super) conditions:  Vec<String>, // bounded by the input file size.
    pub(super) signature:   String,
    /// The path a type alias stands for, as written.
    pub(super) alias_of:    Option<String>,
    pub(super) module:      Option<ModuleContent>,
    pub(super) members:     Vec<ItemFact>, /* bounded by the parsed source
                                            * file. */
}

pub(super) enum ModuleContent {
    Inline {
        path:         Option<PathBuf>,
        items:        Vec<ItemFact>, // bounded by the input file size.
        undocumented: Vec<Undocumented>, // bounded by the input file size.
    },
    External(Option<PathBuf>),
}

impl Syntax {
    pub(super) fn parse(text: &str) -> Result<Self> {
        let file = syn::parse_file(text)?;
        Ok(Self {
            doc:          docs(&file.attrs),
            includes:     includes(&file.attrs),
            items:        read_items(&file.items, 0)?,
            undocumented: Undocumented::read(&file.items),
        })
    }
}

impl ItemFact {
    fn new(
        name: String,
        kind: &'static str,
        location: impl Spanned,
        visibility: &Visibility,
        attrs: &[Attribute],
        signature: String,
    ) -> Self {
        let start = location.span().start();
        Self {
            name,
            kind,
            line: start.line as u32,
            column: start.column as u32 + 1,
            visibility: match visibility {
                Visibility::Inherited => "private".into(),
                other => other.to_token_stream().to_string(),
            },
            doc: docs(attrs),
            doc_outside: attrs
                .iter()
                .find(|attr| attr.path().is_ident("doc"))
                .is_some_and(|attr| matches!(attr.style, AttrStyle::Outer)),
            conditions: attrs
                .iter()
                .filter(|attr| {
                    attr.path().is_ident("cfg") ||
                        attr.path().is_ident("cfg_attr")
                })
                .map(|attr| attr.meta.to_token_stream().to_string())
                .collect(),
            signature,
            alias_of: None,
            module: None,
            members: Vec::new(),
        }
    }
}

impl ItemFact {
    /// Whether the item exists only in the tests of its crate, which no
    /// documentation can name.
    pub(super) fn is_test(&self) -> bool {
        self.conditions
            .iter()
            .any(|condition| grapharch_core::rustdoc::is_test_only(condition))
    }

    /// The text this item holds, with that of its members.
    pub(super) fn bytes(&self) -> usize {
        self.name.len() +
            self.signature.len() +
            self.doc.len() +
            self.visibility.len() +
            self.conditions.iter().map(String::len).sum::<usize>() +
            self.members.iter().map(Self::bytes).sum::<usize>()
    }
}

fn read_items(items: &[Item], depth: usize) -> Result<Vec<ItemFact>> {
    ensure!(
        depth <= MAX_INLINE_DEPTH,
        "Rust inline module nesting exceeds {MAX_INLINE_DEPTH}"
    );
    let mut facts = Vec::new(); // bounded by the input file size.
    for item in items {
        if let Item::Use(import) = item {
            imports::read(import, &import.tree, "", &mut facts, 0)?;
        } else if let Item::Verbatim(tokens) = item {
            imports::read_verbatim(tokens, &mut facts)?;
        } else if let Item::Mod(module) = item {
            let path =
                attr_string(&module.attrs, "path").next().map(PathBuf::from);
            let name = module.ident.unraw().to_string();
            let signature = format!("mod {}", module.ident);
            let mut fact = ItemFact::new(
                name,
                "module",
                module.mod_token,
                &module.vis,
                &module.attrs,
                signature,
            );
            fact.module = Some(match &module.content {
                Some((_, body)) => {
                    ModuleContent::Inline {
                        path,
                        items: read_items(body, depth + 1)?,
                        undocumented: Undocumented::read(body),
                    }
                },
                None => ModuleContent::External(path),
            });
            facts.push(fact);
        } else if let Some(fact) = declaration(item) {
            facts.push(fact);
        }
    }
    associated::attach(items, &mut facts);
    Ok(facts)
}

fn declaration(item: &Item) -> Option<ItemFact> {
    let (name, kind, visibility, attrs, signature) = match item {
        Item::Const(item) => {
            (
                &item.ident,
                "constant",
                &item.vis,
                &item.attrs,
                format!(
                    "const {}: {}",
                    item.ident,
                    item.ty.to_token_stream()
                ),
            )
        },
        Item::Enum(item) => {
            (
                &item.ident,
                "enum",
                &item.vis,
                &item.attrs,
                type_signature("enum", &item.ident, &item.generics),
            )
        },
        Item::Fn(item) => {
            (
                &item.sig.ident,
                "function",
                &item.vis,
                &item.attrs,
                item.sig.to_token_stream().to_string(),
            )
        },
        Item::Static(item) => {
            (
                &item.ident,
                "static",
                &item.vis,
                &item.attrs,
                format!(
                    "static {}: {}",
                    item.ident,
                    item.ty.to_token_stream()
                ),
            )
        },
        Item::Struct(item) => {
            (
                &item.ident,
                "struct",
                &item.vis,
                &item.attrs,
                type_signature("struct", &item.ident, &item.generics),
            )
        },
        Item::Trait(item) => {
            (
                &item.ident,
                "trait",
                &item.vis,
                &item.attrs,
                type_signature("trait", &item.ident, &item.generics),
            )
        },
        Item::Type(item) => {
            (
                &item.ident,
                "type alias",
                &item.vis,
                &item.attrs,
                type_signature("type", &item.ident, &item.generics),
            )
        },
        Item::Union(item) => {
            (
                &item.ident,
                "union",
                &item.vis,
                &item.attrs,
                type_signature("union", &item.ident, &item.generics),
            )
        },
        _ => return None,
    };
    matches!(visibility, Visibility::Public(_)).then(|| {
        let mut fact = ItemFact::new(
            name.unraw().to_string(),
            kind,
            name,
            visibility,
            attrs,
            signature,
        );
        if let Item::Type(alias) = item {
            fact.alias_of = type_path(&alias.ty);
        }
        fact
    })
}

/// The path of the type `of`, without its generic arguments, when it has
/// one.
fn type_path(of: &syn::Type) -> Option<String> {
    let syn::Type::Path(of) = of else { return None };
    if of.qself.is_some() {
        return None
    }
    Some(
        of.path
            .segments
            .iter()
            .map(|segment| segment.ident.unraw().to_string())
            .collect::<Vec<_>>() // bounded by the parsed type.
            .join("::"),
    )
}

fn type_signature(
    kind: &str,
    name: &syn::Ident,
    generics: &syn::Generics,
) -> String {
    format!(
        "{kind} {name}{}{}",
        generics.to_token_stream(),
        generics
            .where_clause
            .iter()
            .map(|clause| format!(" {}", clause.to_token_stream()))
            .collect::<String>()
    )
}

fn docs(attrs: &[Attribute]) -> String {
    let mut result = String::new(); // bounded by the input file size.
    for line in attr_string(attrs, "doc") {
        if !result.is_empty() {
            result.push('\n');
        }
        result.push_str(line.strip_prefix(' ').unwrap_or(&line));
    }
    result
}

/// The files that `#![doc = include_str!("…")]` attributes name.
fn includes(attrs: &[Attribute]) -> Vec<PathBuf> {
    attrs
        .iter()
        .filter_map(|attr| {
            let Meta::NameValue(meta) = &attr.meta else {
                return None
            };
            let Expr::Macro(included) = &meta.value else {
                return None
            };
            if !meta.path.is_ident("doc") ||
                !included.mac.path.is_ident("include_str")
            {
                return None
            }
            let path: syn::LitStr = included.mac.parse_body().ok()?;
            Some(path.value().into())
        })
        .collect() // bounded by the input file size.
}

fn attr_string<'a>(
    attrs: &'a [Attribute],
    name: &'a str,
) -> impl Iterator<Item = String> + 'a {
    attrs.iter().filter_map(move |attr| {
        let Meta::NameValue(meta) = &attr.meta else {
            return None
        };
        if !meta.path.is_ident(name) {
            return None;
        }
        let Expr::Lit(expr) = &meta.value else {
            return None
        };
        let Lit::Str(value) = &expr.lit else {
            return None
        };
        Some(value.value())
    })
}
