//! Draw one Mermaid diagram, or say why it cannot be drawn.
use {
    super::source::Source,
    grapharch_core::diagnostics::{Diagnostic, Severity},
    mermaid_rs_renderer::DiagramKind,
    std::fmt,
};

/// Most bytes of a diagram's source.
const MAX_BYTES: usize = 32 * 1024;
/// Most nodes, edges and subgraphs that the layout places.
const MAX_NODES: usize = 128;
const MAX_EDGES: usize = 256;
const MAX_SUBGRAPHS: usize = 32;
/// Most characters shown of a message of the drawing library.
const MAX_MESSAGE: usize = 240;

/// Why a Mermaid diagram stays its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Undrawable {
    /// A kind of diagram the native layout does not draw.
    Kind(String),
    /// Source that is not Mermaid, with the reason.
    Invalid(String),
    /// A statement of which the drawing library left something out, on this
    /// line of the diagram.
    Lost { line: usize, statement: String },
    /// Something of the diagram that a static drawing does not have.
    Feature(&'static str),
    /// More of something than the layout places.
    TooLarge { count: usize, what: &'static str, limit: usize },
    /// The publication already draws as many diagrams as it can.
    TooMany,
    /// The drawing library gave up, with its message.
    Failed(String),
}

impl fmt::Display for Undrawable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kind(kind) => {
                write!(
                    f,
                    "native Mermaid currently supports flowcharts and state \
                     diagrams, not {kind}"
                )
            },
            Self::Invalid(reason) => write!(f, "invalid Mermaid: {reason}"),
            Self::Lost { line, statement } => {
                write!(
                    f,
                    "GraphArch cannot read all of line {line} of a Mermaid \
                     diagram: {statement}"
                )
            },
            Self::Feature(feature) => {
                write!(f, "native Mermaid does not support {feature}")
            },
            Self::TooLarge { count, what, limit } => {
                write!(
                    f,
                    "a Mermaid diagram has {count} {what}, more than the \
                     {limit} that GraphArch draws"
                )
            },
            Self::TooMany => {
                write!(
                    f,
                    "a publication draws at most {} Mermaid diagrams",
                    super::MAX_DRAWN
                )
            },
            Self::Failed(message) => {
                write!(f, "drawing a Mermaid diagram failed: {message}")
            },
        }
    }
}

impl Undrawable {
    /// The issue of a diagram that is shown as its source.
    pub(super) fn issue(&self) -> Diagnostic {
        Diagnostic::new(
            Severity::Warning,
            "unsupported-mermaid-diagram",
            format!("{self}; the diagram is shown as its source"),
            "",
        )
        .suggest(self.suggestion())
    }

    /// How to get a drawing after all.
    fn suggestion(&self) -> &'static str {
        match self {
            Self::Kind(_) => {
                "Draw the diagram as a Mermaid flowchart or state diagram, or \
                 include it as an SVG image"
            },
            Self::Invalid(_) => "Correct the source of the diagram",
            Self::Lost { .. } => {
                "Close every quotation mark and bracket on its own line, write \
                 each arrow that has a label as a statement of its own, and \
                 give every subgraph a member"
            },
            Self::Feature(_) => {
                "Leave it out of the diagram, or include the diagram as an SVG \
                 image"
            },
            Self::TooLarge { .. } => {
                "Split the diagram, or include it as an SVG image"
            },
            Self::TooMany | Self::Failed(_) => {
                "Include the diagram as an SVG image"
            },
        }
    }

    /// `message` as one line of limited length.
    pub(super) fn line(message: &str) -> String {
        let mut line = message.split_whitespace().collect::<Vec<_>>().join(" "); // bounded: one message.
        if let Some((end, _)) = line.char_indices().nth(MAX_MESSAGE) {
            line.truncate(end);
            line.push('\u{2026}');
        }
        line
    }
}

/// How often an arrow of a drawing crosses a box that it does not connect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Crossings(pub(super) usize);

impl Crossings {
    /// The drawing is complete, so this is no warning: a strict build would
    /// fail on a diagram that its source cannot improve with certainty.
    pub(super) fn issue(self) -> Diagnostic {
        let places = match self.0 {
            1 => {
                "an arrow of a Mermaid diagram crosses a box that it does not \
                 connect"
                    .to_owned()
            },
            count => {
                format!(
                    "arrows of a Mermaid diagram cross boxes that they do not \
                     connect, in {count} places"
                )
            },
        };
        Diagnostic::new(
            Severity::Info,
            "mermaid-arrow-crosses-box",
            places,
            "",
        )
        .suggest(
            "Split the diagram, give it another direction, or include it as \
             an SVG image",
        )
    }
}

/// The native drawing of one diagram.
#[derive(Debug, PartialEq)]
pub(super) struct Drawing {
    /// The image.
    pub(super) svg:       String,
    pub(super) crossings: Crossings,
}

impl Drawing {
    /// Draw `code`.
    pub(super) async fn of(code: String) -> Result<Self, Undrawable> {
        Self::attempt(move || Self::draw(&code)).await
    }

