//! Whether documentation draws OWL class diagrams, as declared in RDF.
use {
    crate::publication::{
        disabled_renderers::DisabledRenderers,
        view::RevisionView,
    },
    anyhow::Result,
    oxrdf::NamedNode,
};

/// The `ga:OwlClassDiagramRenderer` state of one documentation build.
#[derive(Clone)]
pub(crate) enum ClassDiagrams {
    /// Draw each documented OWL class with the native SVG library.
    Drawn,
    /// The profile disables the fragment renderer; no diagram is generated
    /// and neither PlantUML nor Java is required.
    Disabled,
}

impl ClassDiagrams {
    /// The default: draw with the native SVG library.
    pub(crate) fn local() -> Self { Self::Drawn }

    /// Read `ga:disableRenderer` of a publication profile.
    pub(crate) async fn for_profile(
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

    /// The renderer to draw with, absent when diagrams are disabled.
    pub(crate) fn renderer(&self) -> Option<()> {
        match self {
            Self::Drawn => Some(()),
            Self::Disabled => None,
        }
    }
}
