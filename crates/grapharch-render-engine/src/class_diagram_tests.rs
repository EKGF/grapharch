//! A class-diagram block that the OWL Class Diagram Renderer Suite turns
//! into Typst keeps its node links as PDF link annotations once this engine
//! compiles it.
use {
    grapharch_core::class_diagram::{Diagram, Edge, Node, Projection},
    grapharch_renderers_class_diagram::typst,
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

#[tokio::test]
async fn pdf_diagram_links_survive_native_compilation() -> anyhow::Result<()> {
    for destination in [
        "https://example.org/diagram-only-target",
        "./section-other-book.html#class",
    ] {
        diagram_link_survives_native_compilation(destination).await?;
    }
    Ok(())
}

async fn diagram_link_survives_native_compilation(
    destination: &str,
) -> anyhow::Result<()> {
    let diagram = typst(&retained(destination))?;
    let root = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        root.path().join("main.typ"),
        (format!(
            "#let ga-theme = (diagram_focus_fill: rgb(\"#e9edff\"),)\n#let \
             ga-diagram-note = true\n#set page(width: 500pt, height: 600pt, \
             margin: 25pt)\n{diagram}\n#pagebreak()\n= Interpretation \
             <grapharch-diagram-note>\n"
        ))
        .as_ref(),
    )
    .await?;
    let pdf = crate::compile_engine::compile(
        root.path().to_owned(),
        crate::compile_engine::Assets::load().await?,
        std::sync::Arc::new(tokio::sync::Semaphore::new(1)),
    )
    .await?;
    if let Ok(destination) = std::env::var("GRAPHARCH_DIAGRAM_LINK_REVIEW") {
        async_fs_io::write_bytes(destination, &pdf).await?;
    }
    assert!(
        String::from_utf8_lossy(&pdf).contains("/Rect[25 155 235 575]"),
        "diagram annotation bounds must match the unchanged 210pt by 420pt \
         image at the page margin"
    );
    assert!(
        String::from_utf8_lossy(&pdf).contains(destination),
        "a diagram-only destination must survive as a PDF link annotation"
    );
    Ok(())
}
