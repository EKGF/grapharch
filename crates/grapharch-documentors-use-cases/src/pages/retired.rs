//! Terms the EKGF ontologies no longer have, or have in another place. The
//! pages read only what is current, so any other statement is reported, never
//! silently without effect.
use {
    super::{
        issues::{Issues, Problem},
        vocabulary::{FILE_PATH, RDF_TYPE},
    },
    anyhow::Result,
    grapharch_core::{
        dataset::{CONTROL, Dataset},
        namespace::term,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet},
};

const ONTOLOGIES: &str = "https://ekgf.org/ontology/";

/// A retired term beneath [`ONTOLOGIES`], and what says the same now.
struct Retired {
    term: &'static str,
    now:  &'static str,
}

const fn retired(term: &'static str, now: &'static str) -> Retired {
    Retired { term, now }
}

const TERMS: [Retired; 37] = [
    retired("api#slug", "annotation#slug"),
    retired("concept#concept", "concept#hasConcept"),
    retired("concept#hasTerm", "concept#hasManifestation"),
    retired(
        "concept#preferredTerm",
        "concept#preferredBusinessTerm",
    ),
    retired(
        "lifecycle#hasState",
        "lifecycle#inState with a lifecycle#StateTransition",
    ),
    retired("sdlc#status", "lifecycle#inState"),
    retired(
        "specification-by-example/conceptValue",
        "specification-by-example#conceptValue",
    ),
    retired(
        "specification-by-example/dataset",
        "specification-by-example#dataset",
    ),
    retired(
        "specification-by-example/given",
        "specification-by-example#given",
    ),
    retired(
        "specification-by-example/hasScenario",
        "specification-by-example#hasScenario",
    ),
    retired(
        "specification-by-example/key",
        "concept#hasConcept",
    ),
    retired(
        "specification-by-example/then",
        "specification-by-example#then",
    ),
    retired(
        "specification-by-example/value",
        "specification-by-example#value",
    ),
    retired(
        "specification-by-example/when",
        "specification-by-example#when",
    ),
    retired("story#hasImplementation", "story#implementedBy"),
    retired("story#hasInput", "story#hasInputConcept"),
    retired("story#hasOutcome", "story#contributesTo"),
    retired("story#hasOutput", "story#hasOutputConcept"),
    retired("story#hasPersona", "story#playedBy"),
    retired(
        "story#implementationOf",
        "story#implementedBy on the story",
    ),
    retired("use-case#hasLifecycleState", "lifecycle#inState"),
    retired("use-case#hasOutcome", "outcome#hasOutcome"),
    retired(
        "use-case#involvesPersona",
        "persona#involvedInUseCase on the persona",
    ),
    retired(
        "use-case#isInvolvedInUseCase",
        "persona#involvedInUseCase",
    ),
    retired("use-case#isPartOf", "use-case#partOf"),
    retired(
        "use-case#isUsedInUseCase",
        "concept#usedInUseCase",
    ),
    retired("use-case#isUsedIn", "use-case#usedIn"),
    retired("use-case#lifecycleOrder", "lifecycle#order"),
    retired("use-case#lifecyclePhase", "lifecycle#phase"),
    retired(
        "use-case#outcomeLink",
        "outcome#useCase on an outcome#OutcomeRelationship",
    ),
    retired(
        "use-case#ownsConceptSet",
        "concept#ownsConceptSet",
    ),
    retired(
        "use-case#usesConcept",
        "concept#usedInUseCase on the concept",
    ),
    // Classes, which are stated with rdf:type.
    retired("dataset/Dataset", "dcat:Dataset"),
    retired(
        "specification-by-example/Scenario",
        "specification-by-example#Scenario",
    ),
    retired(
        "story#MandatoryParameter",
        "story#StoryInput with story#isMandatory true",
    ),
    retired("story#OptionalParameter", "story#StoryInput"),
    retired("use-case#LifecycleState", "lifecycle#State"),
];

/// A term beneath [`ONTOLOGIES`] that is still there, stated where its
/// current domain and range have no place for it.
struct Misplaced {
    term:    &'static str,
    place:   &'static str,
    now:     &'static str,
    /// What holds of a statement `?s ?p ?o` that is in place.
    current: &'static str,
}

const MISPLACED: [Misplaced; 2] = [
    Misplaced {
        term:    "story#providedBy",
        place:   "on an input or anything else that is not a story",
        now:     "story#providedBy on the story",
        current: "?s a <https://ekgf.org/ontology/story#Story>",
    },
    Misplaced {
        term:    "lifecycle#inState",
        place:   "with a state",
        now:     "lifecycle#inState with a lifecycle#StateTransition that has \
                  the state as its lifecycle#currentState",
        current: "?o <https://ekgf.org/ontology/lifecycle#currentState> \
                  ?_state",
    },
];

