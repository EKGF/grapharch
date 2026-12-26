//! Collected images that keep a file name of their own
//! (`ga:routeAlias` on a `ga:BinaryAsset`). A specification publishes its
//! images under names made from their content; other websites and documents
//! need a name that stays the same.
use {
    super::{aliases::EditionAliases, placement::PlacedBuild},
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::namespace::{RDF_TYPE, term},
    grapharch_render_engine::{
        files::validate_artifact_path,
        image_data,
        model::Plan,
    },
    oxrdf::Term,
    std::collections::BTreeMap,
};

/// Most named images of one edition.
const MAX_IMAGES: usize = 64;

/// The named images of one edition.
pub(super) struct NamedImages {
    /// The bytes, as collected, by path beneath the edition's folder.
    // bounded: MAX_IMAGES, each within the image budget.
    files: BTreeMap<String, Vec<u8>>,
}

impl NamedImages {
    /// The named images that `placed` collected.
    pub(super) async fn read(placed: &PlacedBuild) -> Result<Self> {
        let mut files = BTreeMap::new();
        let Some(edition) = placed.edition() else {
            return Ok(Self { files });
        };
        let dataset = placed.build.dataset.open().await?;
        let plan = Plan::read(dataset.clone(), edition.plan.clone()).await?;
        // The definitions state the name and the collector states the format,
        // so the two are in different graphs.
        let named = plan
            .source
            .pattern(&format!("?asset {} ?path", term("routeAlias")), 0);
        let collected = plan.source.pattern(
            &format!(
                "?asset <{RDF_TYPE}> {} ; {} ?format",
                term("BinaryAsset"),
                term("format")
            ),
            1,
        );
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?asset ?path ?format WHERE {{ {named} \
                 {collected} }} ORDER BY ?path ?asset"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let (
                Term::NamedNode(asset),
                Term::Literal(path),
                Term::Literal(format),
            ) = (&row["asset"], &row["path"], &row["format"])
            else {
                bail!("the ga:routeAlias of an image must be a literal")
            };
            let path = path.value();
            validate_artifact_path(path)
                .with_context(|| format!("{asset} ga:routeAlias {path:?}"))?;
            ensure!(
                EditionAliases::is_copied(path),
                "{asset} ga:routeAlias {path:?} is the file name of an image, \
                 such as assets/model.svg"
            );
            ensure!(
                files.len() < MAX_IMAGES,
                "a specification has more than {MAX_IMAGES} images with \
                 ga:routeAlias"
            );
            let bytes = image_data::read(&plan, asset, format.value()).await?;
            ensure!(
                files.insert(path.to_owned(), bytes).is_none(),
                "ga:routeAlias gives two images the name {path}"
            );
        }
        Ok(Self { files })
    }

    pub(super) fn into_files(self) -> BTreeMap<String, Vec<u8>> { self.files }
}
