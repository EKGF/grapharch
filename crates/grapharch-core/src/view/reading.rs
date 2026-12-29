//! One value of a subject that several files describe.
//!
//! A page can be about a resource that an RDF file describes too, such as an
//! ontology, and then both state a title of one subject. Neither is wrong.
//! What is shown as the page has the value of the page's own file; what names
//! the resource has the value of the other files.
//!
//! Data can also name one thing twice in one language. That never ends a
//! build: everything shows the same one, the first in alphabetical order, and
//! a quality issue names the places. Only the project's own configuration has
//! to be unambiguous.
use {
    super::{Dataset, RevisionView},
    crate::{
        Mistake,
        dataset::{CONTROL, Stage},
        language_range::LanguageRange,
        namespace::{NAMESPACE, RDF_TYPE, term},
        vocabulary::TERM_ANNOTATIONS,
    },
    anyhow::{Result, bail},
    oxrdf::{Literal, NamedNode, Term, vocab::xsd},
};

/// Who states a value, in the order that a page reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum StatedBy {
    /// The file that makes the page.
    Page,
    /// Another file.
    File,
    /// GraphArch, which places pages for example.
    GraphArch,
}

/// The languages of a value, in the order that a website prefers them. Its
/// own language is English.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tongue {
    English,
    /// Such as `en-GB`.
    EnglishOf(String),
    Unstated,
    Other(String),
    /// Text without any characters, or no text.
    Nothing,
}

impl Tongue {
    fn of(value: &Term) -> Self {
        let Term::Literal(literal) = value else {
            return Self::Nothing;
        };
        if literal.value().trim().is_empty() {
            return Self::Nothing;
        }
        let Some(tag) = literal.language().map(str::to_ascii_lowercase) else {
            return Self::Unstated;
        };
        if tag == "en" {
            Self::English
        } else if LanguageRange::english().matches_tag(&tag) {
            Self::EnglishOf(tag)
        } else {
            Self::Other(tag)
        }
    }
}

/// How the classes start whose resources GraphArch arranges pages by, each
/// with one name and one description.
const ARRANGES: [&str; 3] = [
    "https://ekgf.org/ontology/use-case#",
    "https://ekgf.org/ontology/artifact-governance#",
    "https://raw.githubusercontent.com/EKGF/ontology-maturity-model/main/maturity-model.ttl#",
];
/// An ontology has one name, and any number of paragraphs that describe it.
const ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";

/// The classes of what GraphArch makes of a file, which configures nothing.
const CONTENT: [&str; 5] =
    ["Page", "Topic", "Fragment", "TextAsset", "BinaryAsset"];

/// Where a value comes among those that a subject has for one property: by
/// language, and then in alphabetical order.
fn place(value: &Term) -> (Tongue, String) {
    let text = match value {
        Term::Literal(text) => text.value().to_owned(),
        other => other.to_string(),
    };
    (Tongue::of(value), text)
}

#[derive(Clone, Debug)]
struct StatedValue {
    by:    StatedBy,
    value: Term,
}

/// Every value of one property of one subject, with who states it.
struct StatedValues(
    // bounded: what the files of a project state of one subject.
    Vec<StatedValue>,
);

