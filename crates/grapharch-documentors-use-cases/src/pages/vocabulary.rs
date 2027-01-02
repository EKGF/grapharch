//! The terms of use cases, stories and what they refer to, as the current
//! EKGF ontologies name them.
pub(super) const RDF_TYPE: &str = grapharch_core::namespace::RDF_TYPE;

macro_rules! terms {
    ($($name:ident = $namespace:literal $local:literal;)*) => {
        $(pub(super) const $name: &str = concat!($namespace, $local);)*
        /// Every property the pages read, whatever its subject.
        pub(super) const PROPERTIES: &[&str] = &[$($name),*];
    };
}

terms! {
    SLUG = "https://ekgf.org/ontology/annotation#" "slug";
    UC_STEREOTYPE = "https://ekgf.org/ontology/use-case#" "hasStereoType";
    UC_PART_OF = "https://ekgf.org/ontology/use-case#" "partOf";
    UC_USED_IN = "https://ekgf.org/ontology/use-case#" "usedIn";
    HAS_OUTCOME = "https://ekgf.org/ontology/outcome#" "hasOutcome";
    OUTCOME_USE_CASE = "https://ekgf.org/ontology/outcome#" "useCase";
    OUTCOME_TARGET = "https://ekgf.org/ontology/outcome#" "targetOutcome";
    OUTCOME_CONTRIBUTION =
        "https://ekgf.org/ontology/outcome#" "contributionDescription";
    OUTCOME_CONTRIBUTES =
        "https://ekgf.org/ontology/outcome#" "contributesTo";
    SO_THAT = "https://ekgf.org/ontology/outcome#" "soThat";
    OUTCOME_STEREOTYPE = "https://ekgf.org/ontology/outcome#" "stereotype";
    OUTCOME_PRIORITY = "https://ekgf.org/ontology/outcome#" "priority";
    ACCOUNTABILITY = "https://ekgf.org/ontology/persona#" "accountability";
    SUB_PERSONA_OF = "https://ekgf.org/ontology/persona#" "isSubPersonaOf";
    IN_DATA_ELEMENT_SET = "https://ekgf.org/ontology/data-element#" "inDataElementSet";
    PERSONA_INVOLVED = "https://ekgf.org/ontology/persona#" "involvedInUseCase";
    PERSONA_PART_OF = "https://ekgf.org/ontology/persona#" "partOfUseCase";
    INVOLVEMENT_USE_CASE = "https://ekgf.org/ontology/persona#" "useCase";
    INVOLVED_PERSONA = "https://ekgf.org/ontology/persona#" "involvedPersona";
    DATA_ELEMENT_USED_IN = "https://ekgf.org/ontology/data-element#" "usedInUseCase";
    OWNS_DATA_ELEMENTS = "https://ekgf.org/ontology/data-element#" "ownsDataElementSet";
    STORY_PART_OF = "https://ekgf.org/ontology/story#" "partOfUseCase";
    STORY_STEREOTYPE = "https://ekgf.org/ontology/story#" "hasStereoType";
    STORY_PERSONA = "https://ekgf.org/ontology/story#" "playedBy";
    STORY_CONTRIBUTES = "https://ekgf.org/ontology/story#" "contributesTo";
    STORY_CONTRIBUTION =
        "https://ekgf.org/ontology/story#" "outcomeContribution";
    STORY_INPUT = "https://ekgf.org/ontology/story#" "input";
    STORY_OUTPUT = "https://ekgf.org/ontology/story#" "output";
    STORY_MANDATORY = "https://ekgf.org/ontology/story#" "isMandatory";
    STORY_IMPLEMENTED_BY = "https://ekgf.org/ontology/story#" "implementedBy";
    STORY_PROVIDED_BY = "https://ekgf.org/ontology/story#" "providedBy";
    QUERY_FLAVOR = "https://ekgf.org/ontology/story-impl-sparql#" "flavor";
    BUSINESS_TERM =
        "https://ekgf.org/ontology/data-element#" "preferredBusinessTerm";
    PREFERRED_MANIFESTATION =
        "https://ekgf.org/ontology/data-element#" "preferredManifestation";
    MANIFESTATION = "https://ekgf.org/ontology/data-element#" "manifestation";
    NAMED_DATA_ELEMENT = "https://ekgf.org/ontology/data-element#" "dataElement";
    HAS_SCENARIO =
        "https://ekgf.org/ontology/specification-by-example#" "hasScenario";
    GIVEN = "https://ekgf.org/ontology/specification-by-example#" "given";
    WHEN = "https://ekgf.org/ontology/specification-by-example#" "when";
    THEN = "https://ekgf.org/ontology/specification-by-example#" "then";
    DATA_ELEMENT_VALUE =
        "https://ekgf.org/ontology/specification-by-example#" "dataElementValue";
    VALUE = "https://ekgf.org/ontology/specification-by-example#" "value";
    SCENARIO_DATASET =
        "https://ekgf.org/ontology/specification-by-example#" "dataset";
    IN_STATE = "https://ekgf.org/ontology/lifecycle#" "inState";
    FOLLOWS_LIFECYCLE =
        "https://ekgf.org/ontology/lifecycle#" "followsLifecycle";
    CURRENT_STATE = "https://ekgf.org/ontology/lifecycle#" "currentState";
    PHASE = "https://ekgf.org/ontology/lifecycle#" "phase";
    ORDER = "https://ekgf.org/ontology/lifecycle#" "order";
    IN_LIFECYCLE = "https://ekgf.org/ontology/lifecycle#" "inLifecycle";
    APPLICATION_PROFILE =
        "https://ekgf.org/ontology/artifact-governance#" "applicationProfile";
    PROFILE_OF = "http://www.w3.org/ns/dx/prof/" "isProfileOf";
    CONFORMS_TO = "http://purl.org/dc/terms/" "conformsTo";
    COMPANION = "https://ekgf.org/ontology/grapharch#" "companionFile";
    FILE_PATH = "https://ekgf.org/ontology/grapharch#" "distributionPath";
    DEFINED_IN = "https://ekgf.org/ontology/grapharch#" "definedIn";
}

