//! The general page of an ontology a zero-configuration build discovers:
//! what the ontology declares about itself, how many terms it defines, and
//! where its specification is, or why it has none.
use {
    super::ontology_home::OntologyHome,
    crate::publication::{document::plain_text::PlainText, view::RevisionView},
    anyhow::Result,
    oxrdf::{NamedNode, Term},
    std::fmt::Write,
};

const DCT: &str = "http://purl.org/dc/terms/";
const OWL: &str = "http://www.w3.org/2002/07/owl#";
const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
/// Most values one summary row lists.
const MAX_VALUES: usize = 32;

/// What an ontology declares about itself and how many terms it defines.
pub(super) struct OntologySummary {
    pub(super) iri:         NamedNode,
    descriptions:           Vec<String>,
    pub(super) version_iri: Option<NamedNode>,
    publishers:             Vec<Term>,
    pub(super) licenses:    Vec<Term>,
    imports:                Vec<Term>,
    classes:                u64,
    properties:             u64,
    /// The ontology's own `dct:modified` or `dct:issued` date.
    pub(super) declared:    Option<String>,
}

impl OntologySummary {
    /// Read the summary of `home`'s ontology from its source file only.
    pub(super) async fn read(home: &OntologyHome) -> Result<Self> {
        let view = &home.view;
        let iri = &home.ontology;
        let mut descriptions =
            literals(view, iri, &format!("{DCT}description")).await?;
        if descriptions.is_empty() {
            descriptions =
                literals(view, iri, &format!("{RDFS}comment")).await?;
        }
        let version_iri = match view
            .optional_by(iri, &NamedNode::new(format!("{OWL}versionIRI"))?)
            .await?
        {
            Some(Term::NamedNode(version)) => Some(version),
            Some(_) => anyhow::bail!("owl:versionIRI of {iri} must be an IRI"),
            None => None,
        };
        let mut declared = None;
        for property in ["modified", "issued"] {
            if declared.is_none() {
                declared = literals(view, iri, &format!("{DCT}{property}"))
                    .await?
                    .into_iter()
                    .find_map(|value| date(&value));
            }
        }
        Ok(Self {
            iri: iri.clone(),
            descriptions,
            version_iri,
            publishers: objects(view, iri, &format!("{DCT}publisher")).await?,
            licenses: objects(view, iri, &format!("{DCT}license")).await?,
            imports: objects(view, iri, &format!("{OWL}imports")).await?,
            classes: count(view, &[
                &format!("{OWL}Class"),
                &format!("{RDFS}Class"),
            ])
            .await?,
            properties: count(view, &[
                &format!("{OWL}ObjectProperty"),
                &format!("{OWL}DatatypeProperty"),
                &format!("{OWL}AnnotationProperty"),
                &format!("{RDF}Property"),
            ])
            .await?,
            declared,
        })
    }

    /// The summary topic; `specification` is the relative link to the
    /// generated specification, or the reason there is none.
    pub(super) fn markdown(
        &self,
        source: &str,
        specification: Result<&str, &str>,
    ) -> Result<String> {
        let mut body = String::from("## Overview\n\n");
        for description in &self.descriptions {
            writeln!(body, "{}\n", description.trim())?;
        }
        body.push_str("| Property | Value |\n| --- | --- |\n");
        writeln!(
            body,
            "| IRI | {} |",
            link(&Term::from(self.iri.clone()))
        )?;
        if let Some(version) = &self.version_iri {
            writeln!(
                body,
                "| Version IRI | {} |",
                link(&version.clone().into())
            )?;
        }
        for (label, values) in [
            ("Publisher", &self.publishers),
            ("License", &self.licenses),
            ("Imports", &self.imports),
        ] {
            if !values.is_empty() {
                writeln!(
                    body,
                    "| {label} | {} |",
                    values.iter().map(link).collect::<Vec<_>>().join("<br>")
                )?;
            }
        }
        writeln!(body, "| Classes | {} |", self.classes)?;
        writeln!(body, "| Properties | {} |", self.properties)?;
        writeln!(
            body,
            "| Source file | `{}` ([distribution](#distribution)) |",
            source.replace('`', "'")
        )?;
        body.push('\n');
        match specification {
            Ok(href) => {
                writeln!(
                    body,
                    "**[Read the specification]({href})**: the \
                     standards-style reference generated from this file."
                )?;
            },
            Err(reason) => {
                writeln!(body, "No specification is generated: {reason}.")?;
            },
        }
        Ok(body)
    }
}

/// A table cell for an IRI or literal value.
fn link(value: &Term) -> String {
    match value {
        Term::NamedNode(iri)
            if iri.as_str().starts_with("https://") ||
                iri.as_str().starts_with("http://") =>
        {
            format!("<{}>", iri.as_str())
        },
        Term::NamedNode(iri) => format!("`{}`", iri.as_str()),
        Term::Literal(literal) => PlainText::new(literal.value()).cell(),
        Term::BlankNode(_) => "(anonymous resource)".into(),
        #[allow(unreachable_patterns)]
        _ => "(unsupported value)".into(),
    }
}

/// The `YYYY-MM-DD` date of an `xsd:date` or `xsd:dateTime` lexical form.
pub(super) fn date(value: &str) -> Option<String> {
    let day = value.get(..10)?;
    chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .ok()
        .map(|_| day.to_owned())
}

async fn objects(
    view: &RevisionView,
    subject: &NamedNode,
    property: &str,
) -> Result<Vec<Term>> {
    let mut rows = view.objects_by(subject, &NamedNode::new(property)?).await?;
    let mut values = Vec::new(); // bounded: MAX_VALUES.
    while let Some(row) = rows.next().await? {
        anyhow::ensure!(
            values.len() < MAX_VALUES,
            "{subject} has more than {MAX_VALUES} {property} values"
        );
        values.push(row["value"].clone());
    }
    values.sort_by_key(ToString::to_string);
    Ok(values)
}

/// The English or untagged literal values of one property.
async fn literals(
    view: &RevisionView,
    subject: &NamedNode,
    property: &str,
) -> Result<Vec<String>> {
    Ok(objects(view, subject, property)
        .await?
        .into_iter()
        .filter_map(|value| {
            match value {
                Term::Literal(literal)
                    if literal
                        .language()
                        .is_none_or(|language| language.starts_with("en")) =>
                {
                    Some(literal.value().to_owned())
                },
                _ => None,
            }
        })
        .collect())
}

/// How many distinct named subjects the file types with any of `classes`.
async fn count(view: &RevisionView, classes: &[&str]) -> Result<u64> {
    let values = classes
        .iter()
        .map(|class| format!("<{class}>"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT (COUNT(DISTINCT ?s) AS ?n) WHERE {{ VALUES ?class {{ \
             {values} }} {} FILTER(isIRI(?s)) }}",
            view.pattern("?s a ?class", 0)
        ))
        .await?;
    match rows.next().await?.as_ref().map(|row| &row["n"]) {
        Some(Term::Literal(n)) => Ok(n.value().parse()?),
        _ => Ok(0),
    }
}
