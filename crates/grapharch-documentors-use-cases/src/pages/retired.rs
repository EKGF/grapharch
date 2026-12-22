//! Terms the EKGF ontologies no longer have. The pages read only current
//! terms, so a statement with a retired one is reported, never silently
//! without effect.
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

const TERMS: [Retired; 35] = [
    retired("api#slug", "annotation#slug"),
    retired("concept#concept", "concept#hasConcept"),
    retired("concept#hasTerm", "concept#hasManifestation"),
    retired(
        "concept#preferredTerm",
        "concept#preferredBusinessTerm",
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

/// A collected file, as an issue names it.
struct File {
    path:         String,
    distribution: NamedNode,
}

/// The files that use a retired term, with the terms each uses.
pub(super) async fn report(
    view: &RevisionView,
    project: &NamedNode,
    issues: &mut Issues,
) -> Result<()> {
    let mut used: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new(); // bounded: the collected files, TERMS each.
    for statement in ["?s ?term ?o", "?s a ?term"] {
        let terms = TERMS
            .iter()
            .map(|retired| format!("<{ONTOLOGIES}{}>", retired.term))
            .collect::<Vec<_>>() // bounded: TERMS.
            .join(" ");
        let statement = statement.replace(" a ", &format!(" <{RDF_TYPE}> "));
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?term ?source WHERE {{ VALUES ?term {{ \
                 {terms} }} {} GRAPH <{CONTROL}> {{ {} ?_attempt0 {} \
                 \"collect\" ; {} ?source }} }}",
                view.pattern(&statement, 0),
                Dataset::logical_attempt(0),
                term("stage"),
                term("source")
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(found), Term::Literal(source)) =
                (&row["term"], &row["source"])
            else {
                continue;
            };
            if let Some(retired) = TERMS.iter().find(|retired| {
                found.as_str().strip_prefix(ONTOLOGIES) == Some(retired.term)
            }) {
                used.entry(source.value().to_owned())
                    .or_default()
                    .insert(retired.term);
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
        let terms = TERMS
            .iter()
            .filter(|retired| terms.contains(retired.term))
            .map(|retired| format!("{} (now {})", retired.term, retired.now))
            .collect::<Vec<_>>() // bounded: TERMS.
            .join(", ");
        issues.add(
            Problem::RetiredTerm,
            file.map_or(project, |file| &file.distribution),
            format!(
                "{path} uses terms that {ONTOLOGIES} no longer has, so what \
                 it states with them is not shown: {terms}"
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
