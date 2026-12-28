//! Bounded native layout of collected Mermaid diagrams into retained SVG.
//! A diagram that cannot be drawn stays its fenced source, with a warning.
mod drawing;
mod source;
mod statement;

use {
    anyhow::{Result, ensure},
    async_trait::async_trait,
    drawing::{Crossings, Drawing, Undrawable},
    grapharch_core::{
        ImageAsset,
        dataset::{Dataset, Stage, identity},
        diagnostics::Diagnostic,
        documentor::Documentor,
        mermaid::MermaidPlace,
        namespace::term,
        quality_result::QualityResult,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd},
    std::collections::{BTreeMap, BTreeSet},
};

/// How often arrows of a drawing cross boxes they do not connect.
const CROSSINGS: &str = "arrowCrossings";
/// Most diagrams that one publication draws; the others stay their source.
const MAX_DRAWN: usize = 256;

/// The diagrams of a publication, by what became of them.
#[derive(Default)]
struct Assets {
    // bounded: MAX_DRAWN.
    drawn:      BTreeMap<NamedNode, Crossings>,
    // bounded: MAX_DRAWN.
    undrawable: BTreeMap<NamedNode, Undrawable>,
}

/// Generate retained SVG assets for Mermaid fences in a pinned RDF revision.
pub struct MermaidDocumentor {
    dataset:  Dataset,
    snapshot: NamedNode,
    project:  String,
}
impl MermaidDocumentor {
    /// Consume collected fragments without rereading their original files.
    pub fn new(
        dataset: Dataset,
        snapshot: NamedNode,
        project: &str,
    ) -> Result<Self> {
        NamedNode::new(project)?;
        Ok(Self { dataset, snapshot, project: project.into() })
    }

