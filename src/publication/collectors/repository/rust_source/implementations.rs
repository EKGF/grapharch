//! Associate methods written in other modules with their observed public owner.
use {super::*, crate::publication::core::rustdoc::scope::Context};
pub(super) struct Pending {
    root:  String,
    scope: String,
    file:  NamedNode,
    item:  ItemFact,
}
impl Scan<'_> {
    pub(super) fn defer_implementation(
        &mut self,
        file: &NamedNode,
        scope: &str,
        item: ItemFact,
    ) -> Result<()> {
        ensure!(
            self.implementations.len() < MAX_ITEMS,
            "Rust implementation index exceeds item budget"
        );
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
            item.name.len() +
            item.signature.len() +
            item.doc.len() +
            item.conditions.iter().map(String::len).sum::<usize>() +
            item.members
                .iter()
                .map(|member| {
                    member.name.len() +
                        member.signature.len() +
                        member.doc.len() +
                        member.visibility.len() +
                        member
                            .conditions
                            .iter()
                            .map(String::len)
                            .sum::<usize>()
                })
                .sum::<usize>();
        self.names.account(bytes)?;
        self.implementations.push(Pending {
            root,
            scope: scope.into(),
            file: file.clone(),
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
            let Some(owner) = self
                .names
                .resolve(&format!("type@{}", pending.item.name), &context)?
            else {
                // This collector documents public declarations only; an
                // unobserved private or macro-generated owner supplies no
                // public API page.
                continue;
            };
            ensure!(
                owner.root == pending.root,
                "inherent implementation owner belongs to another crate"
            );
            let id = NamedNode::new(owner.id)?;
            self.members(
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
