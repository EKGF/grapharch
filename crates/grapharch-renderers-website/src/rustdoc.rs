//! Resolve Rustdoc names against selected Code pages and retained lexical
//! imports.
mod nearby;
mod read;
use {
    super::{
        catalog::{Catalog, Page},
        reference_lookup::PageLookup,
    },
    anyhow::Result,
    grapharch_core::{
        reference::{Classification, ReferenceKind},
        rustdoc::Written,
    },
    grapharch_render_engine::model::Plan,
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
    url::Url,
};
#[derive(Default)]
pub(super) struct Index {
    // bounded: the entries and bytes of Symbols.
    names:        grapharch_core::rustdoc::scope::Symbols,
    /// What the comment on each page sees.
    pages:        BTreeMap<String, Context>,
    /// What the comment of each item sees that shares a page.
    sections:     BTreeMap<String, Context>,
    /// Where each item is documented.
    places:       BTreeMap<String, Place>,
    /// The files that crates include as their documentation.
    included:     BTreeSet<String>, // bounded: the files the collector reads.
    roots:        Vec<Root>,
    /// The scopes that only the tests of a crate have.
    tests:        BTreeSet<(String, String)>, /* bounded: the entries of
                                               * Symbols. */
    /// The crates of which not every name is known.
    partial:      BTreeSet<String>, // bounded: collected crate roots.
    /// The documentation of the crates each crate depends on.
    // bounded: the dependencies the collector states.
    dependencies: BTreeMap<(String, String), Url>,
    bytes:        usize,
    count:        usize,
    imports:      usize,
}
/// The page of an item, and its heading there when it shares the page.
struct Place {
    page:   String,
    anchor: Option<String>,
}
struct Root {
    id:        NamedNode,
    name:      String,
    directory: String,
    kind:      String,
}
use grapharch_core::rustdoc::scope::{Context, Resolution, Target};
impl Index {
    pub(super) fn enabled(&self, page: &Page) -> bool {
        self.pages.contains_key(page.id.as_str()) ||
            self.roots
                .iter()
                .any(|root| page.source.starts_with(&root.directory))
    }

    fn context(&self, page: &Page) -> Option<Context> {
        if let Some(context) = self.pages.get(page.id.as_str()) {
            return Some(context.clone());
        }
        let directory = self
            .roots
            .iter()
            .filter(|root| page.source.starts_with(&root.directory))
            .map(|root| root.directory.len())
            .max()?;
        let candidates: Vec<_> = self
            .roots
            .iter()
            .filter(|root| {
                root.directory.len() == directory &&
                    page.source.starts_with(&root.directory)
            })
            .collect(); // bounded: collected crate roots.
        let libraries: Vec<_> = candidates
            .iter()
            .filter(|root| root.kind == "library")
            .copied()
            .collect(); // bounded: collected crate roots.
        let root = match libraries.as_slice() {
            [root] => *root,
            [] => {
                match candidates.as_slice() {
                    [root] => *root,
                    _ => return None,
                }
            },
            _ => return None,
        };
        Some(Context {
            root:      root.id.to_string(),
            scope:     root.name.clone(),
            self_type: None,
        })
    }

    /// Whether what `page` says as `written` is a link to a Rust item.
    ///
    /// A file that a crate includes as its documentation is read as rustdoc
    /// reads it. In any other page, brackets are ordinary text unless they
    /// name an item, and a word is first the address of a page.
    pub(super) fn links(
        &self,
        written: Written<'_>,
        page: &Page,
        catalog: &Catalog,
    ) -> bool {
        let documentation = self.included.contains(&page.source);
        if written.is_certain() &&
            (documentation || matches!(written, Written::Destination(_)))
        {
            return true
        }
        let names = self.names(written, page);
        match written {
            Written::Shortcut(_) => names,
            Written::Destination(path) => {
                names &&
                    (documentation ||
                        !PageLookup { page, catalog }.is_page(path))
            },
        }
    }

