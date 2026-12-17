//! The whole-document reverse mapping on its own thread. The mapper's
//! futures are not provably `Send`, so they cannot run on the website's
//! task; one bounded channel carries each mapped event back, so the caller
//! still pulls one event at a time and the mapper waits for it.
use {
    anyhow::Result,
    grapharch_core::owl_codec::OwlEvent,
    owl_rdf_mapping::{
        CancellationToken,
        DocumentItem,
        HeaderItem,
        Limits,
        ReadError,
        index::{GraphDocumentReader, IndexedGraph, MemoryQuadIndex},
        vocabulary::VocabularyTable,
    },
    rdf_structural_model::GraphName,
    std::sync::Arc,
    tokio::sync::mpsc,
};

/// One outcome of the reverse mapping.
pub(crate) enum Reversed {
    /// A mapped document event.
    Event(OwlEvent),
    /// A main triple the mapping refused, with the reason.
    Refused(String),
    /// The mapping could not read the document.
    Failed(String),
}

/// The reverse mapping of one document, running on its own thread.
pub(crate) struct ReverseWorker {
    outcomes: mpsc::Receiver<Reversed>,
}

impl ReverseWorker {
    /// Start mapping `index`, typed by `declarations`.
    pub(crate) fn spawn(
        index: MemoryQuadIndex,
        declarations: Arc<VocabularyTable>,
    ) -> Result<Self> {
        let (sender, outcomes) = mpsc::channel(1);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        std::thread::Builder::new()
            .name("grapharch-owl-reverse".to_owned())
            .spawn(move || {
                runtime.block_on(Self::run(index, declarations, sender));
            })?;
        Ok(Self { outcomes })
    }

    /// The next outcome; `None` once the document is mapped.
    pub(crate) async fn next(&mut self) -> Option<Reversed> {
        self.outcomes.recv().await
    }

    async fn run(
        index: MemoryQuadIndex,
        declarations: Arc<VocabularyTable>,
        sender: mpsc::Sender<Reversed>,
    ) {
        let graph = IndexedGraph::new(&index, GraphName::Default);
        let (limits, cancellation) =
            (Limits::default(), CancellationToken::default());
        let mut reader = GraphDocumentReader::new(
            &graph,
            declarations.as_ref(),
            &limits,
            &cancellation,
        );
        loop {
            let (outcome, last) = match reader.next().await {
                Ok(Some(entry)) => {
                    let (_, entry) = entry.into_parts();
                    match entry.into_parts().1 {
                        Ok(item) => (Reversed::Event(Self::event(item)), false),
                        Err(error) => {
                            (Reversed::Refused(error.to_string()), false)
                        },
                    }
                },
                Ok(None) => return,
                // The document reader cannot continue past a refused
                // ontology header.
                Err(ReadError::Mapping(error)) => {
                    (Reversed::Refused(error.to_string()), true)
                },
                Err(error) => (Reversed::Failed(error.to_string()), true),
            };
            // An error sending means the caller dropped the worker: stop.
            if sender.send(outcome).await.is_err() || last {
                return;
            }
        }
    }

    fn event(item: DocumentItem) -> OwlEvent {
        match item {
            DocumentItem::Ontology(id) => OwlEvent::Ontology(id),
            DocumentItem::Header(HeaderItem::Import(iri)) => {
                OwlEvent::Import(iri)
            },
            DocumentItem::Header(HeaderItem::Annotation(annotation)) => {
                OwlEvent::OntologyAnnotation(Box::new(annotation))
            },
            DocumentItem::Axiom(axiom) => OwlEvent::Axiom(axiom),
        }
    }
}
