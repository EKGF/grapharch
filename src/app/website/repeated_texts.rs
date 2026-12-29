//! Names and descriptions that ordinary data states twice in one language.
//! Where GraphArch shows one, every part of a publication shows the same, the
//! first in alphabetical order. One issue names the places of all of them.
use {
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::{CONTROL, Dataset, Stage},
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        namespace::term,
        source_file::SourceRoot,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_rdf_io::{
        MAX_RDF_BYTES,
        rdf::{Head, ReadBounds, SourceSyntax, StatementLines, TextStatement},
    },
    oxrdf::{Literal, NamedNode, Term},
    std::{
        collections::{BTreeMap, BTreeSet},
        num::NonZeroUsize,
    },
};

const PROCESSOR: &str = "urn:grapharch:repeated-texts";
const CODE: &str = "text-stated-twice";
/// Most texts that are looked up in their files.
const MAX_TEXTS: usize = 1024;
/// Most texts one issue lists.
const LISTED: usize = 8;
/// Most characters of a text that an issue shows.
const SHOWN: usize = 80;

/// Texts of one property of one subject in one language.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Texts {
    subject:   NamedNode,
    predicate: NamedNode,
    /// In lower case; empty without a language.
    language:  String,
}

/// A text and the file that states it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    text: String,
    file: String,
    line: Option<u32>,
}

impl Place {
    fn location(&self) -> SourceLocation {
        match self.line {
            Some(line) => SourceLocation::line(&self.file, line),
            None => SourceLocation::file(&self.file),
        }
    }

    fn shown(&self) -> String {
        let mut text: String = self
            .text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(SHOWN + 1)
            .collect();
        if text.chars().count() > SHOWN {
            text.pop();
            text.push('…');
        }
        format!("\"{text}\"")
    }

    fn describe(&self) -> String {
        match self.line {
            Some(line) => {
                format!("{} in {} (line {line})", self.shown(), self.file)
            },
            None => format!("{} in {}", self.shown(), self.file),
        }
    }
}

impl Texts {
    fn issue(&self, places: &[Place]) -> Option<Diagnostic> {
        let first = places.first()?;
        // One text in two files does not compete with itself.
        let second = places.iter().find(|place| place.text != first.text)?;
        let (property, one) = match self.predicate.as_str() {
            RevisionView::TITLE => ("dct:title", "title"),
            RevisionView::DESCRIPTION => ("dct:description", "description"),
            RevisionView::LABEL => ("rdfs:label", "label"),
            RevisionView::COMMENT => ("rdfs:comment", "comment"),
            _ => ("skos:prefLabel", "label"),
        };
        let mut listed: Vec<_> =
            places.iter().take(LISTED).map(Place::describe).collect(); // bounded: LISTED.
        if places.len() > LISTED {
            listed.push(format!("{} more", places.len() - LISTED));
        }
        let language = if self.language.is_empty() {
            "without a language".to_owned()
        } else {
            format!("in the language {}", self.language)
        };
        Some(
            Diagnostic::new(
                Severity::Warning,
                CODE,
                format!(
                    "{} has more than one {property} {language}: {}. Wherever \
                     one {one} is shown it is the first in alphabetical \
                     order, {}",
                    self.subject,
                    listed.join(", "),
                    first.shown()
                ),
                self.subject.as_str(),
            )
            .at(second.location())
            .suggest(format!(
                "Keep one {one}, or give each another language"
            )),
        )
    }
}

/// Report the names and descriptions that the collected files state twice.
pub(crate) async fn report(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
) -> Result<()> {
    let snapshot = dataset.snapshot_collected_for(project).await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    let mut repeated = read(&view).await?;
    if let Some(root) = writer.root() {
        locate(root, &mut repeated).await?;
    }
    let mut stream = writer
        .begin_stage(
            project,
            PROCESSOR,
            project,
            snapshot.as_str(),
            Stage::Document,
        )
        .await?;
    let result: Result<()> = async {
        let observer =
            Observer { project, processor: PROCESSOR, source: project };
        for (texts, places) in &repeated {
            if view.is_configuration(&texts.subject).await? {
                // Reading it ends the build.
                continue;
            }
            if let Some(issue) = texts.issue(places) {
                observer
                    .contribute(&mut stream, &texts.subject, issue)
                    .await?;
            }
        }
        Ok(())
    }
    .await;
    if let Err(error) = result {
        stream.abort().await?;
        return Err(error);
    }
    stream.complete().await
}