    /// Whether `written` names one thing on `page`, or can only mean one.
    ///
    /// A plain word in brackets is too often prose to look further than the
    /// items of the crate itself.
    fn names(&self, written: Written<'_>, page: &Page) -> bool {
        let deliberate =
            written.is_certain() || matches!(written, Written::Destination(_));
        self.context(page).is_some_and(|context| {
            match self.names.resolve(written.path(), &context) {
                Ok(Resolution::Item(_)) => true,
                Ok(Resolution::Missing) => {
                    deliberate && self.is_near(written.path(), &context)
                },
                Ok(Resolution::Ambiguous(_)) => false,
                _ => deliberate,
            }
        })
    }

    pub(super) fn classify(
        &self,
        reference: &str,
        page: &Page,
        catalog: &Catalog,
    ) -> Classification {
        let (reference, context) = if let Some((reference, scope)) =
            reference.split_once("?scope=")
        {
            let Ok(scope) =
                percent_encoding::percent_decode_str(scope).decode_utf8()
            else {
                return Classification::broken("invalid Rustdoc scope encoding")
            };
            let context = match self.sections.get(scope.as_ref()) {
                Some(context) => Some(context.clone()),
                None => {
                    let Some(source) = catalog
                        .routes
                        .get(scope.as_ref())
                        .and_then(|id| catalog.pages.get(id))
                    else {
                        return Classification::broken(format!(
                            "Rustdoc scope is outside this publication: \
                             {scope}"
                        ))
                    };
                    self.context(source)
                },
            };
            (reference, context)
        } else {
            (reference, self.context(page))
        };
        let Some(context) = context else {
            return Classification::broken(format!(
                "Rustdoc reference {reference} has no unambiguous Rust crate \
                 context"
            ));
        };
        match self.names.resolve(reference, &context) {
            Ok(Resolution::Item(target)) => {
                match self.href(&target, page, catalog) {
                    Some(href) => {
                        Classification::new(ReferenceKind::Page, href)
                    },
                    None => {
                        Classification::broken(format!(
                            "Rustdoc target is outside this publication: \
                             {reference}"
                        ))
                    },
                }
            },
            Ok(Resolution::Undocumented(_)) => {
                Classification::undocumented(format!(
                    "{reference} in {} has no page: it is not public, or a \
                     macro or trait implementation makes it",
                    context.scope
                ))
            },
            Ok(Resolution::External(item)) => {
                let documentation = self
                    .dependencies
                    .get(&(item.root().to_owned(), item.krate().to_owned()));
                match item.page(documentation) {
                    Some(page) => {
                        Classification::new(ReferenceKind::External, page)
                    },
                    None => {
                        Classification::undocumented(format!(
                            "{reference} in {} has no page: it belongs to the \
                             crate {}",
                            context.scope,
                            item.krate()
                        ))
                    },
                }
            },
            Ok(Resolution::Ambiguous(targets)) => {
                nearby::ambiguous(reference, &context.scope, &targets)
            },
            Ok(Resolution::Unsettled) => {
                Classification::undocumented(format!(
                    "{reference} in {} is not looked up completely: it leads \
                     to more than {} imports",
                    context.scope,
                    grapharch_core::rustdoc::scope::Symbols::EXPANSIONS
                ))
            },
            Ok(Resolution::Missing) => {
                self.missing(reference, &context, page, catalog)
            },
            Err(error) => Classification::broken(error.to_string()),
        }
    }

    /// The address of the item `target` from `page`, if it is documented.
    fn href(
        &self,
        target: &Target,
        page: &Page,
        catalog: &Catalog,
    ) -> Option<String> {
        let place = self.places.get(&target.id)?;
        let target = catalog.pages.get(&place.page)?;
        let anchor = place.anchor.as_ref().map(|anchor| format!("#{anchor}"));
        Some(
            if target.id == page.id {
                anchor.unwrap_or_else(|| "#".into())
            } else {
                format!(
                    "{}{}{}",
                    "../".repeat(page.route.matches('/').count()),
                    target.route,
                    anchor.unwrap_or_default()
                )
            },
        )
    }
}
