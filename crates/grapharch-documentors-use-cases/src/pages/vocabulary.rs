//! The terms of use cases, stories and what they refer to.
pub(super) const RDF_TYPE: &str = grapharch_core::namespace::RDF_TYPE;

macro_rules! terms {
    ($($name:ident = $namespace:literal $local:literal;)*) => {
        $(pub(super) const $name: &str = concat!($namespace, $local);)*
        /// Every property the pages read, whatever its subject.
        pub(super) const PROPERTIES: &[&str] = &[$($name),*];
    };
}

terms! {
    API_SLUG = "https://ekgf.org/ontology/api#" "slug";
    ANNOTATION_SLUG = "https://ekgf.org/ontology/annotation#" "slug";
    UC_STEREOTYPE = "https://ekgf.org/ontology/use-case#" "hasStereoType";
    UC_PART_OF = "https://ekgf.org/ontology/use-case#" "isPartOf";
    UC_USED_BY = "https://ekgf.org/ontology/use-case#" "isUsedIn";
    UC_OUTCOME = "https://ekgf.org/ontology/use-case#" "hasOutcome";
    UC_OUTCOME_LINK = "https://ekgf.org/ontology/use-case#" "outcomeLink";
    UC_PERSONA = "https://ekgf.org/ontology/use-case#" "involvesPersona";
    UC_INVOLVED_IN =
        "https://ekgf.org/ontology/use-case#" "isInvolvedInUseCase";
    UC_CONCEPT = "https://ekgf.org/ontology/use-case#" "usesConcept";
    UC_CONCEPT_OF = "https://ekgf.org/ontology/use-case#" "isUsedInUseCase";
    UC_OWNS = "https://ekgf.org/ontology/use-case#" "ownsConceptSet";
    UC_USED_IN = "https://ekgf.org/ontology/use-case#" "usedIn";
    UC_LIFECYCLE_STATE =
        "https://ekgf.org/ontology/use-case#" "hasLifecycleState";
    UC_LIFECYCLE_PHASE = "https://ekgf.org/ontology/use-case#" "lifecyclePhase";
    UC_LIFECYCLE_ORDER = "https://ekgf.org/ontology/use-case#" "lifecycleOrder";
    STORY_STEREOTYPE = "https://ekgf.org/ontology/story#" "hasStereoType";
    STORY_PERSONA = "https://ekgf.org/ontology/story#" "hasPersona";
    STORY_OUTCOME = "https://ekgf.org/ontology/story#" "hasOutcome";
    STORY_CONTRIBUTES = "https://ekgf.org/ontology/story#" "contributesTo";
    STORY_INPUT = "https://ekgf.org/ontology/story#" "hasInput";
    STORY_OUTPUT = "https://ekgf.org/ontology/story#" "hasOutput";
    STORY_USAGE = "https://ekgf.org/ontology/story#" "hasConceptUsage";
    STORY_IN_CONCEPT = "https://ekgf.org/ontology/story#" "hasInputConcept";
    STORY_OUT_CONCEPT = "https://ekgf.org/ontology/story#" "hasOutputConcept";
    STORY_IMPLEMENTED_BY = "https://ekgf.org/ontology/story#" "implementedBy";
    STORY_IMPLEMENTS = "https://ekgf.org/ontology/story#" "implementationOf";
    STORY_PROVIDED_BY = "https://ekgf.org/ontology/story#" "providedBy";
    QUERY_FLAVOR = "https://ekgf.org/ontology/story-impl-sparql#" "flavor";
    PREFERRED_TERM = "https://ekgf.org/ontology/concept#" "preferredTerm";
    HAS_TERM = "https://ekgf.org/ontology/concept#" "hasTerm";
    CONCEPT = "https://ekgf.org/ontology/concept#" "hasConcept";
    HAS_SCENARIO =
        "https://ekgf.org/ontology/specification-by-example/" "hasScenario";
    GIVEN = "https://ekgf.org/ontology/specification-by-example/" "given";
    WHEN = "https://ekgf.org/ontology/specification-by-example/" "when";
    THEN = "https://ekgf.org/ontology/specification-by-example/" "then";
    CONCEPT_VALUE =
        "https://ekgf.org/ontology/specification-by-example/" "conceptValue";
    KEY = "https://ekgf.org/ontology/specification-by-example/" "key";
    VALUE = "https://ekgf.org/ontology/specification-by-example/" "value";
    SCENARIO_DATASET =
        "https://ekgf.org/ontology/specification-by-example/" "dataset";
    OUTCOME_USE_CASE = "https://ekgf.org/ontology/outcome#" "useCase";
    OUTCOME_TARGET = "https://ekgf.org/ontology/outcome#" "targetOutcome";
    STATUS = "https://ekgf.org/ontology/sdlc#" "status";
    IN_STATE = "https://ekgf.org/ontology/lifecycle#" "inState";
    CURRENT_STATE = "https://ekgf.org/ontology/lifecycle#" "currentState";
    PHASE = "https://ekgf.org/ontology/lifecycle#" "phase";
    ORDER = "https://ekgf.org/ontology/lifecycle#" "order";
    IN_LIFECYCLE = "https://ekgf.org/ontology/lifecycle#" "inLifecycle";
    CONFORMS_TO = "http://purl.org/dc/terms/" "conformsTo";
    COMPANION = "https://ekgf.org/ontology/grapharch#" "companionFile";
    FILE_PATH = "https://ekgf.org/ontology/grapharch#" "distributionPath";
    DEFINED_IN = "https://ekgf.org/ontology/grapharch#" "definedIn";
}

