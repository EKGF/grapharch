//! Deliverables as RDF: `doap:Project ga:deliverable ga:Deliverable`.
use {
    super::{Deliverables, model::Deliverable},
    grapharch_core::{
        dataset::identity,
        namespace::{RDF_TYPE, term},
    },
    oxrdf::{Literal, NamedNode, Term},
};

const DOAP: &str = "http://usefulinc.com/ns/doap#";
const SCHEMA: &str = "https://schema.org/";

fn text(value: &str) -> Term { Literal::new_simple_literal(value).into() }
fn iri(url: &url::Url) -> Term { NamedNode::new_unchecked(url.as_str()).into() }

impl Deliverable {
    pub(crate) fn node(&self, software: &NamedNode) -> NamedNode {
        identity("deliverable", &[
            software.as_str(),
            self.kind.term(),
            self.name.as_str(),
            self.runtime.map_or("", |runtime| runtime.label()),
        ])
    }
}

impl Deliverables {
    /// Statements about every deliverable; `package` maps a manifest path to
    /// the `ga:CodePackage` recorded for it, when there is one.
    pub(crate) fn describe(
        &self,
        software: &NamedNode,
        package: &dyn Fn(&str) -> Option<NamedNode>,
        put: &mut dyn FnMut(&NamedNode, NamedNode, Term),
    ) {
        let rdf_type = NamedNode::new_unchecked(RDF_TYPE);
        let doap =
            |local: &str| NamedNode::new_unchecked(format!("{DOAP}{local}"));
        let schema =
            |local: &str| NamedNode::new_unchecked(format!("{SCHEMA}{local}"));
        for deliverable in self.iter() {
            let node = deliverable.node(software);
            put(software, term("deliverable"), node.clone().into());
            put(
                &node,
                rdf_type.clone(),
                term("Deliverable").into(),
            );
            if deliverable.kind.application() {
                put(
                    &node,
                    rdf_type.clone(),
                    schema("SoftwareApplication").into(),
                );
            }
            put(
                &node,
                term("deliverableKind"),
                term(deliverable.kind.term()).into(),
            );
            put(
                &node,
                doap("name"),
                text(deliverable.name.as_str()),
            );
            if let Some(registry) = &deliverable.registry {
                put(
                    &node,
                    term("registryName"),
                    text(registry.label()),
                );
            }
            if let Some(runtime) = deliverable.runtime {
                put(
                    &node,
                    schema("runtimePlatform"),
                    text(runtime.label()),
                );
            }
            if let Some(url) = &deliverable.url {
                put(&node, term("registryPage"), iri(url));
            }
            if let Some(listing) = deliverable.published_listing() {
                put(&node, term("publishedListing"), iri(listing));
            }
            if let Some(version) = &deliverable.version {
                put(
                    &node,
                    schema("softwareVersion"),
                    text(version.as_str()),
                );
            }
            if let Some(license) = &deliverable.license {
                put(
                    &node,
                    term("licenseExpression"),
                    text(license.as_str()),
                );
                if let Some(license) = license.license_iri() {
                    put(&node, doap("license"), iri(&license));
                }
            }
            if let Some(manifest) = &deliverable.package {
                match package(manifest) {
                    Some(package) => {
                        put(&node, term("builtFrom"), package.into());
                    },
                    None => put(&node, term("manifestPath"), text(manifest)),
                }
            }
            for source in &deliverable.sources {
                put(&node, term("sourceModule"), text(source.label()));
            }
            for (index, evidence) in deliverable.evidence.iter().enumerate() {
                let record = identity("deliverable-evidence", &[
                    node.as_str(),
                    &index.to_string(),
                ]);
                put(
                    &node,
                    term("deliverableEvidence"),
                    record.clone().into(),
                );
                put(
                    &record,
                    rdf_type.clone(),
                    term("DeliverableEvidence").into(),
                );
                put(
                    &record,
                    term("evidencePath"),
                    text(evidence.path.as_str()),
                );
                put(
                    &record,
                    term("evidenceDetail"),
                    text(&evidence.detail),
                );
            }
        }
    }
}
