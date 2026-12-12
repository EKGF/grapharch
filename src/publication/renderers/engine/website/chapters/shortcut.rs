//! Chapters whose tab opens a published file directly, such as the Specs tab
//! of a website with one specification edition (`ga:ChapterShortcut`).
use {
    crate::publication::{
        core::{chapter::ChapterIri, namespace::term},
        renderers::engine::model::Plan,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::Term,
    std::collections::BTreeMap,
};

/// The website-relative route each shortcut chapter's tab opens.
#[derive(Default)]
pub(super) struct Shortcuts(
    // bounded: at most one per declared chapter.
    BTreeMap<ChapterIri, String>,
);

impl Shortcuts {
    pub(super) async fn read(plan: &Plan) -> Result<Self> {
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT ?chapter ?route WHERE {{ {} }} ORDER BY ?chapter",
                plan.source.pattern(
                    &format!(
                        "?shortcut a {} ; {} ?chapter ; {} ?route",
                        term("ChapterShortcut"),
                        term("chapter"),
                        term("editionRoute")
                    ),
                    0
                )
            ))
            .await?;
        let mut shortcuts = BTreeMap::new();
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(chapter), Term::Literal(route)) =
                (&row["chapter"], &row["route"])
            else {
                bail!(
                    "a chapter shortcut names a chapter IRI and a route \
                     literal"
                )
            };
            let route = crate::publication::core::specs::EditionRoute::try_new(
                route.value(),
            )?;
            ensure!(
                shortcuts
                    .insert(
                        ChapterIri::new(chapter.clone()),
                        route.as_str().to_owned()
                    )
                    .is_none(),
                "chapter {chapter} has more than one shortcut"
            );
        }
        Ok(Self(shortcuts))
    }

    pub(super) fn route(&self, chapter: &ChapterIri) -> Option<&str> {
        self.0.get(chapter).map(String::as_str)
    }

    pub(super) fn chapters(&self) -> impl Iterator<Item = &ChapterIri> {
        self.0.keys()
    }
}