/// The text of a query, read only for the story page that shows it.
pub(super) const QUERY_TEXT: &str =
    "https://ekgf.org/ontology/story-impl-sparql#sparql";

pub(super) const USE_CASE: &str = "https://ekgf.org/ontology/use-case#UseCase";
pub(super) const STORY: &str = "https://ekgf.org/ontology/story#Story";
pub(super) const WORKFLOW: &str =
    "https://ekgf.org/ontology/story#WorkflowImplementation";
const LIFECYCLE_STATE: &str = "https://ekgf.org/ontology/lifecycle#State";
const LEGACY_STATE: &str = "https://ekgf.org/ontology/use-case#LifecycleState";
pub(super) const STATES: [&str; 2] = [LIFECYCLE_STATE, LEGACY_STATE];
pub(super) const DATASETS: [&str; 2] = [
    "http://www.w3.org/ns/dcat#Dataset",
    "https://ekgf.org/ontology/dataset/Dataset",
];
/// The classes whose instances the pages look for.
pub(super) const CLASSES: [&str; 11] = [
    USE_CASE,
    STORY,
    WORKFLOW,
    LIFECYCLE_STATE,
    LEGACY_STATE,
    DATASETS[0],
    DATASETS[1],
    "https://ekgf.org/ontology/use-case#UseCaseStereoType",
    "https://ekgf.org/ontology/story#MandatoryParameter",
    "https://ekgf.org/ontology/story#OptionalParameter",
    "http://www.w3.org/ns/dx/prof/Profile",
];
pub(super) const MANDATORY: &str = CLASSES[8];
pub(super) const OPTIONAL: &str = CLASSES[9];

/// Labels, best first.
pub(super) const LABELS: [&str; 3] = [
    "http://www.w3.org/2000/01/rdf-schema#label",
    "http://www.w3.org/2004/02/skos/core#prefLabel",
    "http://purl.org/dc/terms/title",
];
pub(super) const SUBTITLE: &str =
    "https://ekgf.org/ontology/annotation#subtitle";
/// Plain descriptions, best first.
pub(super) const DESCRIPTIONS: [&str; 3] = [
    "http://www.w3.org/2004/02/skos/core#definition",
    "http://purl.org/dc/terms/description",
    "http://www.w3.org/2000/01/rdf-schema#comment",
];
