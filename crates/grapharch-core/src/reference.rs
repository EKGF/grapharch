//! One decide-then-act stage for every reference an authored source makes.
//!
//! `ReferenceForm` records how a reference was written; the pure,
//! table-driven `ReferenceClassifier` decides what it points at
//! (`ReferenceKind`) from a `ReferenceLookup` of the publication; renderers
//! only turn the resulting classification into output, and the
//! `ReferenceRecorder` publishes every decision as RDF.
mod classifier;
mod form;
mod kind;
mod namespace_target;
mod record;
mod tables;

#[cfg(test)]
use kind::ForgeObject;
pub use {
    classifier::{LookupPage, ReferenceClassifier, ReferenceLookup},
    form::ReferenceForm,
    kind::{
        Classification,
        ReferenceKind,
        RemoteImageAccess,
        RemoteImageState,
    },
    namespace_target::{
        LinkMedium,
        NamespaceTarget,
        NamespaceTargets,
        TermLink,
        TermNamespace,
        TermPage,
    },
    record::{FILE as RECORD_FILE, OwnSiteLink, ReferenceRecorder, graph},
    tables::badge as is_badge,
};

#[cfg(test)]
mod tests;
