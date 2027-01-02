//! The terms of the EKGF ontologies that decide what is in a package.
macro_rules! terms {
    ($($name:ident = $namespace:literal $local:literal;)*) => {
        $(pub(super) const $name: &str = concat!($namespace, $local);)*
    };
}

terms! {
    USE_CASE = "https://ekgf.org/ontology/use-case#" "UseCase";
    PART_OF = "https://ekgf.org/ontology/use-case#" "partOf";
    STEREOTYPE = "https://ekgf.org/ontology/use-case#" "hasStereoType";
    PACKAGING = "https://ekgf.org/ontology/use-case#" "packaging";
    SUB_STEREOTYPE_OF = "https://ekgf.org/ontology/use-case#" "subStereoTypeOf";
    CAN_INCLUDE_PARTS = "https://ekgf.org/ontology/use-case#" "canIncludeParts";
    DEFAULT_PACKAGING = "https://ekgf.org/ontology/use-case#" "defaultPackaging";
    STORY_PART_OF = "https://ekgf.org/ontology/story#" "partOfUseCase";
    STORY_IMPLEMENTED_BY = "https://ekgf.org/ontology/story#" "implementedBy";
    PERSONA_PART_OF = "https://ekgf.org/ontology/persona#" "partOfUseCase";
    OWNS_DATA_ELEMENTS =
        "https://ekgf.org/ontology/data-element#" "ownsDataElementSet";
    IN_DATA_ELEMENT_SET =
        "https://ekgf.org/ontology/data-element#" "inDataElementSet";
}
