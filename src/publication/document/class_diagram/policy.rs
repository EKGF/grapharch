//! Whether documentation draws OWL class diagrams, as declared in RDF.
use {
    crate::publication::{
        disabled_renderers::DisabledRenderers,
        document::plantuml::LocalRenderer,
        view::RevisionView,
    },
    anyhow::Result,
    oxrdf::NamedNode,
    std::{ffi::OsStr, sync::Arc},
};

/// The `ga:OwlClassDiagramRenderer` state of one documentation build.
#[derive(Clone)]
pub(crate) enum ClassDiagrams {
    /// Draw each documented OWL class with the local PlantUML launcher.
    Drawn(Arc<LocalRenderer>),
    /// The profile disables the fragment renderer; no diagram is generated
    /// and neither PlantUML nor Java is required.
    Disabled,
}

impl ClassDiagrams {
    /// The default: draw with the `plantuml` launcher on `PATH`.
    pub(crate) fn local() -> Self {
        Self::Drawn(Arc::new(LocalRenderer::new(OsStr::new(
            "plantuml",
        ))))
    }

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
    pub(crate) fn renderer(&self) -> Option<&LocalRenderer> {
        match self {
            Self::Drawn(renderer) => Some(renderer),
            Self::Disabled => None,
        }
    }
}
