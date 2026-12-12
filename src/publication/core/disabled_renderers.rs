//! The renderers a profile turns off with `ga:disableRenderer`.
use {
    crate::publication::core::{namespace::term, view::RevisionView},
    anyhow::{Result, bail},
    oxrdf::{NamedNode, Term},
};

/// The `ga:disableRenderer` values of one profile: the OWL class diagram
/// fragment renderer, and the PDF renderer, which turns off every PDF the
/// profile's targets would publish.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DisabledRenderers {
    class_diagrams: bool,
    pdf:            bool,
}

impl DisabledRenderers {
    /// Read and validate `ga:disableRenderer` of `profile`.
    pub(crate) async fn read(
        view: &RevisionView,
        profile: &NamedNode,
    ) -> Result<Self> {
        let class_diagrams = term("OwlClassDiagramRenderer");
        let pdf = term("TypstRenderer");
        let mut disabled = Self::default();
        let mut rows = view.objects(profile, "disableRenderer").await?;
        while let Some(row) = rows.next().await? {
            match &row["value"] {
                Term::NamedNode(value) if *value == class_diagrams => {
                    disabled.class_diagrams = true;
                },
                Term::NamedNode(value) if *value == pdf => disabled.pdf = true,
                other => {
                    bail!(
                        "ga:disableRenderer of profile {profile} must \
                         identify {class_diagrams} or {pdf}, not {other}"
                    )
                },
            }
        }
        Ok(disabled)
    }

    /// No OWL class diagram is generated.
    pub(crate) fn class_diagrams(self) -> bool { self.class_diagrams }

    /// The disabled renderers, for a profile that inherits them.
    pub(crate) fn renderers(self) -> impl Iterator<Item = NamedNode> {
        [
            (self.class_diagrams, "OwlClassDiagramRenderer"),
            (self.pdf, "TypstRenderer"),
        ]
        .into_iter()
        .filter(|(disabled, _)| *disabled)
        .map(|(_, name)| term(name))
    }

    /// No PDF is published: no companion or paired PDF, and no PDF target.
    pub(crate) fn pdf(self) -> bool { self.pdf }
}
