//! The route segment of each ontology, shape and taxonomy page in Data: an
//! ontology's preferred namespace prefix (`data/ontologies/ga/`), or else
//! the file's path with its separators as hyphens and without its
//! extension (`data/shapes/other-ontology-publication-shacl/`). Two files
//! with one route are a [`RouteCollision`].
use {
    super::rdf_sources::RdfSource,
    crate::publication::collect::page::slug,
    anyhow::Result,
    oxrdf::{NamedNode, Term},
    std::{collections::BTreeMap, fmt},
};

const PREFERRED_PREFIX: &str =
    "http://purl.org/vocab/vann/preferredNamespacePrefix";

/// Two Data files claiming one route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RouteCollision {
    pub(super) route:  String,
    pub(super) first:  String,
    pub(super) second: String,
}

impl RouteCollision {
    /// The stable diagnostic code of a route collision.
    pub(super) const CODE: &'static str = "colliding-data-route";
}

impl fmt::Display for RouteCollision {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}: {} and {} would both be published at {}; give one ontology \
             another vann:preferredNamespacePrefix or rename one file",
            Self::CODE,
            self.first,
            self.second,
            self.route
        )
    }
}

impl std::error::Error for RouteCollision {}

/// Route segments by source path.
#[derive(Default)]
pub(super) struct ModelSlugs(BTreeMap<String, String>);

impl ModelSlugs {
    pub(super) async fn read(sources: &[RdfSource]) -> Result<Self> {
        // bounded: one per collected RDF file.
        let mut slugs = BTreeMap::new();
        let mut routes: BTreeMap<String, String> = BTreeMap::new();
        for source in sources {
            let Some((kind, root)) = &source.model else {
                continue;
            };
            let segment = match root {
                Some(root) => Self::preferred(source, root).await?,
                None => None,
            }
            .unwrap_or_else(|| Self::path(&source.relative));
            let route = format!("{}{segment}/", kind.route());
            if let Some(first) =
                routes.insert(route.clone(), source.relative.clone())
            {
                return Err(RouteCollision {
                    route,
                    first,
                    second: source.relative.clone(),
                }
                .into());
            }
            slugs.insert(source.relative.clone(), segment);
        }
        Ok(Self(slugs))
    }

    /// The route segment of the model file at `relative`.
    pub(super) fn segment(&self, relative: &str) -> &str {
        self.0
            .get(relative)
            .map(String::as_str)
            .expect("every model file has a route segment")
    }

    async fn preferred(
        source: &RdfSource,
        root: &NamedNode,
    ) -> Result<Option<String>> {
        Ok(
            match source
                .view
                .optional_by(root, &NamedNode::new(PREFERRED_PREFIX)?)
                .await?
            {
                Some(Term::Literal(prefix)) => Some(slug(prefix.value())),
                _ => None,
            },
        )
    }

    /// `other/ontology/publication.shacl.ttl` as
    /// `other-ontology-publication-shacl`.
    pub(super) fn path(relative: &str) -> String {
        let stem = relative
            .rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .map_or(relative, |(stem, _)| stem);
        slug(&stem.replace(['/', '.'], " "))
    }
}

#[cfg(test)]
mod tests {
    use super::ModelSlugs;

    #[test]
    fn a_path_keeps_its_separators_as_hyphens() {
        assert_eq!(
            ModelSlugs::path("other/ontology/publication.shacl.ttl"),
            "other-ontology-publication-shacl"
        );
        assert_eq!(
            ModelSlugs::path("ontology/harbour.ttl"),
            "ontology-harbour"
        );
    }
}
