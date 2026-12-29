//! The general page of an ontology a zero-configuration build discovers:
//! what the ontology declares about itself, how many terms it defines, and
//! where its specification is, or why it has none.
use {
    super::ontology_home::OntologyHome,
    anyhow::Result,
    grapharch_core::{plain_text::PlainText, view::RevisionView},
    oxrdf::{NamedNode, Term},
    std::fmt::Write,
};

const DCT: &str = "http://purl.org/dc/terms/";
const OWL: &str = "http://www.w3.org/2002/07/owl#";
const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
const CLASSES: [&str; 2] = [
    "http://www.w3.org/2002/07/owl#Class",
    "http://www.w3.org/2000/01/rdf-schema#Class",
];
const PROPERTIES: [&str; 4] = [
    "http://www.w3.org/2002/07/owl#ObjectProperty",
    "http://www.w3.org/2002/07/owl#DatatypeProperty",
    "http://www.w3.org/2002/07/owl#AnnotationProperty",
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#Property",
];
/// Most values one summary row lists.
const MAX_VALUES: usize = 32;

/// What an ontology declares about itself and how many terms it defines.
pub(super) struct OntologySummary {
    descriptions: Vec<String>,
    classes:      u64,
    properties:   u64,
}

impl OntologySummary {
    /// Read the summary of `home`'s ontology from its source file only.
    pub(super) async fn read(home: &OntologyHome) -> Result<Self> {
        let view = &home.view;
        let iri = &home.ontology;
        let mut descriptions = Vec::new(); // bounded: MAX_VALUES.
        for property in grapharch_core::ONTOLOGY_DESCRIPTIONS {
            descriptions = literals(view, iri, property).await?;
            if descriptions.iter().any(|value| !value.trim().is_empty()) {
                break;
            }
        }
        Ok(Self {
            descriptions,
            classes: Self::aggregate(home, &CLASSES).await?,
            properties: Self::aggregate(home, &PROPERTIES).await?,
        })
    }

    /// The terms of `classes` across the ontology's files: every one the
    /// declaring file types, and each member file's that it defines.
    async fn aggregate(home: &OntologyHome, classes: &[&str]) -> Result<u64> {
        let mut total = count(&home.view, classes, None).await?;
        for member in &home.members {
            total += count(&member.view, classes, Some(&home.ontology)).await?;
        }
        Ok(total)
    }

    /// The summary topic; `specification` is the relative link to the
    /// generated specification, or the reason there is none.
    pub(super) fn markdown(
        &self,
        specification: Result<&str, &str>,
    ) -> Result<String> {
        let mut body = String::from("## Overview\n\n");
        match specification {
            Ok(href) => {
                writeln!(body, "**[Read the specification]({href})**")?;
            },
            Err(reason) => {
                writeln!(body, "No specification is generated: {reason}.")?;
            },
        }
        body.push('\n');
        if let Some(description) = self.description() {
            writeln!(body, "{}\n", PlainText::new(description).prose())?;
        }
        writeln!(body, "{}", self.counts().label())?;
        Ok(body)
    }

    pub(super) fn description(&self) -> Option<&str> {
        self.descriptions
            .iter()
            .map(|value| value.trim())
            .find(|value| !value.is_empty())
    }

    pub(super) fn counts(&self) -> grapharch_core::specs::OntologyCounts {
        grapharch_core::specs::OntologyCounts {
            classes:    self.classes,
            properties: self.properties,
        }
    }
}

pub(super) async fn version_iri(
    view: &RevisionView,
    iri: &NamedNode,
) -> Result<Option<NamedNode>> {
    match view
        .optional_by(iri, &NamedNode::new(format!("{OWL}versionIRI"))?)
        .await?
    {
        Some(Term::NamedNode(version)) => Ok(Some(version)),
        Some(_) => anyhow::bail!("owl:versionIRI of {iri} must be an IRI"),
        None => Ok(None),
    }
}

pub(super) async fn declared_date(
    view: &RevisionView,
    iri: &NamedNode,
) -> Result<Option<String>> {
    for property in ["modified", "issued"] {
        if let Some(date) = literals(view, iri, &format!("{DCT}{property}"))
            .await?
            .into_iter()
            .find_map(|value| date(&value))
        {
            return Ok(Some(date));
        }
    }
    Ok(None)
}

pub(super) async fn licenses(
    view: &RevisionView,
    iri: &NamedNode,
) -> Result<Vec<Term>> {
    objects(view, iri, &format!("{DCT}license")).await
}

/// The `YYYY-MM-DD` date of an `xsd:date` or `xsd:dateTime` lexical form.
pub(super) fn date(value: &str) -> Option<String> {
    let day = value.get(..10)?;
    jiff::civil::Date::strptime("%Y-%m-%d", day)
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

/// How many distinct named subjects the file types with any of `classes`,
/// only those `rdfs:isDefinedBy` `ontology` when it is given.
async fn count(
    view: &RevisionView,
    classes: &[&str],
    ontology: Option<&NamedNode>,
) -> Result<u64> {
    let defined = ontology
        .map(|ontology| {
            view.pattern(
                &format!("?s <{RDFS}isDefinedBy> <{}>", ontology.as_str()),
                1,
            )
        })
        .unwrap_or_default();
    let values = classes
        .iter()
        .map(|class| format!("<{class}>"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT (COUNT(DISTINCT ?s) AS ?n) WHERE {{ VALUES ?class {{ \
             {values} }} {} {defined} FILTER(isIRI(?s)) }}",
            view.pattern("?s a ?class", 0)
        ))
        .await?;
    match rows.next().await?.as_ref().map(|row| &row["n"]) {
        Some(Term::Literal(n)) => Ok(n.value().parse()?),
        _ => Ok(0),
    }
}
