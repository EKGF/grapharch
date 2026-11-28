//! Where a brand mark's image meets the content column's edge
//! (`ga:edgeAnchor`): the fraction of the image width that lies inside the
//! column. A header logo can then overhang the column on purpose, as on the
//! EKGF sites, where the logo's symbol sits outside and its wordmark starts
//! at the column's edge.
use {
    crate::publication::render::model::Plan,
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct EdgeAnchor(f32);

impl EdgeAnchor {
    pub fn try_new(value: f32) -> Result<Self> {
        ensure!(
            value.is_finite() && (0.0..=1.0).contains(&value),
            "ga:edgeAnchor must be a decimal from 0 to 1"
        );
        Ok(Self(value))
    }

    pub async fn read(plan: &Plan, mark: &NamedNode) -> Result<Option<Self>> {
        match plan.source.optional(mark, "edgeAnchor").await? {
            None => Ok(None),
            Some(Term::Literal(value)) => {
                Self::try_new(value.value().parse().map_err(|_| {
                    anyhow::anyhow!("{mark} ga:edgeAnchor must be a decimal")
                })?)
                .map(Some)
            },
            Some(_) => bail!("{mark} ga:edgeAnchor must be a literal"),
        }
    }

    /// The attributes that position the mark against the column edge.
    pub fn attributes(self) -> String {
        format!(
            " data-edge-anchored style=\"--edge-anchor:{}\"",
            self.0
        )
    }
}

#[cfg(test)]
mod tests {
    use super::EdgeAnchor;

    #[test]
    fn anchors_are_fractions_of_the_image() {
        assert!(EdgeAnchor::try_new(0.61).is_ok());
        assert!(EdgeAnchor::try_new(1.5).is_err());
        assert!(EdgeAnchor::try_new(f32::NAN).is_err());
        assert_eq!(
            EdgeAnchor::try_new(1.0).unwrap().attributes(),
            " data-edge-anchored style=\"--edge-anchor:1\""
        );
    }
}
