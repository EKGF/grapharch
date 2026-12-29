//! The store operations that the stages share.
use {
    grapharch_rdf_io::rdf::NQuadLineWriter,
    oxigraph::{
        sparql::{QueryResults, SparqlEvaluator},
        store::{StorageError, Store, Transaction as EmbeddedTransaction},
    },
    oxrdf::{
        GraphNameRef,
        NamedNodeRef,
        NamedOrBlankNodeRef,
        Quad,
        QuadRef,
        TermRef,
    },
    std::io::{self, Write},
};
/// The Oxigraph store of a dataset, in memory or on disk.
pub struct BackendStore(Store);
pub struct Transaction<'a, 'store>(&'a mut EmbeddedTransaction<'store>);
pub(crate) type Quads<'a> = Box<dyn Iterator<Item = io::Result<Quad>> + 'a>;
fn error(error: impl std::error::Error + Send + Sync + 'static) -> io::Error {
    io::Error::other(error)
}
impl BackendStore {
    pub fn memory() -> io::Result<Self> {
        Ok(Self(Store::new().map_err(error)?))
    }

    pub fn open(path: std::path::PathBuf) -> io::Result<Self> {
        Ok(Self(
            Store::open(storage_path(path)).map_err(error)?,
        ))
    }

    #[cfg(any(test, feature = "query-work"))]
    pub(super) fn store(&self) -> &Store { &self.0 }

    pub fn query(&self, query: &str) -> io::Result<QueryResults<'static>> {
        SparqlEvaluator::new()
            .parse_query(query)
            .map_err(error)?
            .on_store(&self.0)
            .execute()
            .map_err(error)
    }

    pub fn update(&self, query: &str) -> io::Result<()> {
        self.0.update(query).map_err(error)
    }

    pub fn contains(&self, quad: QuadRef<'_>) -> io::Result<bool> {
        self.0.contains(quad).map_err(error)
    }

    pub fn insert(&self, quad: QuadRef<'_>) -> io::Result<()> {
        self.0.insert(quad).map_err(error)
    }

    pub fn is_empty(&self) -> io::Result<bool> {
        self.0.is_empty().map_err(error)
    }

    pub fn quads_for_pattern(
        &self,
        s: Option<NamedOrBlankNodeRef<'_>>,
        p: Option<NamedNodeRef<'_>>,
        o: Option<TermRef<'_>>,
        g: Option<GraphNameRef<'_>>,
    ) -> Quads<'_> {
        Box::new(
            self.0
                .quads_for_pattern(s, p, o, g)
                .map(|r| r.map_err(error)),
        )
    }

    pub fn transaction<T, E>(
        &self,
        f: impl for<'a, 'store> Fn(Transaction<'a, 'store>) -> Result<T, E>,
    ) -> Result<T, E>
    where
        E: std::error::Error + 'static + From<StorageError> + From<io::Error>,
    {
        let mut tx = self.0.start_transaction().map_err(E::from)?;
        let value = f(Transaction(&mut tx))?;
        tx.commit().map_err(E::from)?;
        Ok(value)
    }

    /// Write every statement as `rename` gives it, as N-Quads in the store's
    /// own order.
    pub fn dump_to_writer<W: Write>(
        &self,
        writer: W,
        rename: impl Fn(Quad) -> Quad,
    ) -> io::Result<W> {
        let mut output = NQuadLineWriter::new(writer)?;
        for quad in self.0.iter() {
            output.write(&rename(quad.map_err(error)?))?;
        }
        Ok(output.into_inner())
    }
}
impl Transaction<'_, '_> {
    pub fn query(&self, query: &str) -> io::Result<QueryResults<'_>> {
        SparqlEvaluator::new()
            .parse_query(query)
            .map_err(error)?
            .on_transaction(self.0)
            .execute()
            .map_err(error)
    }

    pub fn update(&mut self, query: &str) -> io::Result<()> {
        self.0.update(query).map_err(error)
    }

    pub fn insert(&mut self, quad: QuadRef<'_>) -> io::Result<()> {
        self.0.insert(quad);
        Ok(())
    }

    /// Remove every value of the `cleared` properties in `graph`, then state
    /// `stated`.
    pub(super) fn restate(
        &mut self,
        graph: NamedNodeRef<'_>,
        cleared: &[(NamedNodeRef<'_>, NamedNodeRef<'_>)],
        stated: &[Quad],
    ) -> io::Result<()> {
        for (subject, predicate) in cleared {
            let old = self
                .quads_for_pattern(
                    Some((*subject).into()),
                    Some(*predicate),
                    None,
                    Some(graph.into()),
                )
                .collect::<io::Result<Vec<_>>>()?; // bounded: the few values of one control property.
            for quad in old {
                self.remove(quad.as_ref())?;
            }
        }
        for quad in stated {
            self.insert(quad.as_ref())?;
        }
        Ok(())
    }

    pub fn contains(&self, quad: QuadRef<'_>) -> io::Result<bool> {
        self.0.contains(quad).map_err(error)
    }

    pub fn remove(&mut self, quad: QuadRef<'_>) -> io::Result<()> {
        self.0.remove(quad);
        Ok(())
    }

    pub fn remove_named_graph(
        &mut self,
        graph: NamedNodeRef<'_>,
    ) -> io::Result<()> {
        self.0.remove_named_graph(graph).map_err(error)
    }

    pub fn quads_for_pattern(
        &self,
        s: Option<NamedOrBlankNodeRef<'_>>,
        p: Option<NamedNodeRef<'_>>,
        o: Option<TermRef<'_>>,
        g: Option<GraphNameRef<'_>>,
    ) -> Quads<'_> {
        Box::new(
            self.0
                .quads_for_pattern(s, p, o, g)
                .map(|r| r.map_err(error)),
        )
    }
}