impl StatedValues {
    async fn read(
        view: &RevisionView,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Self> {
        let mut rows = view
            .dataset
            .select(format!(
                "SELECT DISTINCT ?value ?path ?stage WHERE {{ {} GRAPH \
                 <{CONTROL}> {{ {} ?_attempt0 {} ?stage }} {} }}",
                view.pattern(&format!("{subject} {predicate} ?value"), 0),
                Dataset::logical_attempt(0),
                term("stage"),
                Dataset::logical_optional(
                    &format!("{subject} {} ?path", term("sourcePath")),
                    0
                )
            ))
            .await?;
        let mut values = Vec::new(); // bounded: as the field.
        while let Some(row) = rows.next().await? {
            let Term::Literal(stage) = &row["stage"] else {
                bail!("a contribution without a stage")
            };
            values.push(StatedValue {
                by:    if row.get("path").is_some() {
                    StatedBy::Page
                } else if stage.value() == Stage::Collect.name() {
                    StatedBy::File
                } else {
                    StatedBy::GraphArch
                },
                value: row["value"].clone(),
            });
        }
        Ok(Self(values))
    }

    /// The values of the other files, or else those of the page.
    fn into_resource(self) -> Vec<Term> {
        let others = self.0.iter().any(|stated| stated.by != StatedBy::Page);
        let mut values: Vec<_> = self
            .0
            .into_iter()
            .filter(|stated| !others || stated.by != StatedBy::Page)
            .map(|stated| stated.value)
            .collect(); // bounded: as the field.
        values.sort_by_cached_key(place);
        values.dedup();
        values
    }

    /// Every value, the one that the page shows first.
    fn into_page(mut self) -> Vec<Term> {
        self.0.sort_by_cached_key(|stated| {
            let (tongue, text) = place(&stated.value);
            (tongue == Tongue::Nothing, stated.by, tongue, text)
        });
        self.0.into_iter().map(|stated| stated.value).collect() // bounded: as the field.
    }
}

/// Of text in several languages, only that in the website's language.
fn in_one_language(mut values: Vec<Term>) -> Vec<Term> {
    let text = |value: &Term| {
        match value {
            Term::Literal(text) => {
                text.language().is_some() || text.datatype() == xsd::STRING
            },
            _ => false,
        }
    };
    if values.iter().all(text) {
        let first = values.first().map(Tongue::of);
        values.retain(|value| Some(Tongue::of(value)) == first);
    }
    values
}

impl RevisionView {
    pub const COMMENT: &'static str =
        "http://www.w3.org/2000/01/rdf-schema#comment";
    pub const DESCRIPTION: &'static str =
        "http://purl.org/dc/terms/description";
    pub const LABEL: &'static str =
        "http://www.w3.org/2000/01/rdf-schema#label";
    pub const PREFERRED: &'static str =
        "http://www.w3.org/2004/02/skos/core#prefLabel";
    pub const TITLE: &'static str = "http://purl.org/dc/terms/title";

    /// Only the matches of `?subject ?predicate` of which a publication shows
    /// one text: titles, and the names and descriptions of what it arranges
    /// pages by. A reference shows every label and description of a term, and
    /// an introduction every description of its ontology.
    pub fn shown_once(&self, index: u16) -> String {
        format!("FILTER({})", self.is_shown_once(index))
    }

    /// The condition of [`Self::shown_once`].
    pub fn is_shown_once(&self, index: u16) -> String {
        let of_kind = |kinds: &[&str]| {
            let kind = kinds
                .iter()
                .map(|kind| {
                    format!("STRSTARTS(STR(?_kind{index}), \"{kind}\")")
                })
                .collect::<Vec<_>>() // bounded: `kinds`.
                .join(" || ");
            let stated = self.pattern(
                &format!("?subject <{RDF_TYPE}> ?_kind{index}"),
                index,
            );
            format!("EXISTS {{ {stated} FILTER({kind}) }}")
        };
        let [label, preferred, title, description, comment] = [
            Self::LABEL,
            Self::PREFERRED,
            Self::TITLE,
            Self::DESCRIPTION,
            Self::COMMENT,
        ];
        format!(
            "(?predicate = <{title}> || (?predicate IN (<{label}>, \
             <{preferred}>) && {}) || (?predicate IN (<{label}>, \
             <{preferred}>, <{description}>, <{comment}>) && {}))",
            of_kind(&[ONTOLOGY]),
            of_kind(&ARRANGES),
        )
    }

    /// Leave out what the file of a page about `subject` states from the
    /// matches of the [`Self::pattern`] with the same `index`: the title of a
    /// page and that of what it is about do not compete.
    pub fn beside_page(subject: &str, index: u16) -> String {
        format!(
            "FILTER NOT EXISTS {{ GRAPH ?_physical{index} {{ {subject} {} \
             ?_page{index} }} }}",
            term("sourcePath")
        )
    }

    /// Whether `subject` is a resource of the project's configuration, such
    /// as a target: a file gives it a class of GraphArch.
    pub async fn is_configuration(&self, subject: &NamedNode) -> Result<bool> {
        let classes = self
            .values_beside_page(subject, &NamedNode::new_unchecked(RDF_TYPE))
            .await?;
        Ok(classes.iter().any(|class| {
            matches!(
                class,
                Term::NamedNode(class)
                    if class
                        .as_str()
                        .strip_prefix(NAMESPACE)
                        .is_some_and(|class| !CONTENT.contains(&class))
            )
        }))
    }

