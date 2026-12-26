//! Import observations and public associated declarations share source
//! provenance.
use super::*;
impl Scan<'_> {
    pub(super) async fn import(
        &mut self,
        owner: &NamedNode,
        id: &NamedNode,
        item: &ItemFact,
    ) -> Result<()> {
        self.put(owner, "rustImport", id.clone()).await?;
        self.put_type(id, "RustImport").await?;
        self.put(id, "rustImportName", text(&item.name)).await?;
        self.put(id, "rustImportPath", text(&item.signature))
            .await?;
        Ok(())
    }

    /// Observe the members of `item`, which is `owner` in the crate `root`.
    pub(super) async fn members(
        &mut self,
        root: &str,
        owner: &NamedNode,
        file: &NamedNode,
        namespace: &str,
        item: &ItemFact,
        scope: &str,
    ) -> Result<()> {
        for member in &item.members {
            if !self.admits(namespace, member).await? {
                return Ok(())
            }
            let name = format!("{namespace}::{}", member.name);
            let id = identity("rust-associated-declaration", &[
                owner.as_str(),
                &name,
                member.kind,
                file.as_str(),
                &member.line.to_string(),
                &member.column.to_string(),
            ]);
            self.names.symbol(
                root.to_owned(),
                name.clone(),
                member.kind.into(),
                id.as_str().into(),
            )?;
            self.item(owner, &id, file, &name, member, false).await?;
            self.put(&id, "rustDocScope", text(scope)).await?;
            for condition in &item.conditions {
                self.put(&id, "rustCondition", text(condition)).await?;
            }
        }
        Ok(())
    }
}
