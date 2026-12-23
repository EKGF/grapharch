mod file;
mod paths;
mod tracing;

pub use {
    file::contents_of_local_file,
    paths::{derive_root_directory, relative_path},
    tracing::setup_tracing,
};
use {oxigraph::model::NamedNode, oxrdf::NamedNodeRef, uuid::Uuid};

pub fn extract_local_name(iri: NamedNodeRef) -> String {
    iri.as_str()
        .rsplit(&['/', '#'][..])
        .next()
        .unwrap_or("")
        .to_string()
}

/// Generates a UUID URN and returns it as a NamedNode.
pub fn generate_uuid_named_node() -> anyhow::Result<NamedNode> {
    let uuid = Uuid::new_v4();
    let urn = format!("urn:uuid:{}", uuid);
    Ok(NamedNode::new(urn)?)
}
