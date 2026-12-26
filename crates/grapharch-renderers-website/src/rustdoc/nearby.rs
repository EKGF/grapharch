//! What a link shows that names nothing where it is written.
use {super::*, grapharch_core::rustdoc::scope::Nearby};

impl Index {
    /// Whether exactly one documented item can be meant by `reference`.
    pub(super) fn is_near(&self, reference: &str, context: &Context) -> bool {
        matches!(
            self.names.nearby(reference, context),
            Nearby::One { .. }
        )
    }

    /// Classify `reference`, which resolves to nothing in `context`.
    pub(super) fn missing(
        &self,
        reference: &str,
        context: &Context,
        page: &Page,
        catalog: &Catalog,
    ) -> Classification {
        let scope = &context.scope;
        // Rustdoc reads no tests, so it reports no link in them. Nor does it
        // read pages, in which a name may be written without a path.
        let checked =
            !self.tests.contains(&(context.root.clone(), scope.clone())) &&
                (self.pages.contains_key(page.id.as_str()) ||
                    self.included.contains(&page.source));
        match self.names.nearby(reference, context) {
            Nearby::One { target, path } => {
                match self.href(&target, page, catalog) {
                    Some(href) if checked => {
                        let advice = match path {
                            Some(path) => format!(": write [`{path}`]"),
                            None => {
                                ", as this crate does not depend on that of \
                                 the item"
                                    .to_owned()
                            },
                        };
                        Classification::out_of_scope(
                            format!(
                                "{reference} is not in scope in {scope}; \
                                 linked to {}, but rustdoc does not resolve \
                                 this{advice}",
                                target.name
                            ),
                            Some(href),
                        )
                    },
                    Some(href) => {
                        Classification::new(ReferenceKind::Page, href)
                    },
                    None => {
                        Classification::undocumented(format!(
                            "{} has no page in this publication",
                            target.name
                        ))
                    },
                }
            },
            _ if !checked && self.is_page_of_code(page) => {
                Classification::undocumented(format!(
                    "{reference} names nothing known in {scope}, which only \
                     tests have"
                ))
            },
            Nearby::Several { names, count } => {
                let mut names = names
                    .iter()
                    .map(|name| format!("[`{name}`]"))
                    .collect::<Vec<_>>(); // bounded: the names of Nearby.
                if count > names.len() {
                    names.push(format!("{} others", count - names.len()));
                }
                Classification::out_of_scope(
                    format!(
                        "{reference} is not in scope in {scope}, and may be \
                         any of {}; the link is rendered as text",
                        names.join(", ")
                    ),
                    None,
                )
            },
            Nearby::Undocumented(name) => {
                Classification::out_of_scope(
                    format!(
                        "{reference} is not in scope in {scope}; {name} \
                         exists, but has no page. The link is rendered as text"
                    ),
                    None,
                )
            },
            Nearby::Nowhere if self.partial.contains(&context.root) => {
                Classification::undocumented(format!(
                    "{reference} in {scope} is not known: the repository has \
                     more names than are kept"
                ))
            },
            Nearby::Nowhere => {
                Classification::broken(format!(
                    "unresolved Rustdoc reference {reference} in {scope}"
                ))
            },
        }
    }

    fn is_page_of_code(&self, page: &Page) -> bool {
        self.pages.contains_key(page.id.as_str())
    }
}

/// Classify `reference`, which names each of `targets`.
pub(super) fn ambiguous(
    reference: &str,
    scope: &str,
    targets: &[Target],
) -> Classification {
    let path = reference
        .rsplit('@')
        .next()
        .unwrap_or(reference)
        .trim_end_matches("()");
    let (what, how): (Vec<_>, Vec<_>) = targets
        .iter()
        .map(|target| {
            let kind = match target.kind.as_str() {
                "function" | "method" => "fn",
                "module" => "mod",
                "constant" | "associated constant" => "const",
                "type alias" => "tyalias",
                kind => kind,
            };
            (
                format!("the {} {}", target.kind, target.name),
                format!("[`{kind}@{path}`]"),
            )
        })
        .unzip(); // bounded: one target of each namespace.
    Classification::out_of_scope(
        format!(
            "ambiguous Rustdoc reference {reference} in {scope}: it is {}; \
             write {}. The link is rendered as text",
            what.join(" and "),
            how.join(" or ")
        ),
        None,
    )
}
