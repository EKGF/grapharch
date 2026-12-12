//! A local SVG diagram in the visual style of EKG Catalog's use-case tree.
use {
    super::model::Tree,
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
    typst::text::{Font, FontInstance, FontVariations},
};

const ROW_HEIGHT: f64 = 25.0;
const COLUMN_GAP: f64 = 50.0;
const CANVAS_PADDING: f64 = 5.0;
const LABEL_INSET: f64 = 10.0;
const LABEL_SIZE: f64 = 13.0;

struct Placement {
    column: usize,
    x:      f64,
    y:      f64,
    width:  f64,
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
pub(super) fn diagram(tree: &Tree, center: &NamedNode) -> Result<String> {
    diagram_with_links(tree, center, &BTreeMap::new())
}

pub(super) fn diagram_with_links(
    tree: &Tree,
    center: &NamedNode,
    links: &BTreeMap<NamedNode, String>,
) -> Result<String> {
    let node = &tree.nodes[center];
    // The legacy published SVG uses Roboto for painting and measures its
    // columns with Liberation Sans on the Linux build host.
    let regular = diagram_font(include_bytes!(
        "../../../renderers/engine/fonts/LiberationSans-Regular.ttf"
    ))?;
    let bold = diagram_font(include_bytes!(
        "../../../renderers/engine/fonts/LiberationSans-Bold.ttf"
    ))?;
    let mut columns: [Vec<NamedNode>; 5] = std::array::from_fn(|_| Vec::new());
    if let Some(parent) = &node.parent {
        if let Some(grandparent) = &tree.nodes[parent].parent {
            columns[0].push(grandparent.clone());
        }
        columns[1].push(parent.clone());
        columns[2] = tree.children(parent, false);
    } else {
        columns[2].push(center.clone());
    }
    columns[1].extend(
        node.used_in
            .iter()
            .filter(|id| !columns[1].contains(id))
            .cloned()
            .collect::<Vec<_>>(),
    );
    columns[3] = tree.children(center, true);
    let mut grandchildren = BTreeSet::new();
    for child in &columns[3] {
        grandchildren.extend(tree.children(child, true));
    }
    columns[4] = tree.sorted(grandchildren.into_iter().collect());
    let mut seen = BTreeSet::new(); // bounded: a diagram is limited to 128 distinct nodes.
    // The center column wins when a reuse edge also makes a sibling a child.
    for i in [2, 1, 0, 3, 4] {
        columns[i].retain(|id| seen.insert(id.clone()));
    }
    ensure!(
        seen.len() <= 128,
        "use-case diagram exceeds 128-node neighborhood budget"
    );

    let mut column_edges = [0.0_f64; 5];
    let mut placement = BTreeMap::<NamedNode, Placement>::new(); // bounded: at most 128 diagram nodes.
    let mut column_starts = [0.0_f64; 5];
    for i in [2, 1, 0, 3, 4] {
        let nodes = &columns[i];
        if nodes.is_empty() {
            continue;
        }
        let mut widths = Vec::with_capacity(nodes.len()); // bounded: 128 diagram nodes.
        for id in nodes {
            let font = if id == center { &bold } else { &regular };
            widths.push(label_width(font, &tree.nodes[id].label)?);
        }
        let width = widths.iter().copied().fold(0.0, f64::max);
        let x = match i {
            0 | 1 => column_starts[i + 1] - COLUMN_GAP - width,
            2 => 0.0,
            3 => column_edges[2] + COLUMN_GAP,
            _ => column_edges[3] + COLUMN_GAP,
        };
        let center_y = if i < 2 { placement[center].y } else { 0.0 };
        let first_y = center_y - (nodes.len() - 1) as f64 * ROW_HEIGHT / 2.0;
        column_starts[i] = x;
        column_edges[i] = x + width;
        for (row, (id, width)) in nodes.iter().zip(widths).enumerate() {
            placement.insert(id.clone(), Placement {
                column: i,
                x,
                y: first_y + row as f64 * ROW_HEIGHT,
                width,
            });
        }
    }
    let min_x = placement
        .values()
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min) -
        CANVAS_PADDING;
    let max_x = placement
        .values()
        .map(|p| p.x + p.width)
        .fold(f64::NEG_INFINITY, f64::max) +
        CANVAS_PADDING;
    let min_y = placement
        .values()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min) -
        ROW_HEIGHT / 2.0 -
        CANVAS_PADDING;
    let max_y = placement
        .values()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max) +
        ROW_HEIGHT / 2.0 +
        CANVAS_PADDING;
    let width = max_x - min_x;
    let height = max_y - min_y;
    ensure!(
        width <= 8192.0 && height <= 8192.0,
        "use-case SVG exceeds dimension budget"
    );
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.2}\" \
         height=\"{height:.2}\" viewBox=\"{min_x:.2} {min_y:.2} {width:.2} \
         {height:.2}\" role=\"img\"><title>{}</title><desc>Ownership is \
         solid; reuse is dashed. Only the current use case is \
         boxed.</desc><style>.neighbor-label{{fill:#4051B5}}.\
         tree-edge{{stroke:#FF6F00}}@media (prefers-color-scheme: \
         dark){{.neighbor-label{{fill:#90EE90}}.tree-edge{{stroke:#\
         FF9900}}}}</style>",
        xml(&node.label)
    );
    let left_column = columns
        .iter()
        .position(|nodes| !nodes.is_empty())
        .unwrap_or(2);
    for (child, to) in &placement {
        let n = &tree.nodes[child];
        for (parent, reuse) in n
            .parent
            .iter()
            .map(|p| (p, false))
            .chain(n.used_in.iter().map(|p| (p, true)))
        {
            let Some(from) = placement.get(parent) else {
                continue
            };
            let dash = if reuse {
                " stroke-dasharray=\"4 2\""
            } else {
                ""
            };
            let (sx, ex) = if from.x < to.x {
                let offset = if from.column < 2 && from.column == left_column {
                    10.0
                } else {
                    -5.0
                };
                let trunk = column_edges[from.column] + offset;
                let edge = from.x + from.width;
                if trunk > edge {
                    svg.push_str(&format!(
                        "<line class=\"tree-edge\" x1=\"{edge:.2}\" \
                         y1=\"{sy:.2}\" x2=\"{trunk:.2}\" y2=\"{sy:.2}\" \
                         stroke=\"#FF6F00\" stroke-width=\"1.5\"{dash}/>",
                        sy = from.y,
                    ));
                }
                (trunk, to.x)
            } else {
                (from.x, to.x + to.width)
            };
            let control = (ex - sx) * 0.45;
            svg.push_str(&format!(
                "<path class=\"tree-edge\" d=\"M {sx:.2} {sy:.2} C {cx1:.2} \
                 {sy:.2}, {cx2:.2} {ey:.2}, {ex:.2} {ey:.2}\" fill=\"none\" \
                 stroke=\"#FF6F00\" stroke-width=\"1.5\"{dash}/>",
                sy = from.y,
                ey = to.y,
                cx1 = sx + control,
                cx2 = ex - control,
            ));
        }
    }
    for (id, p) in &placement {
        let link = links.get(id);
        if let Some(href) = link {
            svg.push_str(&format!(
                "<a href=\"{}\" target=\"_top\">",
                xml(href)
            ));
        }
        let active = id == center;
        let decoration = if active {
            "fill=\"#4051B5\" stroke=\"#FF6F00\" stroke-width=\"1.5\""
        } else {
            "fill=\"none\" pointer-events=\"all\""
        };
        svg.push_str(&format!(
            "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{width:.2}\" \
             height=\"{ROW_HEIGHT}\" rx=\"4\" {decoration}/>",
            x = p.x,
            y = p.y - ROW_HEIGHT / 2.0,
            width = p.width,
        ));
        svg.push_str(&format!(
            "<text class=\"{class}\" x=\"{x:.2}\" y=\"{y:.2}\" \
             font-family=\"Roboto, Liberation Sans, sans-serif\" \
             font-size=\"{LABEL_SIZE}\" fill=\"{fill}\" \
             font-weight=\"{weight}\">{}</text>",
            xml(&tree.nodes[id].label),
            class = if active {
                "current-label"
            } else {
                "neighbor-label"
            },
            fill = if active { "#FFFFFF" } else { "#4051B5" },
            weight = if active { "bold" } else { "normal" },
            x = p.x + LABEL_INSET,
            y = p.y + 4.5,
        ));
        if link.is_some() {
            svg.push_str("</a>");
        }
    }
    svg.push_str("</svg>");
    crate::publication::core::image_assets::validate(
        svg.as_bytes(),
        "image/svg+xml",
    )?;
    Ok(svg)
}

