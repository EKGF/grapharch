use {
    super::{Candidate, PdfGranularity, PdfPlan, PdfPolicy},
    crate::publication::{
        pdf_name::Slug,
        vendored::{FamilyPlacement, VocabularyFamily},
    },
    oxrdf::NamedNode,
};

fn node(value: &str) -> NamedNode {
    NamedNode::new(format!("urn:example:{value}")).unwrap()
}

fn candidate(name: &str, terms: usize, module: Option<&str>) -> Candidate {
    Candidate {
        ontology: node(name),
        terms,
        placement: module.map(|module| {
            FamilyPlacement {
                family: VocabularyFamily {
                    node:  node("family"),
                    label: "Family".into(),
                    slug:  Slug::from_text("family").unwrap(),
                },
                module: (
                    node(module),
                    module.into(),
                    Slug::from_text(module).unwrap(),
                ),
            }
        }),
    }
}

fn policy(granularity: PdfGranularity, bound: usize) -> PdfPolicy {
    PdfPolicy { granularity, bound }
}

#[test]
fn a_family_within_the_bound_is_one_group() {
    let candidates = [
        candidate("a", 2, Some("m1")),
        candidate("b", 2, Some("m1")),
        candidate("c", 2, Some("m2")),
        candidate("own", 2, None),
    ];
    let plan =
        PdfPlan::decide(policy(PdfGranularity::PerFamily, 10), &candidates);
    assert_eq!(plan.groups.len(), 1);
    assert_eq!(plan.groups[0].level, PdfGranularity::PerFamily);
    assert_eq!(plan.groups[0].members, [0, 1, 2]);
    assert!(plan.group_of(3).is_none());
}

#[test]
fn a_family_over_the_bound_groups_its_modules() {
    let candidates = [
        candidate("a", 2, Some("m1")),
        candidate("b", 2, Some("m1")),
        candidate("c", 2, Some("m2")),
    ];
    let plan =
        PdfPlan::decide(policy(PdfGranularity::PerFamily, 5), &candidates);
    assert_eq!(plan.groups.len(), 1);
    assert_eq!(plan.groups[0].level, PdfGranularity::PerModule);
    assert_eq!(plan.groups[0].members, [0, 1]);
}

#[test]
fn a_module_over_the_bound_is_one_pdf_per_ontology() {
    let candidates =
        [candidate("a", 4, Some("m1")), candidate("b", 4, Some("m1"))];
    let plan =
        PdfPlan::decide(policy(PdfGranularity::PerFamily, 5), &candidates);
    assert!(plan.groups.is_empty());
}

#[test]
fn granularity_caps_the_grouping() {
    let candidates = [
        candidate("a", 1, Some("m1")),
        candidate("b", 1, Some("m1")),
        candidate("c", 1, Some("m2")),
    ];
    let modules = PdfPlan::decide(
        policy(PdfGranularity::PerModule, 100),
        &candidates,
    );
    assert_eq!(modules.groups.len(), 1);
    assert_eq!(modules.groups[0].level, PdfGranularity::PerModule);
    assert!(
        PdfPlan::decide(
            policy(PdfGranularity::PerOntology, 100),
            &candidates
        )
        .groups
        .is_empty()
    );
}
