//! State the names of a crate that have no documentation of their own, once
//! every type that has any is known. Only names that a source comment links to
//! are stated: what else a crate keeps private is not published.
use {
    super::{syntax::Undocumented, *},
    grapharch_core::rustdoc::scope::{Context, Resolution},
};

/// A name that a source comment links to.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct LinkedName {
    name:  String,
    /// What the comment writes before it, such as a type.
    owner: Option<String>,
}

pub(super) struct Pending {
    root:  String,
    scope: String,
    names: Undocumented,
}

impl Scan<'_> {
    /// Keep the `names` of `module`, which is called `scope`. Beyond the limit
    /// of a crate's names they are left out, so that documentation never is.
    pub(super) async fn defer_undocumented(
        &mut self,
        module: &NamedNode,
        scope: &str,
        names: Vec<Undocumented>,
    ) -> Result<()> {
        let Some(root) = self.active_root.clone() else {
            return Ok(())
        };
        for names in names {
            if names.included {
                self.names.includes(&root, scope);
                self.put(module, "rustIncludesCode", Literal::from(true))
                    .await?;
            }
            if self.unlisted + names.len() > Symbols::UNDOCUMENTED {
                return self.names_incomplete(&root).await
            }
            self.unlisted += names.len();
            self.undocumented.push(Pending {
                root: root.clone(),
                scope: scope.into(),
                names,
            });
        }
        Ok(())
    }

    /// State that names of the crate `root` are left out, so that no link in
    /// it is taken to name nothing, and report the limit once.
    async fn names_incomplete(&mut self, root: &str) -> Result<()> {
        if !self.incomplete.insert(root.to_owned()) {
            return Ok(())
        }
        let module = NamedNode::new(root.trim_matches(['<', '>']))?;
        self.put(
            &module,
            "rustNamesIncomplete",
            Literal::from(true),
        )
        .await?;
        if self.incomplete.len() == 1 {
            self.names_left_out().await?;
        }
        Ok(())
    }

    /// Note the names that the comment `doc` links to.
    pub(super) fn link(&mut self, doc: &str) {
        for path in grapharch_core::rustdoc::linked_paths(doc) {
            if self.linked.len() >= Symbols::UNDOCUMENTED {
                return
            }
            let mut parts = path.rsplit("::");
            let Some(name) = parts.next() else { continue };
            self.linked.insert(LinkedName {
                name:  name.to_owned(),
                owner: parts.next().map(str::to_owned),
            });
        }
    }

    /// The members of the item `owner` that comments link to.
    fn linked_members(&self, owner: &str) -> Vec<String> {
        self.linked
            .iter()
            .filter(|linked| linked.owner.as_deref() == Some(owner))
            .map(|linked| linked.name.clone())
            .collect() // bounded: Symbols::UNDOCUMENTED.
    }

    fn is_linked(&self, name: &str) -> bool {
        self.linked
            .range(LinkedName { name: name.to_owned(), owner: None }..)
            .next()
            .is_some_and(|linked| linked.name == name)
    }

    /// Keep `name` of the crate `root`, and state it when it is linked.
    async fn keep(&mut self, root: &str, name: String) -> Result<()> {
        let last = name.rsplit("::").next().unwrap_or(&name);
        let linked = self.is_linked(last);
        if self.names.undocumented(root, &name) && linked {
            let module = NamedNode::new(root.trim_matches(['<', '>']))?;
            self.put(&module, "rustUndocumentedName", text(name))
                .await?;
        }
        Ok(())
    }

    pub(super) async fn undocumented(&mut self) -> Result<()> {
        let mut pending = std::mem::take(&mut self.undocumented);
        // The types of a module precede what is implemented for them.
        pending.sort_by_key(|pending| pending.names.owner.is_some());
        let mut aliases = Vec::new(); // bounded by the names admitted.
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
            // The members that a macro gives an item are not known, so a
            // link to one is not known to be wrong.
            for made in &names.made {
                self.keep(&root, format!("{owner}::{made}")).await?;
                for member in self.linked_members(made) {
                    self.keep(&root, format!("{owner}::{made}::{member}"))
                        .await?;
                }
            }
            for (alias, path) in names.aliases {
                let name = format!("{owner}::{alias}");
                if self.names.fits(1, root.len() + name.len() + path.len()) {
                    self.names.alias(&root, &name, &path)?;
                    aliases.push((root.clone(), owner.clone(), alias));
                }
            }
            let public = names.public.into_iter().filter(|_| !documented);
            for name in names.names.into_iter().chain(public) {
                self.keep(&root, format!("{owner}::{name}")).await?;
            }
        }
        // The alias itself is not published, so state what is reached by it.
        for (root, scope, alias) in aliases {
            let context =
                Context { root: root.clone(), scope, self_type: None };
            for member in self.linked_members(&alias) {
                let name = format!("{alias}::{member}");
                if !matches!(
                    self.names.resolve(&name, &context),
                    Ok(Resolution::Missing) | Err(_)
                ) {
                    self.keep(&root, format!("{}::{name}", context.scope))
                        .await?;
                }
            }
        }
        Ok(())
    }
}