    /// Retain the drawing of `code` as `asset`, unless this revision already
    /// has it.
    async fn asset(
        &self,
        code: String,
        asset: &NamedNode,
        writer: &GraphWriter,
    ) -> Result<std::result::Result<Crossings, Undrawable>> {
        let processor = identity("mermaid-asset-documentor", &[&self.project]);
        let revision = format!("mermaid-svg-0.3.1-v3:{asset}");
        if self
            .dataset
            .is_current(
                Stage::Document,
                &self.project,
                processor.as_str(),
                asset.as_str(),
                &revision,
            )
            .await?
        {
            return Ok(Ok(self.crossings(asset).await?));
        }
        let drawing = match Drawing::of(code).await {
            Ok(drawing) => drawing,
            Err(undrawable) => return Ok(Err(undrawable)),
        };
        let mut stream = writer
            .begin_stage(
                &self.project,
                processor.as_str(),
                asset.as_str(),
                &revision,
                Stage::Document,
            )
            .await?;
        let written = async {
            ImageAsset {
                project:   &self.project,
                processor: processor.as_str(),
                source:    asset.as_str(),
                id:        asset,
            }
            .write(
                drawing.svg.as_bytes(),
                "image/svg+xml",
                &mut stream,
            )
            .await?;
            if let Crossings(count @ 1..) = drawing.crossings {
                stream
                    .write(q(
                        asset,
                        CROSSINGS,
                        Literal::from(u64::try_from(count)?),
                    ))
                    .await?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = written {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await?;
        Ok(Ok(drawing.crossings))
    }

    /// What an earlier run stated of a drawing. The identity of a drawing is
    /// its source, so every revision states the same.
    async fn crossings(&self, asset: &NamedNode) -> Result<Crossings> {
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT ?count WHERE {{ GRAPH ?data {{ {asset} {} ?count }} \
                 }} LIMIT 1",
                term(CROSSINGS)
            ))
            .await?;
        Ok(
            match rows.next().await?.as_ref().map(|row| &row["count"]) {
                Some(Term::Literal(count)) => Crossings(count.value().parse()?),
                _ => Crossings::default(),
            },
        )
    }

    async fn fragment(
        &self,
        fragment: &NamedNode,
        body: &str,
        writer: &GraphWriter,
        assets: &mut Assets,
    ) -> Result<bool> {
        if !body.contains("mermaid") {
            return Ok(false);
        }
        let processor = identity("mermaid-documentor", &[&self.project]);
        let mut stream = writer
            .begin_stage(
                &self.project,
                processor.as_str(),
                fragment.as_str(),
                &format!("mermaid-v2:{}", self.snapshot),
                Stage::Document,
            )
            .await?;
        let result = async {
            let mut events = Parser::new_ext(body, grapharch_core::markdown::options());
            let mut count = 0;
            while let Some(event) = events.next() {
                if !matches!(event, Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(language))) if language.as_ref() == "mermaid") { continue; }
                count += 1;
                let mut code = String::new();
                for event in events.by_ref() {
                    match event {
                        Event::End(TagEnd::CodeBlock) => break,
                        Event::Text(text) => code.push_str(&text),
                        _ => anyhow::bail!("unexpected event in Mermaid fence"),
                    }
                }
                let asset = NamedNode::new(grapharch_core::mermaid::id(&code))?;
                match self.drawn(code, &asset, writer, assets).await? {
                    Ok(Crossings(0)) => {},
                    Ok(crossings) => {
                        self.report(&mut stream, fragment, &asset, crossings.issue())
                            .await?;
                    },
                    Err(undrawable) => {
                        self.report(&mut stream, fragment, &asset, undrawable.issue())
                            .await?;
                        continue;
                    },
                }
                let reference = identity("mermaid-reference", &[fragment.as_str(), asset.as_str()]);
                for quad in [
                    q(fragment, "asset", asset.clone()),
                    q(fragment, "reference", reference.clone()),
                    q(&reference, "type", term("ExternalReference")),
                    q(&reference, "asset", asset.clone()),
                    q(&reference, "url", Literal::new_simple_literal(asset.as_str())),
                    q(&reference, "inputRevision", self.snapshot.clone()),
                    Quad::new(reference, NamedNode::new_unchecked("http://purl.org/dc/terms/identifier"), Literal::new_simple_literal(asset.as_str()), GraphName::DefaultGraph),
                ] { stream.write(quad).await?; }
            }
            Ok::<_, anyhow::Error>(count > 0)
        }.await;
        let present = match result {
            Ok(present) => present,
            Err(error) => {
                stream.abort().await?;
                return Err(
                    error.context(format!("Mermaid fragment {fragment}"))
                );
            },
        };
        stream.complete().await?;
        Ok(present)
    }
}
impl MermaidDocumentor {
    /// Draw a diagram once, however many fragments show it.
    async fn drawn(
        &self,
        code: String,
        asset: &NamedNode,
        writer: &GraphWriter,
        assets: &mut Assets,
    ) -> Result<std::result::Result<Crossings, Undrawable>> {
        if let Some(crossings) = assets.drawn.get(asset) {
            return Ok(Ok(*crossings));
        }
        if let Some(undrawable) = assets.undrawable.get(asset) {
            return Ok(Err(undrawable.clone()));
        }
        if assets.drawn.len() == MAX_DRAWN {
            return Ok(Err(Undrawable::TooMany));
        }
        let outcome = self.asset(code, asset, writer).await?;
        match &outcome {
            Ok(crossings) => {
                assets.drawn.insert(asset.clone(), *crossings);
            },
            Err(undrawable) if assets.undrawable.len() < MAX_DRAWN => {
                assets.undrawable.insert(asset.clone(), undrawable.clone());
            },
            // Tried again where another fragment shows it.
            Err(_) => {},
        }
        Ok(outcome)
    }

