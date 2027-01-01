//! What a kind of issue is called and means.
use super::{DEFINITIONS, IssueKind};

/// The label and explanation of a kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindDefinition {
    pub title:       String,
    /// What it means, if GraphArch defines the kind.
    pub explanation: Option<String>,
}

impl IssueKind {
    /// What the kind is called and means. `ontology/issue-kinds.ttl` has it
    /// for GraphArch's own kinds, in one paragraph for each.
    pub fn definition(&self) -> KindDefinition {
        if let Some(title) = self.foreign_title() {
            return KindDefinition { title, explanation: None };
        }
        let code = self.code();
        let notation = format!("skos:notation \"{code}\"");
        let paragraph = DEFINITIONS
            .split("\n\n")
            .find(|paragraph| paragraph.contains(&notation))
            .unwrap_or_default();
        KindDefinition {
            title:       text(paragraph, "rdfs:label").unwrap_or(code),
            explanation: text(paragraph, "rdfs:comment"),
        }
    }
}

/// The English text that `paragraph` gives for `property`.
fn text(paragraph: &str, property: &str) -> Option<String> {
    let (_, rest) = paragraph.split_once(&format!("{property} \""))?;
    let (text, _) = rest.split_once("\"@en")?;
    Some(text.replace("\\\"", "\""))
}

#[cfg(test)]
mod tests {
    use super::{super::*, DEFINITIONS};

    #[test]
    fn every_kind_has_a_title_and_an_explanation() {
        let mut kinds = 0;
        for rest in DEFINITIONS.split("skos:notation \"").skip(1) {
            let code = rest.split('"').next().unwrap();
            let definition = IssueKind::for_code(code).definition();
            assert_ne!(definition.title, code);
            assert!(definition.explanation.is_some(), "{code}");
            kinds += 1;
        }
        assert!(kinds > 50, "{kinds} kinds");
    }

    #[test]
    fn a_kind_of_another_vocabulary_has_its_title() {
        let kind = IssueKind::for_code("shacl:MinCountConstraintComponent");
        assert_eq!(kind.definition().title, "Min count constraint");
        assert_eq!(kind.definition().explanation, None);
    }
}
