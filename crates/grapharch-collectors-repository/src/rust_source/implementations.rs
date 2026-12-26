//! Associate methods written in other modules with their observed public owner.
use {
    super::*,
    grapharch_core::{
        diagnostics::SourceLocation,
        rustdoc::scope::{Context, Resolution},
    },
};
pub(super) struct Pending {
    root:  String,
    scope: String,
    file:  NamedNode,
    path:  String,
    item:  ItemFact,
}
impl Scan<'_> {
    pub(super) fn defer_implementation(
        &mut self,
        file: &NamedNode,
        path: &str,
        scope: &str,
        item: ItemFact,
    ) -> Result<()> {
        let root = self
            .active_root
            .as_ref()
            .ok_or_else(|| {
                anyhow::anyhow!("Rust implementation has no crate target")
            })?
            .clone();
        let bytes = root.len() +
            scope.len() +
            file.as_str().len() +
            path.len() +
            item.bytes();
        self.names.account(bytes)?;
        self.implementations.push(Pending {
            root,
            scope: scope.into(),
            file: file.clone(),
            path: path.into(),
            item,
        });
        Ok(())
    }

    pub(super) async fn implementations(&mut self) -> Result<()> {
        while let Some(pending) = self.implementations.pop() {
            let context = Context {
                root:      pending.root.clone(),
                scope:     pending.scope.clone(),
                self_type: None,
            };
            let owner = match self
                .names
                .resolve(&format!("type@{}", pending.item.name), &context)
            {
                Ok(owner) => owner,
                Err(error) => {
                    let location = SourceLocation::line(
                        pending.path.as_str(),
                        pending.item.line,
                    );
                    self.unowned(&pending.file, location, &error).await?;
                    continue;
                },
            };
            // This collector documents public declarations only; an
            // unobserved private or macro-generated owner supplies no public
            // API page, and a type of another crate has no inherent
            // implementation here.
            let Resolution::Item(owner) = owner else {
                continue
            };
            if owner.root != pending.root {
                continue;
            }
            let id = NamedNode::new(owner.id)?;
            self.members(
                &pending.root,
                &id,
                &pending.file,
                &owner.name,
                &pending.item,
                &pending.scope,
            )
            .await?;
        }
        Ok(())
    }
}