    /// Record `issue` of a diagram at the line of its fence. A page and its
    /// section share one issue.
    async fn report(
        &self,
        stream: &mut grapharch_core::writer::ContributionStream,
        fragment: &NamedNode,
        asset: &NamedNode,
        issue: Diagnostic,
    ) -> Result<()> {
        let view =
            RevisionView::new(self.dataset.clone(), self.snapshot.clone());
        let authored = match view
            .objects(fragment, "derivedFrom")
            .await?
            .next()
            .await?
            .map(|row| row["value"].clone())
        {
            Some(Term::NamedNode(whole)) => whole,
            _ => fragment.clone(),
        };
        let mut issue = issue.in_fragment(authored.as_str());
        issue.reference = authored.as_str().into();
        match MermaidPlace::of(&authored, asset).read(&view).await? {
            Some(location) => issue.location = Some(location),
            // Tell the diagrams of one fragment apart.
            None => issue.message = format!("{} ({asset})", issue.message),
        }
        let id = identity("mermaid-issue", &[
            authored.as_str(),
            asset.as_str(),
        ]);
        for quad in QualityResult::contributed(&authored, id, &issue)? {
            stream.write(quad).await?;
        }
        Ok(())
    }
}
fn q(subject: &NamedNode, predicate: &str, value: impl Into<Term>) -> Quad {
    Quad::new(
        subject.clone(),
        if predicate == "type" {
            NamedNode::new_unchecked(grapharch_core::namespace::RDF_TYPE)
        } else {
            term(predicate)
        },
        value,
        GraphName::DefaultGraph,
    )
}
#[async_trait]
impl Documentor for MermaidDocumentor {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let view =
            RevisionView::new(self.dataset.clone(), self.snapshot.clone());
        let pattern = view.pattern(
            &format!(
                "?fragment a {} ; {} \"text/markdown\" ; {} ?body",
                term("Fragment"),
                term("format"),
                term("body")
            ),
            0,
        );
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT DISTINCT ?fragment ?body WHERE {{ {pattern} \
                 FILTER(CONTAINS(?body, \"mermaid\")) }} LIMIT 8193"
            ))
            .await?;
        // bounded: at most 8192 fragment identities and 256 retained assets.
        let mut fragments = BTreeSet::new();
        let mut assets = Assets::default();
        let mut count = 0;
        while let Some(row) = rows.next().await? {
            count += 1;
            ensure!(
                count <= 8192,
                "Mermaid documentor exceeds fragment budget"
            );
            let Term::NamedNode(fragment) = &row["fragment"] else {
                anyhow::bail!("Markdown fragment must be an IRI")
            };
            let Term::Literal(body) = &row["body"] else {
                anyhow::bail!("Markdown body must be a literal")
            };
            if self
                .fragment(fragment, body.value(), writer, &mut assets)
                .await?
            {
                fragments.insert(fragment.clone());
            }
        }
        let project = NamedNode::new(&self.project)?;
        let refs = identity("mermaid-documentor", &[&self.project]);
        let images = identity("mermaid-asset-documentor", &[&self.project]);
        let mut previous = self
            .dataset
            .select(format!(
                "SELECT DISTINCT ?source ?processor WHERE {{ VALUES \
                 ?processor {{ {refs} {images} }} GRAPH <{}> {{ ?owner {} \
                 ?version . ?version {} ?attempt . ?attempt {} {project} ; {} \
                 ?processor ; {} ?source }} }}",
                grapharch_core::dataset::CONTROL,
                term("head"),
                term("data"),
                term("project"),
                term("collector"),
                term("source")
            ))
            .await?;
        let mut owned = 0;
        while let Some(row) = previous.next().await? {
            owned += 1;
            ensure!(owned <= 8448, "Mermaid ownership exceeds budget");
            let (Term::Literal(source), Term::NamedNode(processor)) =
                (&row["source"], &row["processor"])
            else {
                anyhow::bail!("invalid Mermaid ownership")
            };
            let source_id = NamedNode::new(source.value())?;
            let present = if processor == &images {
                assets.drawn.contains_key(&source_id)
            } else {
                fragments.contains(&source_id)
            };
            if !present {
                writer
                    .remove(&self.project, processor.as_str(), source.value())
                    .await?;
            }
        }
        Ok(())
    }
}