fn diagram_font(bytes: &'static [u8]) -> Result<FontInstance> {
    let font = Font::new(typst::foundations::Bytes::new(bytes), 0)
        .ok_or_else(|| anyhow::anyhow!("invalid embedded diagram font"))?;
    let variant = font.info().variant;
    Ok(font.instantiate(
        variant,
        typst::layout::Abs::pt(LABEL_SIZE),
        &FontVariations::default(),
    ))
}

fn label_width(font: &FontInstance, label: &str) -> Result<f64> {
    let face = font.ttf();
    let mut advance = 0u32;
    for c in label.chars() {
        let glyph = face.glyph_index(c).ok_or_else(|| {
            anyhow::anyhow!("diagram font does not contain {c:?}")
        })?;
        advance +=
            u32::from(face.glyph_hor_advance(glyph).ok_or_else(|| {
                anyhow::anyhow!("diagram glyph has no advance")
            })?);
    }
    Ok(
        f64::from(advance) * LABEL_SIZE / font.units_per_em() +
            2.0 * LABEL_INSET,
    )
}

#[cfg(test)]
mod tests {
    use super::{
        super::model::Node,
        BTreeMap,
        NamedNode,
        Result,
        Tree,
        diagram_with_links,
    };

    #[test]
    fn catalog_style_keeps_nodes_and_labels_at_intrinsic_size() -> Result<()> {
        let root = NamedNode::new("urn:root")?;
        let child = NamedNode::new("urn:child")?;
        let tree = Tree {
            nodes: BTreeMap::from([
                (root.clone(), Node {
                    label:   "Current case".to_owned(),
                    parent:  None,
                    used_in: Vec::new(),
                }),
                (child.clone(), Node {
                    label:   "Child case".to_owned(),
                    parent:  Some(root.clone()),
                    used_in: Vec::new(),
                }),
            ]),
        };
        let links = BTreeMap::from([(child, "/use-case/child/".to_owned())]);
        let svg = diagram_with_links(&tree, &root, &links)?;
        assert!(svg.contains("height=\"35.00\""));
        assert!(svg.contains("height=\"25\" rx=\"4\""));
        assert!(svg.contains("font-family=\"Roboto, "));
        assert!(svg.contains(
            "font-size=\"13\" fill=\"#FFFFFF\" font-weight=\"bold\""
        ));
        assert!(
            svg.contains(" C "),
            "relationships use the legacy curve"
        );
        assert!(svg.contains("href=\"/use-case/child/\" target=\"_top\""));
        assert!(svg.contains("pointer-events=\"all\""));
        assert!(svg.contains(".neighbor-label{fill:#90EE90}"));
        Ok(())
    }
}
