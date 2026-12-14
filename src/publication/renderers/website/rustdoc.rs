//! Resolve Rustdoc names against selected Code pages and retained lexical
//! imports.
mod read;
use {
    super::catalog::{Catalog, Page},
    crate::publication::{
        core::reference::{Classification, ReferenceKind},
        renderers::engine::model::Plan,
    },
    anyhow::Result,
    std::collections::BTreeMap,
};
#[derive(Default)]
pub(super) struct Index {
    // bounded: MAX_PAGES selected Rust symbols and REFERENCE_INDEX_BYTES
    // metadata.
    names: crate::publication::core::rustdoc::scope::Symbols,
    pages: BTreeMap<String, Context>,
    roots: Vec<Root>,
    bytes: usize,
    count: usize,
}
struct Root {
    id:        String,
    name:      String,
    directory: String,
    kind:      String,
}
use crate::publication::core::rustdoc::scope::Context;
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
            root:      root.id.clone(),
            scope:     root.name.clone(),
            self_type: None,
        })
    }

    pub(super) fn classify(
        &self,
        reference: &str,
        page: &Page,
        catalog: &Catalog,
    ) -> Classification {
        let (reference, source) = if let Some((reference, scope)) =
            reference.split_once("?scope=")
        {
            let Ok(scope) =
                percent_encoding::percent_decode_str(scope).decode_utf8()
            else {
                return Classification::broken("invalid Rustdoc scope encoding")
            };
            let Some(source) = catalog
                .routes
                .get(scope.as_ref())
                .and_then(|id| catalog.pages.get(id))
            else {
                return Classification::broken(format!(
                    "Rustdoc scope is outside this publication: {scope}"
                ))
            };
            (reference, source)
        } else {
            (reference, page)
        };
        let Some(context) = self.context(source) else {
            return Classification::broken(format!(
                "Rustdoc reference {reference} has no unambiguous Rust crate \
                 context"
            ));
        };
        match self.names.resolve(reference, &context).and_then(|target| {
            target.map(|target| target.id).ok_or_else(|| {
                anyhow::anyhow!(
                    "unresolved Rustdoc reference {reference} in {}",
                    context.scope
                )
            })
        }) {
            Ok(id) => {
                let Some(target) = catalog.pages.get(&id) else {
                    return Classification::broken(format!(
                        "Rustdoc target is outside this publication: \
                         {reference}"
                    ));
                };
                let href = if target.id == page.id {
                    "#".into()
                } else {
                    format!(
                        "{}{}",
                        "../".repeat(page.route.matches('/').count()),
                        target.route
                    )
                };
                Classification::new(ReferenceKind::Page, href)
            },
            Err(error) => Classification::broken(error.to_string()),
        }
    }
}
