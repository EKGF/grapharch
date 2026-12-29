//! The banner of an unofficial copy: what the project is a copy of, who made
//! the copy, and where the official version is.
use {
    super::{
        markup::{html_escape as esc, quote},
        model::{Plan, declared_title},
    },
    anyhow::{Context, Result, bail},
    grapharch_core::{
        governance,
        namespace::{RDF_TYPE, term},
        view::RevisionView,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::fmt,
    url::Url,
};

const PUBLISHER: &str = "http://purl.org/dc/terms/publisher";
const TITLE: &str = "http://purl.org/dc/terms/title";
const LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
/// The authorities that [`UnofficialCopy::statements`] describes.
const MAKER_AUTHORITY: &str = "urn:grapharch:unofficial-copy-maker";
const PUBLISHER_AUTHORITY: &str = "urn:grapharch:unofficial-copy-publisher";

/// A project that publishes an unofficial copy (`ga:unofficialCopyOf`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnofficialCopy {
    /// The title of the official work.
    title:     String,
    /// Who made the copy.
    maker:     String,
    /// Who publishes the official work.
    publisher: Publisher,
    /// Where the official work is published.
    official:  Url,
}

/// The authority that publishes the official work.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Publisher {
    name:    String,
    acronym: String,
}

impl fmt::Display for Publisher {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} ({})", self.name, self.acronym)
    }
}

impl UnofficialCopy {
    /// The banner's layout, the same in every renderer.
    pub const CSS: &str = include_str!("unofficial_copy.css");

    /// Read what the project states about itself as a copy. It never guesses
    /// a part that is missing.
    pub async fn read(plan: &Plan) -> Result<Option<Self>> {
        Self::of(&plan.source, &plan.project).await
    }