#[cfg(test)]
mod migration_tests {
    use {
        super::*,
        oxrdf::{GraphName, NamedNode},
    };

    #[test]
    fn transactional_streams_read_staged_writes_and_abort_without_promoting()
    -> io::Result<()> {
        let store = BackendStore::memory()?;
        let quad = Quad::new(
            NamedNode::new_unchecked("urn:test:subject"),
            NamedNode::new_unchecked("urn:test:predicate"),
            NamedNode::new_unchecked("urn:test:object"),
            GraphName::DefaultGraph,
        );
        let result = store.transaction::<(), io::Error>(|mut tx| {
            tx.insert(quad.as_ref())?;
            let QueryResults::Solutions(mut rows) = tx.query(
                "SELECT ?object WHERE { <urn:test:subject> \
                 <urn:test:predicate> ?object }",
            )?
            else {
                panic!("expected SELECT")
            };
            assert_eq!(
                rows.next().transpose().map_err(error)?.unwrap()["object"],
                quad.object
            );
            assert!(rows.next().is_none());
            drop(rows);
            tx.remove(quad.as_ref())?;
            tx.insert(quad.as_ref())?;
            Err(io::Error::other("abort staged operation"))
        });
        assert!(result.is_err());
        assert!(store.is_empty()?);
        store.transaction::<_, io::Error>(|mut tx| tx.insert(quad.as_ref()))?;
        assert!(store.contains(quad.as_ref())?);
        Ok(())
    }
}

/// RocksDB appends `/`-separated file names to the store directory, which a
/// Windows verbatim path (`\\?\C:\...`, as returned by canonicalization)
/// does not accept. Open local drive paths in their ordinary form.
fn storage_path(path: std::path::PathBuf) -> std::path::PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC\\") => rest.into(),
        _ => path,
    }
}

#[cfg(test)]
mod storage_path_tests {
    #[test]
    fn verbatim_drive_paths_open_in_ordinary_form() {
        assert_eq!(
            super::storage_path(r"\\?\C:\data\store".into()),
            std::path::PathBuf::from(r"C:\data\store")
        );
        assert_eq!(
            super::storage_path(r"\\?\UNC\host\share\store".into()),
            std::path::PathBuf::from(r"\\?\UNC\host\share\store")
        );
        assert_eq!(
            super::storage_path("/var/lib/store".into()),
            std::path::PathBuf::from("/var/lib/store")
        );
    }

    #[test]
    fn a_canonical_directory_opens_as_a_persistent_store() -> std::io::Result<()>
    {
        let root = tempfile::tempdir()?;
        let store = root.path().canonicalize()?.join("store");
        super::BackendStore::open(store)?;
        Ok(())
    }
}
