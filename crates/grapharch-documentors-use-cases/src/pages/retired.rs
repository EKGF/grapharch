//! Terms the EKGF ontologies no longer have, or have in another place. The
//! pages read only what is current, so any other statement is reported, never
//! silently without effect.
use {
    super::{
        issues::{Issues, Problem},
        sources::Sources,
        vocabulary::RDF_TYPE,
    },
    anyhow::Result,
    grapharch_core::view::RevisionView,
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

const TERMS: [Retired; 51] = [
    retired("api#slug", "annotation#slug"),
    retired("concept#concept", "data-element#dataElement"),
    retired("concept#hasTerm", "data-element#manifestation"),
    retired(
        "concept#preferredTerm",
        "data-element#preferredBusinessTerm",
    ),
    retired(
        "lifecycle#hasState",
        "lifecycle#inState with a lifecycle#StateTransition",
    ),
    retired("sdlc#status", "lifecycle#inState"),
    retired(
        "specification-by-example/conceptValue",
        "specification-by-example#dataElementValue",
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
        "data-element#dataElement",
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
    retired("story#hasInput", "story#input"),
    retired("story#hasOutcome", "story#contributesTo"),
    retired("story#hasOutput", "story#output"),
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
        "data-element#usedInUseCase",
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
        "data-element#ownsDataElementSet",
    ),
    retired(
        "use-case#usesConcept",
        "data-element#usedInUseCase on the data element",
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
    // The names from before a data element concept became a data element.
    retired(
        "concept#ConceptManifestation",
        "data-element#DataElementManifestation",
    ),
    retired(
        "concept#ConceptSet",
        "data-element#DataElementSet",
    ),
    retired(
        "concept#DataElementConcept",
        "data-element#DataElement",
    ),
    retired("concept#hasConcept", "data-element#dataElement"),
    retired(
        "concept#hasManifestation",
        "data-element#manifestation",
    ),
    retired(
        "concept#inConceptSet",
        "data-element#inDataElementSet",
    ),
    retired(
        "concept#ownsConceptSet",
        "data-element#ownsDataElementSet",
    ),
    retired(
        "specification-by-example#conceptValue",
        "specification-by-example#dataElementValue",
    ),
    retired(
        "specification-by-example#ConceptValue",
        "specification-by-example#DataElementValue",
    ),
    retired("story#hasInputConcept", "story#input"),
    retired("story#hasOutputConcept", "story#output"),
    retired("story#hasDependentConcept", "story#dependent"),
    retired("story#hasConceptUsage", "story#dataElementUsage"),
    retired(
        "story#StoryConceptUsage",
        "story#StoryDataElementUsage",
    ),
];

/// The terms that moved from `concept#` to `data-element#` with their name.
const MOVED: [&str; 63] = [
    "Abbreviation",
    "BusinessTerm",
    "CypherIdentifierManifestation",
    "Description",
    "FullPluralBusinessTerm",
    "FullSingularBusinessTerm",
    "GraphPatternPosition",
    "GraphTemplatePosition",
    "JSONFieldManifestation",
    "JavaIdentifierManifestation",
    "JavaScriptIdentifierManifestation",
    "LegacyTemplateManifestationShape",
    "LiteralDatatypeManifestation",
    "ManifestationOccurrence",
    "OWLAxiomManifestation",
    "OWLClassManifestation",
    "OWLNamedIndividualManifestation",
    "OWLPropertyManifestation",
    "OccurrenceContainmentShape",
    "OccurrenceSightingShape",
    "ParameterPosition",
    "ProjectionPosition",
    "PythonIdentifierManifestation",
    "RDFPredicateManifestation",
    "RDFSClassManifestation",
    "RawSourceFieldManifestation",
    "SHACLShapeManifestation",
    "SHACLShapeSetManifestation",
    "SKOSConceptManifestation",
    "SKOSConceptSchemeManifestation",
    "SPARQLResultColumnManifestation",
    "SPARQLVariableManifestation",
    "SQLColumnManifestation",
    "SQLTableManifestation",
    "SourceCodeIdentifierManifestation",
    "StatementPosition",
    "StatementPositionShape",
    "Tagline",
    "TechnicalManifestation",
    "TemplateLanguage",
    "TemplateLanguageShape",
    "TemplateParameterManifestation",
    "TemplateParameterManifestationShape",
    "URIParameterManifestation",
    "foundIn",
    "manifestationResource",
    "manifestationValue",
    "occurrenceOf",
    "occursWithin",
    "preferredBusinessTerm",
    "preferredManifestation",
    "preferredQueryParameterManifestation",
    "preferredResultColumnManifestation",
    "sourceColumn",
    "sourceCommit",
    "sourceLine",
    "sourcePath",
    "sourceRepository",
    "sourceSystem",
    "statementPosition",
    "taxonomyKind",
    "templateLanguage",
    "usedInUseCase",
];

const MOVED_FROM: &str = "concept#";
const MOVED_TO: &str = "data-element#";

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
        .chain(
            MOVED
                .iter()
                .map(|name| format!("<{ONTOLOGIES}{MOVED_FROM}{name}>")),
        )
        .collect::<Vec<_>>() // bounded: TERMS and MOVED.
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
            term.strip_prefix(MOVED_FROM)
                .filter(|name| MOVED.contains(name))
                .map(|name| format!("{term} (now {MOVED_TO}{name})"))
        })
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

/// Report the files with a retired use of a term, and the uses of each.
pub(super) async fn report(
    view: &RevisionView,
    project: &NamedNode,
    issues: &mut Issues,
) -> Result<()> {
    let mut used: BTreeMap<String, BTreeSet<String>> = BTreeMap::new(); // bounded: the collected files, TERMS, MOVED and MISPLACED each.
    for found in uses(view) {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?term ?source WHERE {{ {found} {} }}",
                Sources::collected()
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
    let sources = Sources::read(view).await?;
    for (source, terms) in used {
        let path = sources.path(&source);
        let terms = terms.into_iter().collect::<Vec<_>>().join(", "); // bounded: TERMS, MOVED and MISPLACED.
        issues.add(
            Problem::RetiredTerm,
            sources.distribution(&source).unwrap_or(project),
            format!(
                "{path} uses terms that {ONTOLOGIES} no longer has, or has in \
                 another place, so what it states with them is not shown: \
                 {terms}"
            ),
        );
    }
    Ok(())
}