    /// The same for the `project` that `view` describes.
    pub async fn of(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Option<Self>> {
        let work = match view.optional(project, "unofficialCopyOf").await? {
            None => return Ok(None),
            Some(Term::NamedNode(work)) => work,
            Some(_) => {
                bail!(
                    "ga:unofficialCopyOf must be the web address of the \
                     official work"
                )
            },
        };
        let official = Url::parse(work.as_str())
            .ok()
            .filter(|url| matches!(url.scheme(), "https" | "http"))
            .with_context(|| {
                format!(
                    "ga:unofficialCopyOf must be the web address of the \
                     official work, not <{}>",
                    work.as_str()
                )
            })?;
        let maker = match view.optional(project, "publisher").await? {
            Some(Term::NamedNode(maker)) => {
                governance::acronym(view, &maker).await.context(
                    "the ga:publisher of an unofficial copy needs an \
                     artgov:authorityAcronym",
                )?
            },
            _ => {
                bail!(
                    "a project with ga:unofficialCopyOf must state who made \
                     the copy with ga:publisher"
                )
            },
        };
        let publisher =
            match view.optional_by(&work, &NamedNode::new(PUBLISHER)?).await? {
                Some(Term::NamedNode(publisher)) => {
                    let name = governance::name(view, &publisher).await;
                    let short = governance::acronym(view, &publisher).await;
                    Publisher {
                        name:    name.context(format!(
                            "the dct:publisher of the official work <{}>",
                            work.as_str()
                        ))?,
                        acronym: short?,
                    }
                },
                _ => {
                    bail!(
                        "the official work <{}> needs a dct:publisher, an \
                         artgov:Authority",
                        work.as_str()
                    )
                },
            };
        let title = declared_title(view, &work).await?.with_context(|| {
            format!(
                "the official work <{}> needs a dct:title",
                work.as_str()
            )
        })?;
        Ok(Some(Self { title, maker, publisher, official }))
    }

    /// The statements that make `project` the same copy, for a publication
    /// that is built apart from the website it belongs to.
    pub fn statements(&self, project: &NamedNode) -> Vec<Quad> {
        let work = NamedNode::new_unchecked(self.official.as_str());
        let maker = NamedNode::new_unchecked(MAKER_AUTHORITY);
        let publisher = NamedNode::new_unchecked(PUBLISHER_AUTHORITY);
        let property = NamedNode::new_unchecked;
        let text = |value: &str| -> Term {
            Literal::new_language_tagged_literal_unchecked(value, "en").into()
        };
        let acronym =
            |value: &str| Term::from(Literal::new_simple_literal(value));
        let authority = || Term::from(property(governance::AUTHORITY));
        [
            (
                project,
                term("unofficialCopyOf"),
                Term::from(work.clone()),
            ),
            (project, term("publisher"), maker.clone().into()),
            (&maker, property(RDF_TYPE), authority()),
            (&maker, property(LABEL), text(&self.maker)),
            (
                &maker,
                property(governance::ACRONYM),
                acronym(&self.maker),
            ),
            (&work, property(TITLE), text(&self.title)),
            (
                &work,
                property(PUBLISHER),
                publisher.clone().into(),
            ),
            (&publisher, property(RDF_TYPE), authority()),
            (
                &publisher,
                property(LABEL),
                text(&self.publisher.name),
            ),
            (
                &publisher,
                property(governance::ACRONYM),
                acronym(&self.publisher.acronym),
            ),
        ]
        .into_iter()
        .map(|(subject, predicate, object)| {
            Quad::new(
                subject.clone(),
                predicate,
                object,
                GraphName::DefaultGraph,
            )
        })
        .collect() // bounded: ten statements.
    }

    /// The banner with its layout, for a page whose stylesheet lacks
    /// [`Self::CSS`].
    pub fn html(&self, file: Option<&Url>) -> String {
        format!("<style>{}</style>{}", Self::CSS, self.aside(file))
    }

    /// The banner of an HTML page. On the page of one file, `file` is the
    /// official version of that file.
    pub fn aside(&self, file: Option<&Url>) -> String {
        let official = file.unwrap_or(&self.official);
        format!(
            "<aside class=\"unofficial-copy\" aria-label=\"Unofficial \
             copy\"><p>{} <a href=\"{}\">{}</a>, published by {}.</p></aside>",
            esc(&self.introduction()),
            esc(official.as_str()),
            esc(&Self::shown(official)),
            esc(&self.publisher.to_string())
        )
    }

    /// The banner as a value for the running text of every PDF page.
    pub fn typst_running(&self) -> String {
        quote(&format!(
            "{} {}, published by {}.",
            self.introduction(),
            Self::shown(&self.official),
            self.publisher
        ))
    }

    /// The banner as content of a PDF's first page.
    pub fn typst(&self) -> String {
        format!(
            "#block(width: 100%, inset: 8pt, stroke: 0.75pt + ga-accent, \
             below: 14pt)[#text(size: 9pt)[#text({}) \
             #link({})[#text({})]#text({})]]\n",
            quote(&format!("{} ", self.introduction())),
            quote(self.official.as_str()),
            quote(&Self::shown(&self.official)),
            quote(&format!(", published by {}.", self.publisher))
        )
    }

    fn introduction(&self) -> String {
        format!(
            "Convenience copy of {}, made by {}. Official version:",
            self.title, self.maker
        )
    }

    /// An address as a reader knows it, such as `omg.org/spec/Commons`.
    fn shown(url: &Url) -> String {
        let shown = url
            .as_str()
            .split_once("://")
            .map_or(url.as_str(), |(_, rest)| rest);
        shown
            .strip_prefix("www.")
            .unwrap_or(shown)
            .trim_end_matches('/')
            .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy() -> UnofficialCopy {
        UnofficialCopy {
            title:     "Tides & Berths".into(),
            maker:     "HF".into(),
            publisher: Publisher {
                name:    "Harbour Standards Group".into(),
                acronym: "HSG".into(),
            },
            official:  Url::parse("https://www.example.org/spec/Tides/")
                .unwrap(),
        }
    }

    #[test]
    fn the_banner_says_who_made_the_copy_and_links_the_official_work() {
        let html = copy().html(None);
        assert!(
            html.contains(
                "<p>Convenience copy of Tides &amp; Berths, made by HF. \
                 Official version: <a \
                 href=\"https://www.example.org/spec/Tides/\">example.org/\
                 spec/Tides</a>, published by Harbour Standards Group (HSG).\
                 </p>"
            ),
            "{html}"
        );
    }

    #[test]
    fn the_page_of_a_file_links_its_official_version() {
        let file =
            Url::parse("https://www.example.org/spec/Tides/1/Berths.rdf")
                .unwrap();
        let html = copy().html(Some(&file));
        assert!(
            html.contains(
                "href=\"https://www.example.org/spec/Tides/1/Berths.rdf\">\
                 example.org/spec/Tides/1/Berths.rdf</a>"
            ),
            "{html}"
        );
        assert!(!html.contains("spec/Tides/\""), "{html}");
    }

    #[test]
    fn a_pdf_carries_the_sentence() {
        assert_eq!(
            copy().typst_running(),
            "\"Convenience copy of Tides & Berths, made by HF. Official \
             version: example.org/spec/Tides, published by Harbour Standards \
             Group (HSG).\""
        );
        assert!(
            copy()
                .typst()
                .contains("#link(\"https://www.example.org/spec/Tides/\")")
        );
    }
}
