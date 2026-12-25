//! State the names of a crate that have no documentation of their own, once
//! every type that has any is known. Only names that a source comment links to
//! are stated: what else a crate keeps private is not published.
use {
    super::{syntax::Undocumented, *},
    grapharch_core::rustdoc::scope::{Context, Resolution},
};

pub(super) struct Pending {
    root:  String,
    scope: String,
    names: Undocumented,
}

impl Scan<'_> {
    /// Keep the `names` of the module `scope`. Beyond the limit of a crate's
    /// names they are left out, so that documentation never is: a link to one
    /// of them is then reported as if it named nothing.
    pub(super) fn defer_undocumented(
        &mut self,
        scope: &str,
        names: Vec<Undocumented>,
    ) {
        let Some(root) = &self.active_root else {
            return
        };
        for names in names {
            if self.unlisted + names.len() > Symbols::UNDOCUMENTED {
                return
            }
            self.unlisted += names.len();
            self.undocumented.push(Pending {
                root: root.clone(),
                scope: scope.into(),
                names,
            });
        }
    }

    /// Note the names that the comment `doc` links to.
    pub(super) fn link(&mut self, doc: &str) {
        for name in grapharch_core::rustdoc::linked_names(doc) {
            if self.linked.len() < Symbols::UNDOCUMENTED {
                self.linked.insert(name);
            }
        }
    }

    pub(super) async fn undocumented(&mut self) -> Result<()> {
        let mut pending = std::mem::take(&mut self.undocumented);
        // The types of a module precede what is implemented for them.
        pending.sort_by_key(|pending| pending.names.owner.is_some());
        for Pending { root, scope, names } in pending {
            let (owner, documented) = match &names.owner {
                None => (scope, true),
                Some(owner) => {
                    let context =
                        Context { root: root.clone(), scope, self_type: None };
                    // An ambiguous owner is reported where its methods are.
                    match self.names.resolve(owner, &context) {
                        Ok(Resolution::Item(owner)) if owner.root == root => {
                            (owner.name, true)
                        },
                        Ok(Resolution::Undocumented(owner))
                            if owner.split("::").next() ==
                                context.scope.split("::").next() =>
                        {
                            (owner, false)
                        },
                        _ => continue,
                    }
                },
            };
            let module = NamedNode::new(root.trim_matches(['<', '>']))?;
            let public = names.public.into_iter().filter(|_| !documented);
            for name in names.names.into_iter().chain(public) {
                let linked = name
                    .rsplit("::")
                    .next()
                    .is_some_and(|last| self.linked.contains(last));
                let name = format!("{owner}::{name}");
                if self.names.undocumented(&root, &name) && linked {
                    self.put(&module, "rustUndocumentedName", text(name))
                        .await?;
                }
            }
        }
        Ok(())
    }
}
