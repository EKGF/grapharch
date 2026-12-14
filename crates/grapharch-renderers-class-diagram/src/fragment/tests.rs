use {
    super::*,
    grapharch_core::class_diagram::{Diagram, Edge, Node},
};
fn retained(link: &str) -> String {
    let node = Node {
        id:       "urn:test:class".into(),
        label:    "Class".into(),
        kind:     grapharch_core::class_diagram::NodeKind::Class,
        link:     Some(link.into()),
        imported: false,
        datatype: false,
        from:     None,
    };
    serde_json::to_string(&Projection {
        diagram:     Diagram {
            focus:   node.clone(),
            shapes:  Vec::new(),
            axioms:  Vec::new(),
            limited: false,
            context: Default::default(),
            edges:   vec![Edge {
                inferred:  false,
                predicate: None,
                from:      node.clone(),
                relation:  "rdfs:subClassOf".into(),
                to:        node,
            }],
        },
        source:      "@startuml\n@enduml\n".into(),
        description: "UML class diagram of Class.".into(),
        engine:      "owl-uml-class-diagram-svg".into(),
        svg:         "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"400\" \
                      height=\"800\" viewBox=\"0 0 400 800\" \
                      role=\"img\"><desc>UML class diagram of Class.</desc><a \
                      href=\"./grapharch-node/n0\" data-ouc-hitbox=\"0 0 400 \
                      800\"><rect width=\"400\" height=\"800\" \
                      fill=\"#E9EDFF\"/></a></svg>"
            .into(),
    })
    .unwrap()
}
#[test]
fn diagram_has_accessible_description_without_duplicate_sections() {
    let output = html(&retained("#class")).unwrap();
    let parsed = scraper::Html::parse_fragment(&output);
    assert_eq!(
        parsed
            .select(&scraper::Selector::parse("details, table").unwrap())
            .count(),
        0
    );
    let description = parsed
        .select(&scraper::Selector::parse("svg desc").unwrap())
        .next()
        .expect("accessible SVG description");
    assert!(
        description
            .text()
            .collect::<String>()
            .contains("UML class diagram of Class.")
    );
    assert!(!output.contains("Relationships as text"));
}
#[test]
fn tall_pdf_drawings_have_a_physical_height_budget_and_text_links() {
    let output = typst(&retained("#class")).unwrap();
    assert!(output.contains("calc.min(size.width * 1.0, 210pt)"));
    assert!(!output.contains("#ga-table") && !output.contains("#par[SHACL"));
    assert!(!output.contains("./grapharch-node/"));
}
#[test]
fn pdf_diagram_note_stays_inside_the_unbreakable_figure() {
    let output = typst(&retained("#class")).unwrap();
    assert!(output.starts_with("#block(breakable: false)["));
    assert!(output.ends_with("\n]\n"));
    assert!(
        !output.contains("))]\n#align"),
        "note must not escape the figure block"
    );
}
#[test]
fn phone_diagrams_keep_readable_intrinsic_width_inside_a_scroll_region() {
    let output = html(&retained("#class")).unwrap();
    assert!(output.contains("width:400px;max-width:none"));
    assert!(output.contains("class=\"class-diagram-scroll\""));
    assert!(output.contains("overflow-x:auto"));
    assert!(output.contains("tabindex=\"0\""));
}
#[test]
fn retained_svg_links_reject_executable_destinations() {
    assert!(html(&retained("javascript:alert(1)")).is_err());
    assert!(html(&retained("//evil.example")).is_err());
    assert!(
        html(&retained("#class"))
            .unwrap()
            .contains("href=\"#class\"")
    );
}

fn shape_only() -> String {
    let mut projection = Projection::parse(&retained("#class")).unwrap();
    projection.diagram.edges.clear();
    for (id, label) in
        [("one", "First & specific shape"), ("two", "Second shape")]
    {
        let source = format!(
            r##"{{"class":{{"id":"urn:test:class","label":"Class","kind":"Class","link":"#class"}},"source":{{"id":"urn:test:{id}","label":"{label}","kind":"Resource","link":"#{id}"}},"fields":[],"omitted":0}}"##
        );
        projection
            .diagram
            .shapes
            .push(serde_json::from_str(&source).unwrap());
    }
    serde_json::to_string(&projection).unwrap()
}

#[test]
fn shape_only_pdf_uses_available_width_with_its_height_bound() {
    let output = typst(&shape_only()).unwrap();
    assert!(output.contains("calc.min(size.width * 1.0, 210pt)"));
    assert!(!output.contains("SHACL constraints"));
    assert!(!output.contains("#par["));
}

#[test]
fn shape_sources_are_retained_without_visible_duplicate_sections() {
    let source = shape_only();
    let output = html(&source).unwrap();
    assert!(!output.contains("<details") && !output.contains("SHACL"));
    assert_eq!(
        Projection::parse(&source).unwrap().diagram.shapes.len(),
        2
    );
}

#[test]
fn compact_pdf_diagrams_never_enlarge_beyond_intrinsic_readable_size() {
    let mut projection = Projection::parse(&shape_only()).unwrap();
    projection.svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 \
                      400 200\"><rect width=\"400\" height=\"200\"/></svg>"
        .into();
    let output = typst(&serde_json::to_string(&projection).unwrap()).unwrap();
    assert!(output.contains("calc.min(size.width * 1.0, 300pt)"));
}

#[test]
fn pdf_theme_bindings_do_not_retain_resource_urls_as_image_attributes() {
    let source = retained("#class")
        .replace("urn:test:class", "https://example.org/Class");
    let output =
        typst(&source).expect("HTTP resource identities are passive metadata");
    assert!(!output.contains("https://example.org/Class"));
    assert!(output.contains("ga-theme.diagram_focus_fill.to-hex()"));
}