/// The texts that compete, each with its places in alphabetical order.
async fn read(view: &RevisionView) -> Result<BTreeMap<Texts, Vec<Place>>> {
    let statement = view.pattern("?subject ?predicate ?value", 0);
    let other = view.pattern("?subject ?predicate ?other", 1);
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?subject ?predicate ?value ?origin WHERE {{ \
             VALUES ?predicate {{ <{}> <{}> <{}> <{}> <{}> }} {statement} {} \
             {} GRAPH <{CONTROL}> {{ {} ?_attempt0 {} ?origin }} \
             FILTER(isIRI(?subject) && isLiteral(?value)) FILTER EXISTS {{ \
             {other} {} FILTER(isLiteral(?other) && !sameTerm(?other, ?value) \
             && LCASE(LANG(?other)) = LCASE(LANG(?value))) }} }} ORDER BY \
             ?subject ?predicate ?value ?origin LIMIT {MAX_TEXTS}",
            RevisionView::TITLE,
            RevisionView::DESCRIPTION,
            RevisionView::LABEL,
            RevisionView::PREFERRED,
            RevisionView::COMMENT,
            view.shown_once(92),
            RevisionView::beside_page("?subject", 0),
            Dataset::logical_attempt(0),
            term("source"),
            RevisionView::beside_page("?subject", 1),
        ))
        .await?;
    let mut found = Vec::new(); // bounded: MAX_TEXTS.
    while let Some(row) = rows.next().await? {
        let (
            Term::NamedNode(subject),
            Term::NamedNode(predicate),
            Term::Literal(text),
            Term::Literal(origin),
        ) = (
            &row["subject"],
            &row["predicate"],
            &row["value"],
            &row["origin"],
        )
        else {
            bail!("a repeated text must have a subject and a source")
        };
        found.push((
            Texts {
                subject:   subject.clone(),
                predicate: predicate.clone(),
                language:  text
                    .language()
                    .unwrap_or_default()
                    .to_ascii_lowercase(),
            },
            text.value().to_owned(),
            origin.value().to_owned(),
        ));
    }
    drop(rows);
    let mut repeated = BTreeMap::<Texts, Vec<Place>>::new(); // bounded: `found`.
    for (texts, text, origin) in found {
        let file = view.location_of(&origin).await?;
        repeated.entry(texts).or_default().push(Place {
            text,
            file,
            line: None,
        });
    }
    for places in repeated.values_mut() {
        places.sort();
    }
    Ok(repeated)
}

/// Find the lines of the texts in their files beneath `root`. A file from
/// somewhere else, or in a syntax without statements, has none.
async fn locate(
    root: &SourceRoot,
    repeated: &mut BTreeMap<Texts, Vec<Place>>,
) -> Result<()> {
    let files: BTreeSet<String> = repeated
        .values()
        .flatten()
        .map(|place| place.file.clone())
        .collect(); // bounded: MAX_TEXTS.
    for file in files {
        let path = root.directory().join(&file);
        let Ok(found) = async_fs_io::metadata(&path).await else {
            continue;
        };
        if !found.is_file() || found.len() > MAX_RDF_BYTES {
            continue;
        }
        let Some(SourceSyntax::Rdf(syntax)) =
            SourceSyntax::detect(&path, &Head::of_file(&path).await?)
        else {
            continue;
        };
        let document =
            async_fs_io::read_bounded(&path, MAX_RDF_BYTES as usize).await?;
        let mut places = Vec::new(); // bounded: MAX_TEXTS.
        let mut wanted = Vec::new(); // bounded: MAX_TEXTS.
        for (texts, stated) in repeated.iter_mut() {
            for place in stated.iter_mut().filter(|place| place.file == file) {
                wanted.push(TextStatement {
                    subject:   texts.subject.clone(),
                    predicate: texts.predicate.clone(),
                    text:      if texts.language.is_empty() {
                        Literal::new_simple_literal(&place.text)
                    } else {
                        Literal::new_language_tagged_literal(
                            &place.text,
                            &texts.language,
                        )?
                    },
                });
                places.push(place);
            }
        }
        let base = root.file(&path).base()?;
        let limit = NonZeroUsize::new(document.len().max(1))
            .expect("at least one byte");
        let lines = StatementLines::of(
            &document,
            syntax,
            base.as_str(),
            ReadBounds::for_document(limit),
            &wanted,
        )
        .await?;
        for (place, line) in places.into_iter().zip(lines) {
            place.line = line.and_then(|line| u32::try_from(line).ok());
        }
    }
    Ok(())
}