    /// Run `draw` where a panic of the drawing library costs its diagram
    /// only.
    async fn attempt(
        draw: impl FnOnce() -> Result<Self, Undrawable> + Send + 'static,
    ) -> Result<Self, Undrawable> {
        match tokio::task::spawn_blocking(draw).await {
            Ok(result) => result,
            Err(stopped) => {
                let message = match stopped.try_into_panic() {
                    Ok(panic) => {
                        panic
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| {
                                panic
                                    .downcast_ref::<&str>()
                                    .map(|text| (*text).to_owned())
                            })
                            .unwrap_or_else(|| "no reason given".into())
                    },
                    Err(cancelled) => cancelled.to_string(),
                };
                Err(Undrawable::Failed(Undrawable::line(&message)))
            },
        }
    }

    fn draw(code: &str) -> Result<Self, Undrawable> {
        Self::within(code.len(), "bytes", MAX_BYTES)?;
        if code
            .lines()
            .any(|line| line.trim_start().starts_with("%%{"))
        {
            return Err(Undrawable::Feature("directives"));
        }
        let source = Source::try_new(code)?;
        let parsed = source.parse()?;
        let graph = &parsed.graph;
        if !matches!(
            graph.kind,
            DiagramKind::Flowchart | DiagramKind::State
        ) {
            return Err(Undrawable::Kind(format!("{:?}", graph.kind)));
        }
        if parsed.init_config.is_some() {
            return Err(Undrawable::Feature("directives"));
        }
        Self::within(graph.nodes.len(), "nodes", MAX_NODES)?;
        Self::within(graph.edges.len(), "edges", MAX_EDGES)?;
        Self::within(graph.subgraphs.len(), "subgraphs", MAX_SUBGRAPHS)?;
        if graph.nodes.is_empty() {
            return Err(Undrawable::Invalid(
                "the diagram has no nodes".into(),
            ));
        }
        if !graph.node_links.is_empty() {
            return Err(Undrawable::Feature("links on nodes"));
        }
        if let Some(node) = graph
            .nodes
            .values()
            .find(|node| node.id.contains(['[', ']', '(', ')', '{', '}']))
        {
            return Err(Undrawable::Invalid(Undrawable::line(&format!(
                "malformed node {}",
                source.authored(&node.id)
            ))));
        }
        let options = mermaid_rs_renderer::RenderOptions::default();
        let layout = mermaid_rs_renderer::compute_layout(
            graph,
            &options.theme,
            &options.layout,
        );
        Ok(Self {
            svg:       mermaid_rs_renderer::render_svg(
                &layout,
                &options.theme,
                &options.layout,
            ),
            crossings: Crossings(
                mermaid_rs_renderer::layout::flowchart_quality_metrics(&layout)
                    .map_or(0, |quality| quality.non_endpoint_node_hits),
            ),
        })
    }

    fn within(
        count: usize,
        what: &'static str,
        limit: usize,
    ) -> Result<(), Undrawable> {
        if count > limit {
            return Err(Undrawable::TooLarge { count, what, limit });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_panic_of_the_drawing_library_costs_its_diagram_only() {
        let failed = Drawing::attempt(|| panic!("no route\nfound")).await;
        let Err(Undrawable::Failed(message)) = failed else {
            panic!("expected a failed drawing, not {failed:?}")
        };
        assert_eq!(message, "no route found");
    }

    #[tokio::test]
    async fn a_diagram_with_an_awkward_route_is_drawn_in_every_build() {
        // The library's own check, which only a build with debug assertions
        // ran, stopped on the route of an edge of this diagram.
        let drawing = Drawing::of(AWKWARD.into()).await.expect("a drawing");
        for step in 0..6 {
            assert!(
                drawing.svg.contains(&format!("Step {step}")),
                "{step} is missing"
            );
        }
    }

    #[tokio::test]
    async fn a_drawing_has_each_label_as_the_author_wrote_it() {
        let drawing = Drawing::of(
            "flowchart LR\n A[\"The maker's plan\"] -->|\"in June\"| B[\"The \
             buyer\u{2019}s kite\"]\n"
                .into(),
        )
        .await
        .expect("a drawing");
        for label in [
            "The maker&apos;s plan",
            ">in June<",
            "The buyer\u{2019}s kite",
        ] {
            assert!(drawing.svg.contains(label), "{label} is missing");
        }
        assert!(!drawing.svg.contains('\u{fdd0}'));
    }

    #[tokio::test]
    async fn a_diagram_that_would_lose_text_names_the_statement() {
        let lost = Drawing::of(
            "flowchart LR\n A --> B\n B[\"The maker's] --> C[\"Kite\"]\n"
                .into(),
        )
        .await;
        assert_eq!(
            lost,
            Err(Undrawable::Lost {
                line:      3,
                statement: "B[\"The maker's] --> C[\"Kite\"]".into(),
            })
        );
    }

    #[tokio::test]
    async fn each_limit_is_named_with_the_size_of_the_diagram() {
        let chain = (0..130)
            .map(|step| format!(" N{step} --> N{}\n", step + 1))
            .collect::<String>();
        let large = Drawing::of(format!("flowchart LR\n{chain}")).await;
        assert_eq!(
            large,
            Err(Undrawable::TooLarge {
                count: 131,
                what:  "nodes",
                limit: MAX_NODES,
            })
        );
    }

    const AWKWARD: &str = "flowchart TD
  N0[Step 0]
  N1[Step 1]
  N2[Step 2]
  N3[Step 3]
  N4[Step 4]
  N5[Step 5]
  N4 --> N5
  N1 --> N4
  N3 --> N4
  N0 --> N5
  N0 --> N1
  N2 --> N3
  N0 --> N4
  N3 --> N5
";
}
