//! The exact text of a collected RDF source, retained in the knowledge graph
//! by the collector use that an RDF renderer target names as a source.
use {
    super::names::MediaType,
    crate::{
        dataset::{MAX_CHUNK_BYTES, identity},
        limits::MAX_RDF_BYTES,
        namespace::{RDF_TYPE, term},
        view::RevisionView,
    },
    anyhow::{Result, ensure},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    oxrdfio::{RdfFormat, RdfParser},
    std::collections::{BTreeMap, HashSet},
};

/// bounded: the merged parsed graph of one RDF target.
pub(super) const MAX_QUADS: usize = 2_000_000;

/// The most bytes one chunk of a retained text holds. Escaping can make a
/// statement six times as long, which still fits a contribution chunk.
const CHUNK_BYTES: usize = 128 * 1024;
const _: () = assert!(CHUNK_BYTES * 7 < MAX_CHUNK_BYTES);

/// The consecutive pieces of a text, each at most [`CHUNK_BYTES`] long and
/// split between characters.
struct Chunks<'a>(&'a str);

impl<'a> Iterator for Chunks<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let (chunk, rest) =
            self.0.split_at(self.0.floor_char_boundary(CHUNK_BYTES));
        self.0 = rest;
        (!chunk.is_empty()).then_some(chunk)
    }
}

/// Retained text of one RDF collector use.
pub struct SourceText {
    pub text:       String,
    pub media_type: MediaType,
    pub base:       String,
}

impl SourceText {
    /// The node retaining the text of the collector use `processor`.
    pub fn id(processor: &NamedNode) -> NamedNode {
        identity("rdf-source-text", &[processor.as_str()])
    }

    pub fn new(text: String, media_type: &str, base: &str) -> Result<Self> {
        Ok(Self {
            text,
            media_type: MediaType::try_new(media_type)?,
            base: base.to_owned(),
        })
    }

    /// Statements retaining this text, written by its collector use.
    pub fn quads(&self, processor: &NamedNode) -> Vec<Quad> {
        let subject = Self::id(processor);
        let quad = |predicate: NamedNode, object: Term| {
            Quad::new(
                subject.clone(),
                predicate,
                object,
                GraphName::DefaultGraph,
            )
        };
        // bounded: four fixed statements and three per chunk of one source.
        let mut quads = vec![
            quad(
                NamedNode::new_unchecked(RDF_TYPE),
                term("RdfSourceText").into(),
            ),
            quad(
                term("contentSize"),
                Literal::from(self.text.len() as u64).into(),
            ),
            quad(
                term("format"),
                Literal::new_simple_literal(self.media_type.as_str()).into(),
            ),
            quad(
                term("baseIri"),
                Literal::new_simple_literal(&self.base).into(),
            ),
        ];
        for (index, text) in Chunks(&self.text).enumerate() {
            let chunk = identity("rdf-source-text-chunk", &[
                subject.as_str(),
                &index.to_string(),
            ]);
            quads.push(quad(term("chunk"), chunk.clone().into()));
            for (predicate, object) in [
                ("order", Literal::from(index as u64)),
                ("body", Literal::new_simple_literal(text)),
            ] {
                quads.push(Quad::new(
                    chunk.clone(),
                    term(predicate),
                    object,
                    GraphName::DefaultGraph,
                ));
            }
        }
        quads
    }

    /// The text the collector use `processor` retained, if it retained one.
    pub async fn retained(
        view: &RevisionView,
        processor: &NamedNode,
    ) -> Result<Option<Self>> {
        let id = Self::id(processor);
        if !view.has_type(&id, "RdfSourceText").await? {
            return Ok(None);
        }
        Self::restore(view, &id).await.map(Some)
    }

    /// Read the text a collector use retained for an RDF target.
    pub(crate) async fn read(
        view: &RevisionView,
        processor: &NamedNode,
    ) -> Result<Self> {
        ensure!(
            view.has_type(processor, "CollectorUse").await? &&
                view.node(processor, "collectorType").await? ==
                    term("RdfFileCollector"),
            "RDF source {processor} must be a ga:RdfFileCollector use"
        );
        let id = Self::id(processor);
        ensure!(
            view.has_type(&id, "RdfSourceText").await?,
            "RDF source {processor} retains no source text"
        );
        Self::restore(view, &id).await
    }

    /// Join the chunks of the retained text `id`.
    async fn restore(view: &RevisionView, id: &NamedNode) -> Result<Self> {
        let size: usize = view.text(id, "contentSize").await?.parse()?;
        ensure!(
            size as u64 <= MAX_RDF_BYTES,
            "retained RDF source text exceeds its byte budget"
        );
        let pattern = view.pattern(
            &format!(
                "{id} {} ?chunk . ?chunk {} ?order ; {} ?text",
                term("chunk"),
                term("order"),
                term("body")
            ),
            0,
        );
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?order ?text WHERE {{ {pattern} }} ORDER BY \
                 ?order"
            ))
            .await?;
        // bounded: one source, at most `MAX_RDF_BYTES`.
        let mut text = String::with_capacity(size);
        let mut order = 0usize;
        while let Some(row) = rows.next().await? {
            let (Term::Literal(position), Term::Literal(chunk)) =
                (&row["order"], &row["text"])
            else {
                anyhow::bail!("source text chunks require literal content")
            };
            ensure!(
                position.value().parse::<usize>()? == order,
                "source text chunks must have consecutive orders"
            );
            ensure!(
                text.len() + chunk.value().len() <= size,
                "retained RDF source text exceeds its declared size"
            );
            text.push_str(chunk.value());
            order += 1;
        }
        ensure!(
            text.len() == size,
            "retained RDF source text is incomplete"
        );
        Self::new(
            text,
            &view.text(id, "format").await?,
            &view.text(id, "baseIri").await?,
        )
    }

    /// Parse into the merged statements, keeping the first declaration of
    /// each prefix.
    pub(super) fn parse(
        &self,
        quads: &mut HashSet<Quad>,
        prefixes: &mut BTreeMap<String, String>,
    ) -> Result<()> {
        let syntax = RdfFormat::from_media_type(self.media_type.as_str())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "unsupported retained RDF media type {}",
                    self.media_type
                )
            })?;
        let mut parser = RdfParser::from_format(syntax)
            .with_base_iri(&self.base)?
            .for_slice(self.text.as_bytes());
        for quad in &mut parser {
            quads.insert(quad?);
            ensure!(
                quads.len() <= MAX_QUADS,
                "RDF target exceeds its {MAX_QUADS}-statement budget"
            );
        }
        for (prefix, iri) in parser.prefixes() {
            prefixes
                .entry(prefix.to_owned())
                .or_insert_with(|| iri.to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_split_between_characters_and_every_statement_fits() {
        let text = format!("x{}", "\u{1}€".repeat(CHUNK_BYTES));
        let chunks = Chunks(&text).collect::<Vec<_>>();
        assert!(chunks.iter().all(|chunk| chunk.len() <= CHUNK_BYTES));
        assert_eq!(chunks.concat(), text);
        let processor = NamedNode::new_unchecked("urn:processor");
        let quads = SourceText::new(text, "text/turtle", "urn:base")
            .unwrap()
            .quads(&processor);
        assert!(
            quads
                .iter()
                .all(|quad| quad.to_string().len() < MAX_CHUNK_BYTES)
        );
        assert_eq!(Chunks("").next(), None);
    }
}