/// The text of a query, read only for the story page that shows it.
pub(super) const QUERY_TEXT: &str =
    "https://ekgf.org/ontology/story-impl-sparql#sparql";

pub(super) const USE_CASE: &str = "https://ekgf.org/ontology/use-case#UseCase";
pub(super) const STEREOTYPE: &str =
    "https://ekgf.org/ontology/use-case#UseCaseStereoType";
pub(super) const OUTCOME_STEREOTYPES: &str =
    "https://ekgf.org/ontology/outcome#OutcomeStereoType";
pub(super) const STORY_STEREOTYPES: &str =
    "https://ekgf.org/ontology/story#StoryStereoType";
pub(super) const STORY: &str = "https://ekgf.org/ontology/story#Story";
pub(super) const PERSONA: &str = "https://ekgf.org/ontology/persona#Persona";
pub(super) const OUTCOME: &str = "https://ekgf.org/ontology/outcome#Outcome";
pub(super) const WORKFLOW: &str =
    "https://ekgf.org/ontology/story#WorkflowImplementation";
pub(super) const LIFECYCLE_STATE: &str =
    "https://ekgf.org/ontology/lifecycle#State";
/// The one state that the EKGF ontologies define for what is in use. They
/// have no property that says so of a state of another lifecycle.
pub(super) const DEPLOYED: &str =
    "https://ekgf.org/lifecycle/continuous-improvement#Deployed";
/// The lifecycle of [`DEPLOYED`].
pub(super) const DEPLOYED_LIFECYCLE: &str =
    "https://ekgf.org/lifecycle/continuous-improvement";
pub(super) const DATASET: &str = "http://www.w3.org/ns/dcat#Dataset";
pub(super) const DATA_ELEMENT: &str =
    "https://ekgf.org/ontology/data-element#DataElement";
/// The classes whose instances the pages look for.
pub(super) const CLASSES: [&str; 10] = [
    USE_CASE,
    STEREOTYPE,
    OUTCOME_STEREOTYPES,
    STORY_STEREOTYPES,
    STORY,
    WORKFLOW,
    LIFECYCLE_STATE,
    DATASET,
    DATA_ELEMENT,
    "http://www.w3.org/ns/dx/prof/Profile",
];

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
