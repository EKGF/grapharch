//! Whether documentation draws OWL class diagrams, as declared in RDF.
use {
    anyhow::Result,
    grapharch_core::{
        disabled_renderers::DisabledRenderers,
        view::RevisionView,
    },
    oxrdf::NamedNode,
};

/// The `ga:OwlClassDiagramRenderer` state of one documentation build.
#[derive(Clone)]
pub enum ClassDiagrams {
    /// Draw each documented OWL class with the native SVG library.
    Drawn,
    /// The profile disables the fragment renderer; no diagram is generated
    /// and neither PlantUML nor Java is required.
    Disabled,
}

impl ClassDiagrams {
    /// The default: draw with the native SVG library.
    pub fn local() -> Self { Self::Drawn }

    /// Read `ga:disableRenderer` of a publication profile.
    pub async fn for_profile(
        view: &RevisionView,
        profile: &NamedNode,
    ) -> Result<Self> {
        Ok(
            if DisabledRenderers::read(view, profile)
                .await?
                .class_diagrams()
            {
                Self::Disabled
            } else {
                Self::local()
            },
        )
    }

    /// Whether automatic class diagrams are enabled for this publication.
    pub fn enabled(&self) -> bool { matches!(self, Self::Drawn) }
}
