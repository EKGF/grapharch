//! The scopes a configured collector use is included in, read from the
//! definitions. Collectors validate them; the scope-inclusion documentor binds
//! them.
use {
    crate::publication::core::view::RevisionView,
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

const SCOPES_PER_USE: usize = 16;

/// The scopes a use that contributes `fragment` is included in. A fragment
/// outside every scope would be collected and silently never published, so
/// at least one inclusion is required.
pub(crate) async fn fragment_scopes(
    definitions: &RevisionView,
    processor: &NamedNode,
    fragment: &NamedNode,
) -> Result<Vec<NamedNode>> {
    let scopes = scopes(definitions, processor).await?;
    ensure!(
        !scopes.is_empty(),
        "{processor} contributes fragment {fragment} but declares no \
         ga:includedIn; every fragment-contributing collector use must name \
         the ga:Scope that publishes it"
    );
    Ok(scopes)
}

/// The scopes one configured use is included in, validated against the
/// definitions.
pub(crate) async fn scopes(
    definitions: &RevisionView,
    processor: &NamedNode,
) -> Result<Vec<NamedNode>> {
    let mut scopes = Vec::new(); // bounded: SCOPES_PER_USE.
    let mut rows = definitions.objects(processor, "includedIn").await?;
    while let Some(row) = rows.next().await? {
        ensure!(
            scopes.len() < SCOPES_PER_USE,
            "{processor} exceeds the {SCOPES_PER_USE}-scope inclusion budget"
        );
        let Term::NamedNode(scope) = &row["value"] else {
            bail!("{processor} ga:includedIn must identify a ga:Scope")
        };
        ensure!(
            definitions.has_type(scope, "Scope").await?,
            "{processor} ga:includedIn references undefined ga:Scope {scope}"
        );
        scopes.push(scope.clone());
    }
    scopes.sort();
    Ok(scopes)
}
