//! A local engine projection retained beside its exact semantic input.
use {
    super::{Diagram, plantuml_source::PlantUmlSource},
    anyhow::{Result, ensure},
    grapharch_core::image_assets,
    serde::{Deserialize, Serialize},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projection {
    pub diagram:     Diagram,
    pub source:      String,
    /// The plain-language description of the drawn UML elements.
    pub description: String,
    pub engine:      String,
    pub svg:         String,
}
impl Projection {
    pub fn generate(diagram: Diagram) -> Result<Self> {
        // The publication reader has already selected and bounded the KG
        // neighbourhood. The standalone library owns its UML SVG projection.
        #[derive(Serialize)]
        struct Neighborhood<'a> {
            schema:  u32,
            diagram: &'a Diagram,
        }
        let mut drawing = diagram.clone();
        let identifiers: std::collections::BTreeMap<String, usize> =
            PlantUmlSource::index(&diagram)
                .keys()
                .enumerate()
                .map(|(index, id)| ((*id).to_owned(), index))
                .collect(); // bounded: diagram nodes.
        for node in drawing.nodes_mut() {
            if let Some(index) = identifiers.get(&node.id) {
                node.link = Some(format!("./grapharch-node/n{index}"));
            }
        }
        let neighborhood = owl_uml_class_diagram::ClassNeighborhood::parse(
            &serde_json::to_string(&Neighborhood {
                schema:  owl_uml_class_diagram::SCHEMA_VERSION,
                diagram: &drawing,
            })?,
        )?;
        let rendering = owl_uml_class_diagram_svg::render(
            &neighborhood,
            owl_uml_class_diagram_svg::Theme::Fixed,
        )?;
        let export = PlantUmlSource::new(&diagram).render();
        let source = export.source;
        let description = export.description;
        let svg = rendering.into_svg();
        ensure!(
            svg.len() <= 256 * 1024,
            "class diagram SVG exceeds 256 KiB"
        );
        ensure!(
            description.len() <= 64 * 1024,
            "class diagram description exceeds 64 KiB"
        );
        Ok(Self {
            diagram,
            source,
            description,
            engine: "owl-uml-class-diagram-svg".into(),
            svg,
        })
    }

    /// The diagram of the retained `text`, for a reader that needs no
    /// drawing.
    pub fn diagram(text: &str) -> Result<Diagram> {
        /// The other fields of a projection are skipped.
        #[derive(Deserialize)]
        struct Retained {
            diagram: Diagram,
        }
        Ok(serde_json::from_str::<Retained>(text)?.diagram)
    }

    pub fn parse(text: &str) -> Result<Self> {
        ensure!(
            text.len() <= 512 * 1024,
            "retained class diagram exceeds 512 KiB"
        );
        let value: Self = serde_json::from_str(text)?;
        Diagram::parse(&serde_json::to_string(&value.diagram)?)?;
        ensure!(
            value.source.len() <= 128 * 1024,
            "retained PlantUML source exceeds 128 KiB"
        );
        ensure!(
            value.description.len() <= 64 * 1024,
            "retained class diagram description exceeds 64 KiB"
        );
        // Retained source is provenance, never an instruction to rerender.
        ensure!(
            value.engine == "owl-uml-class-diagram-svg" &&
                value.engine.len() <= 1024,
            "invalid retained class diagram engine identity"
        );
        ensure!(
            value.svg.len() <= 256 * 1024,
            "class diagram SVG exceeds 256 KiB"
        );
        image_assets::validate(value.svg.as_bytes(), "image/svg+xml")?;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restoring_a_drawing_does_not_regenerate_its_source_with_new_layout_rules()
     {
        let retained = Projection {
            diagram:     Diagram {
                focus:   super::super::Node {
                    id:       "urn:test:class".into(),
                    label:    "Class".into(),
                    kind:     super::super::NodeKind::Class,
                    link:     None,
                    imported: false,
                    datatype: false,
                    from:     None,
                },
                edges:   Vec::new(),
                shapes:  Vec::new(),
                axioms:  Vec::new(),
                limited: false,
                context: Default::default(),
            },
            source:      "@startuml\n' previous generated layout \
                          revision\nrectangle Class\n@enduml\n"
                .into(),
            description: "UML class diagram of Class.".into(),
            engine:      "owl-uml-class-diagram-svg".into(),
            svg:         "<svg xmlns=\"http://www.w3.org/2000/svg\" \
                          width=\"120\" height=\"50\"><rect width=\"120\" \
                          height=\"50\"/></svg>"
                .into(),
        };
        let restored =
            Projection::parse(&serde_json::to_string(&retained).unwrap())
                .unwrap();
        assert_eq!(restored.source, retained.source);
        assert_eq!(restored.svg, retained.svg);
    }
}
