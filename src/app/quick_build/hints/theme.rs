//! The base of a theme that names none.
use {
    super::merge::Merged,
    anyhow::Result,
    grapharch_core::{namespace::term, theme::Builtin, view::RevisionView},
    oxrdf::{NamedNode, Term},
};

/// Longer chains are refused where the theme is read.
const MAX_BASES: usize = 8;

/// The theme at the end of the `ga:baseTheme` chain of the website's theme
/// that says nothing of a base. It refines the theme that the website has
/// without it, property by property.
pub(super) struct UnbasedTheme(NamedNode);

impl UnbasedTheme {
    /// The one of the theme that `merged` states.
    pub(super) async fn of(
        view: &RevisionView,
        merged: &Merged,
    ) -> Result<Option<Self>> {
        let Some(Term::NamedNode(theme)) = merged.value(&term("theme")) else {
            return Ok(None);
        };
        let mut theme = theme.clone();
        for _ in 0..MAX_BASES {
            if Builtin::from_iri(&theme).is_some() ||
                !view.has_type(&theme, "Theme").await?
            {
                return Ok(None);
            }
            match view.optional(&theme, "baseTheme").await? {
                None => return Ok(Some(Self(theme))),
                Some(Term::NamedNode(base)) => theme = base,
                Some(_) => return Ok(None),
            }
        }
        Ok(None)
    }

    /// The statement that it refines `base`.
    pub(super) fn refining(self, base: NamedNode) -> oxrdf::Quad {
        grapharch_documentor_support::quads::quad(&self.0, "baseTheme", base)
    }
}