    /// Read an optional singleton for a fully qualified RDF predicate, of
    /// `subject` as a resource: what the file of a page about it states
    /// counts when no other file has a value. Several names or descriptions
    /// in one language are an error in the project's configuration; in data
    /// the first in alphabetical order counts.
    pub async fn optional_by(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Option<Term>> {
        let mut rows = self.objects_by(subject, predicate).await?;
        let Some(first) = rows.next().await? else {
            return Ok(None);
        };
        if rows.next().await?.is_none() {
            return Ok(Some(first["value"].clone()));
        }
        drop(rows);
        let values = in_one_language(
            StatedValues::read(self, subject, predicate)
                .await?
                .into_resource(),
        );
        if values.len() > 1 &&
            (!TERM_ANNOTATIONS.contains(&predicate.as_str()) ||
                self.is_configuration(subject).await?)
        {
            return self
                .refuse(Mistake::several(subject, predicate, values))
                .await;
        }
        Ok(values.into_iter().next())
    }

    /// The values that `subject` has as a page, the one to show first: that
    /// of the page's own file, then those of other files. Of several
    /// languages the website's comes first, and then no language. The order
    /// is the same in every build.
    pub async fn page_values(
        &self,
        page: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Vec<Term>> {
        let mut rows = self.objects_by(page, predicate).await?;
        let mut values = Vec::new(); // bounded: two.
        while values.len() < 2 &&
            let Some(row) = rows.next().await?
        {
            values.push(row["value"].clone());
        }
        if values.len() < 2 {
            return Ok(values);
        }
        drop(rows);
        Ok(StatedValues::read(self, page, predicate).await?.into_page())
    }

    /// The text that `page` shows for `predicate`.
    pub async fn page_text(
        &self,
        page: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Option<Literal>> {
        Ok(self
            .page_values(page, predicate)
            .await?
            .into_iter()
            .find_map(|value| {
                match value {
                    Term::Literal(text) => Some(text),
                    _ => None,
                }
            }))
    }

    /// How `page` is placed or shown according to `property`: the first value
    /// that `read` accepts. A collected page always has a value, `default`
    /// when its file states none, so that one counts last.
    pub async fn page_setting<T>(
        &self,
        page: &NamedNode,
        property: &str,
        default: Option<&str>,
        read: impl Fn(&Term) -> Option<T>,
    ) -> Result<Option<T>> {
        let mut values = self.page_values(page, &term(property)).await?;
        // A stable sort: the others keep their order.
        values.sort_by_key(|value| {
            matches!(value, Term::Literal(text) if Some(text.value()) == default)
        });
        if values.is_empty() {
            return Ok(None);
        }
        match values.iter().find_map(read) {
            Some(value) => Ok(Some(value)),
            None => {
                bail!(
                    "{page} ga:{property} has no usable value: {}",
                    values[0]
                )
            },
        }
    }

    /// The values that files other than that of a page about `subject` state,
    /// for a name or description of the subject itself. The one to show first
    /// is first.
    pub async fn values_beside_page(
        &self,
        subject: &NamedNode,
        predicate: &NamedNode,
    ) -> Result<Vec<Term>> {
        let mut rows = self.objects_by(subject, predicate).await?;
        let mut values = Vec::new(); // bounded: what files state of one subject.
        while let Some(row) = rows.next().await? {
            values.push(row["value"].clone());
        }
        drop(rows);
        values.sort_by_cached_key(place);
        if values.is_empty() ||
            self.objects(subject, "sourcePath")
                .await?
                .next()
                .await?
                .is_none()
        {
            return Ok(values);
        }
        let mut beside: Vec<_> = StatedValues::read(self, subject, predicate)
            .await?
            .0
            .into_iter()
            .filter(|stated| stated.by != StatedBy::Page)
            .map(|stated| stated.value)
            .collect(); // bounded: as `values`.
        beside.sort_by_cached_key(place);
        beside.dedup();
        Ok(beside)
    }
}

#[cfg(test)]
mod tests;