/// The patterns that find every retired use, each with `?term` bound.
fn uses(view: &RevisionView) -> Vec<String> {
    let terms = TERMS
        .iter()
        .map(|retired| format!("<{ONTOLOGIES}{}>", retired.term))
        .collect::<Vec<_>>() // bounded: TERMS.
        .join(" ");
    let gone = ["?s ?term ?o".to_owned(), format!("?s <{RDF_TYPE}> ?term")];
    gone.iter()
        .map(|statement| {
            format!(
                "VALUES ?term {{ {terms} }} {}",
                view.pattern(statement, 0)
            )
        })
        .chain(MISPLACED.iter().map(|misplaced| {
            format!(
                "VALUES ?term {{ <{ONTOLOGIES}{}> }} {} FILTER NOT EXISTS {{ \
                 {} }}",
                misplaced.term,
                view.pattern("?s ?term ?o", 0),
                view.pattern(misplaced.current, 1)
            )
        }))
        .collect() // bounded: MISPLACED and two more.
}

/// A retired use of `term`, and what says the same now.
fn replaced(term: &str) -> Option<String> {
    let term = term.strip_prefix(ONTOLOGIES)?;
    TERMS
        .iter()
        .find(|retired| retired.term == term)
        .map(|retired| format!("{term} (now {})", retired.now))
        .or_else(|| {
            MISPLACED
                .iter()
                .find(|misplaced| misplaced.term == term)
                .map(|misplaced| {
                    format!(
                        "{term} {} (now {})",
                        misplaced.place, misplaced.now
                    )
                })
        })
}

/// A collected file, as an issue names it.
struct File {
    path:         String,
    distribution: NamedNode,
}

/// Report the files with a retired use of a term, and the uses of each.
pub(super) async fn report(
    view: &RevisionView,
    project: &NamedNode,
    issues: &mut Issues,
) -> Result<()> {
    let mut used: BTreeMap<String, BTreeSet<String>> = BTreeMap::new(); // bounded: the collected files, TERMS and MISPLACED each.
    for found in uses(view) {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?term ?source WHERE {{ {found} GRAPH \
                 <{CONTROL}> {{ {} ?_attempt0 {} \"collect\" ; {} ?source }} \
                 }}",
                Dataset::logical_attempt(0),
                term("stage"),
                term("source")
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            if let (Term::NamedNode(found), Term::Literal(source)) =
                (&row["term"], &row["source"]) &&
                let Some(replaced) = replaced(found.as_str())
            {
                used.entry(source.value().to_owned())
                    .or_default()
                    .insert(replaced);
            }
        }
    }
    if used.is_empty() {
        return Ok(());
    }
    let files = files(view).await?;
    // Every collected path is beneath the root of the paths that are known.
    let root = files
        .iter()
        .find_map(|(source, file)| source.strip_suffix(file.path.as_str()));
    for (source, terms) in used {
        let file = files.get(&source);
        let path = file.map_or_else(
            || {
                root.and_then(|root| source.strip_prefix(root))
                    .unwrap_or(&source)
            },
            |file| file.path.as_str(),
        );
        let terms = terms.into_iter().collect::<Vec<_>>().join(", "); // bounded: TERMS and MISPLACED.
        issues.add(
            Problem::RetiredTerm,
            file.map_or(project, |file| &file.distribution),
            format!(
                "{path} uses terms that {ONTOLOGIES} no longer has, or has in \
                 another place, so what it states with them is not shown: \
                 {terms}"
            ),
        );
    }
    Ok(())
}

/// The collected files by the source they were read from.
async fn files(view: &RevisionView) -> Result<BTreeMap<String, File>> {
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?source ?path ?file WHERE {{ {} }} ORDER BY \
             ?source ?path ?file",
            view.pattern(
                &format!(
                    "?file <{FILE_PATH}> ?path ; {} ?contribution . \
                     ?contribution {} ?source",
                    term("contribution"),
                    term("source")
                ),
                0
            )
        ))
        .await?;
    let mut files = BTreeMap::new(); // bounded: one per collected file.
    while let Some(row) = rows.next().await? {
        if let (
            Term::Literal(source),
            Term::Literal(path),
            Term::NamedNode(distribution),
        ) = (&row["source"], &row["path"], &row["file"])
        {
            files.entry(source.value().to_owned()).or_insert_with(|| {
                File {
                    path:         path.value().to_owned(),
                    distribution: distribution.clone(),
                }
            });
        }
    }
    Ok(files)
}
