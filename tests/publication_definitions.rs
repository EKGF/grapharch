#[allow(dead_code)]
#[path = "support/turtle.rs"]
mod turtle;

use {grapharch_core::validate, oxigraph::store::Store};

async fn fixture() -> anyhow::Result<Store> {
    let store = Store::new()?;
    turtle::load(
        &store,
        include_bytes!("fixtures/publication/projects.ttl"),
    )
    .await?;
    Ok(store)
}

#[tokio::test]
async fn three_generic_projects_and_multiple_targets_validate()
-> anyhow::Result<()> {
    validate(&fixture().await?)
}

#[tokio::test]
async fn missing_target_scope_is_rejected() -> anyhow::Result<()> {
    let store = fixture().await?;
    store.update("DELETE WHERE { <urn:example:spec> <https://ekgf.org/ontology/grapharch#scope> ?scope }")?;
    assert!(validate(&store).unwrap_err().to_string().contains("scope"));
    Ok(())
}

#[tokio::test]
async fn ambiguous_target_profile_is_rejected() -> anyhow::Result<()> {
    let store = fixture().await?;
    store.update("INSERT DATA { <urn:example:spec> <https://ekgf.org/ontology/grapharch#profile> <urn:example:reader-profile> }")?;
    assert!(
        validate(&store)
            .unwrap_err()
            .to_string()
            .contains("profile")
    );
    Ok(())
}

#[tokio::test]
async fn unresolved_component_reference_is_rejected() -> anyhow::Result<()> {
    let store = fixture().await?;
    store.update("INSERT DATA { <urn:example:introduction> <https://ekgf.org/ontology/grapharch#fragment> <urn:example:missing> }")?;
    assert!(
        validate(&store)
            .unwrap_err()
            .to_string()
            .contains("fragment")
    );
    Ok(())
}

#[tokio::test]
async fn target_domain_interface_preserves_independent_scope_and_profile()
-> anyhow::Result<()> {
    use {
        grapharch_core::definitions::{Renderer, Target},
        oxigraph::model::NamedNode,
    };
    let store = fixture().await?;
    let spec = Target::read(&store, NamedNode::new("urn:example:spec")?)?;
    let reader = Target::read(&store, NamedNode::new("urn:example:reader")?)?;
    assert_eq!(spec.renderer, Renderer::Html);
    assert_eq!(reader.renderer, Renderer::Html);
    assert_ne!(spec.scope, reader.scope);
    assert_ne!(spec.profile, reader.profile);
    Ok(())
}

#[tokio::test]
async fn vocabulary_and_shapes_are_valid_rdf() -> anyhow::Result<()> {
    for source in [
        include_str!("../crates/grapharch-core/ontology/publication.ttl"),
        include_str!("../crates/grapharch-core/ontology/publication.shacl.ttl"),
    ] {
        turtle::load(&Store::new()?, source).await?;
    }
    Ok(())
}

#[tokio::test]
async fn identical_assertions_in_overlapping_contributions_are_not_conflicts()
-> anyhow::Result<()> {
    let store = fixture().await?;
    store.update("INSERT DATA { GRAPH <urn:overlap> { <urn:example:spec> <https://ekgf.org/ontology/grapharch#profile> <urn:example:spec-profile> } }")?;
    validate(&store)
}

#[tokio::test]
async fn depth_with_string_datatype_is_rejected() -> anyhow::Result<()> {
    let store = fixture().await?;
    store.update("DELETE WHERE { <urn:example:family> <https://ekgf.org/ontology/grapharch#maxDepth> ?v }; INSERT DATA { <urn:example:family> <https://ekgf.org/ontology/grapharch#maxDepth> \"2\" }")?;
    assert!(validate(&store).is_err());
    Ok(())
}

#[tokio::test]
async fn stage_contributions_can_be_owned_by_a_documentor() -> anyhow::Result<()>
{
    let store = fixture().await?;
    store.update("DELETE WHERE { <urn:example:authored> <https://ekgf.org/ontology/grapharch#processor> ?old }; INSERT DATA { <urn:example:documentor> a <https://ekgf.org/ontology/grapharch#DocumentorUse> . <urn:example:authored> <https://ekgf.org/ontology/grapharch#processor> <urn:example:documentor> }")?;
    validate(&store)
}

#[tokio::test]
async fn a_fragment_requires_at_least_one_documentable_subject()
-> anyhow::Result<()> {
    let store = fixture().await?;
    store.update("DELETE WHERE { <urn:example:intro-fragment> <https://ekgf.org/ontology/grapharch#subject> ?subject }")?;
    assert!(validate(&store).is_err());
    Ok(())
}

#[tokio::test]
async fn placement_orders_require_integer_datatypes_not_numeric_strings()
-> anyhow::Result<()> {
    let store = fixture().await?;
    store.update("DELETE WHERE { <urn:example:spec-intro> <https://ekgf.org/ontology/grapharch#order> ?order }; INSERT DATA { <urn:example:spec-intro> <https://ekgf.org/ontology/grapharch#order> \"1\" }")?;
    assert!(validate(&store).is_err());
    Ok(())
}

#[tokio::test]
async fn profile_pdf_standard_is_a_supported_standard_identity()
-> anyhow::Result<()> {
    let store = fixture().await?;
    store.update("INSERT DATA { <urn:example:spec-profile> <https://ekgf.org/ontology/grapharch#pdfStandard> <https://ekgf.org/ontology/grapharch#PdfUa1> }")?;
    validate(&store)?;
    store.update("INSERT DATA { <urn:example:spec-profile> <https://ekgf.org/ontology/grapharch#pdfStandard> <https://ekgf.org/ontology/grapharch#PdfA4> }")?;
    assert!(
        validate(&store)
            .unwrap_err()
            .to_string()
            .contains("unsupported PDF standard")
    );
    Ok(())
}

#[tokio::test]
async fn profile_pdf_standard_selector_strings_are_rejected()
-> anyhow::Result<()> {
    let store = fixture().await?;
    store.update("INSERT DATA { <urn:example:spec-profile> <https://ekgf.org/ontology/grapharch#pdfStandard> \"ua-1\" }")?;
    assert!(
        validate(&store)
            .unwrap_err()
            .to_string()
            .contains("pdfStandard must reference an IRI")
    );
    Ok(())
}
