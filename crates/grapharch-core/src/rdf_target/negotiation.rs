//! A declared negotiated path: a host serves the RDF target's files there by
//! the request's Accept header, and the named target's entry document
//! otherwise.
use {
    super::names::NegotiatedPath,
    crate::{Mistake, view::RevisionView},
    anyhow::Result,
    oxrdf::NamedNode,
};

#[derive(Clone, Debug)]
pub struct Negotiation {
    pub path: NegotiatedPath,
    /// Output-root path of the HTML target's entry document.
    pub html: String,
}

impl Negotiation {
    pub(super) async fn read(
        view: &RevisionView,
        project: &NamedNode,
        target: &NamedNode,
    ) -> Result<Option<Self>> {
        let path = view.optional(target, "negotiatedPath").await?;
        let html = view.optional(target, "negotiatedHtml").await?;
        let (path, html) = match (path, html) {
            (None, None) => return Ok(None),
            (
                Some(oxrdf::Term::Literal(path)),
                Some(oxrdf::Term::NamedNode(html)),
            ) => {
                match NegotiatedPath::try_new(path.value()) {
                    Ok(path) => (path, html),
                    Err(error) => {
                        let mistake = Mistake::new(
                            target,
                            format!("has an {error:#}"),
                            "Write it like `ga:negotiatedPath \"ontology\"`",
                        )
                        .at("negotiatedPath");
                        return view.refuse(mistake).await;
                    },
                }
            },
            (Some(oxrdf::Term::Literal(_)), None) => {
                return view
                    .refuse(
                        Mistake::missing(target, "negotiatedHtml")
                            .at("negotiatedPath"),
                    )
                    .await;
            },
            (None, Some(oxrdf::Term::NamedNode(_))) => {
                return view
                    .refuse(
                        Mistake::missing(target, "negotiatedPath")
                            .at("negotiatedHtml"),
                    )
                    .await;
            },
            (Some(oxrdf::Term::Literal(_)) | None, Some(html)) => {
                let mistake =
                    Mistake::needs_identifier(target, "negotiatedHtml", &html);
                return view.refuse(mistake).await;
            },
            (Some(path), _) => {
                let mistake =
                    Mistake::needs_text(target, "negotiatedPath", &path);
                return view.refuse(mistake).await;
            },
        };
        let mut registered = false;
        let mut rows = view.objects(project, "target").await?;
        while let Some(row) = rows.next().await? {
            registered |= row["value"] == oxrdf::Term::NamedNode(html.clone());
        }
        if !registered {
            let mistake = Mistake::new(
                target,
                format!(
                    "has the ga:negotiatedHtml {html}, which is not a target \
                     of the project"
                ),
                format!("Add it with `{project} ga:target {html}`"),
            )
            .at("negotiatedHtml");
            return view.refuse(mistake).await;
        }
        let renderer = view.renderer(&html).await?;
        if renderer.owns_files() {
            let mistake = Mistake::new(
                target,
                format!(
                    "has the ga:negotiatedHtml {html}, which publishes no \
                     entry document"
                ),
                "Name a target that makes web pages, for example one with \
                 `ga:renderer ga:SpecificationRenderer`",
            )
            .at("negotiatedHtml");
            return view.refuse(mistake).await;
        }
        let destination = view.text(&html, "destination").await?;
        Ok(Some(Self {
            path,
            html: format!("{}/index.html", destination.trim_end_matches('/')),
        }))
    }
}
