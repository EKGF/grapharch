//! Common stage operations. Remote transactions never mirror data into a local
//! store.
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
    std::{
        io::{self, Write},
        sync::Arc,
    },
};
pub(crate) mod remote;
pub use remote::SparqlStoreConfig;
pub enum BackendStore {
    Embedded(Store),
    Remote(Arc<remote::RemoteStore>),
}
pub enum Transaction<'a, 'store> {
    Embedded(&'a mut EmbeddedTransaction<'store>),
    Remote(remote::RemoteSession),
}
pub(crate) type Quads<'a> = Box<dyn Iterator<Item = io::Result<Quad>> + 'a>;
fn error(error: impl std::error::Error + Send + Sync + 'static) -> io::Error {
    io::Error::other(error)
}
impl BackendStore {
    pub fn memory() -> io::Result<Self> {
        Ok(Self::Embedded(Store::new().map_err(error)?))
    }

    pub fn open(path: std::path::PathBuf) -> io::Result<Self> {
        Ok(Self::Embedded(
            Store::open(storage_path(path)).map_err(error)?,
        ))
    }

    pub fn query(&self, query: &str) -> io::Result<QueryResults<'static>> {
        match self {
            Self::Embedded(s) => {
                SparqlEvaluator::new()
                    .parse_query(query)
                    .map_err(error)?
                    .on_store(s)
                    .execute()
                    .map_err(error)
            },
            Self::Remote(s) => s.session()?.query(query),
        }
    }

    pub fn update(&self, query: &str) -> io::Result<()> {
        match self {
            Self::Embedded(s) => s.update(query).map_err(error),
            Self::Remote(s) => {
                let session = s.session()?;
                match session.update(query) {
                    Ok(()) => session.commit(),
                    Err(e) => {
                        session.rollback()?;
                        Err(e)
                    },
                }
            },
        }
    }

    pub fn contains(&self, quad: QuadRef<'_>) -> io::Result<bool> {
        match self {
            Self::Embedded(s) => s.contains(quad).map_err(error),
            Self::Remote(s) => {
                let session = s.session()?;
                let found = session
                    .quads_for_pattern(
                        Some(quad.subject),
                        Some(quad.predicate),
                        Some(quad.object),
                        Some(quad.graph_name),
                    )
                    .next()
                    .transpose()?
                    .is_some();
                session.rollback()?;
                Ok(found)
            },
        }
    }

    pub fn insert(&self, quad: QuadRef<'_>) -> io::Result<()> {
        match self {
            Self::Embedded(s) => s.insert(quad).map_err(error),
            Self::Remote(s) => {
                let session = s.session()?;
                session.insert(quad)?;
                session.commit()?;
                Ok(())
            },
        }
    }

    pub fn is_empty(&self) -> io::Result<bool> {
        match self {
            Self::Embedded(s) => s.is_empty().map_err(error),
            Self::Remote(s) => {
                let session = s.session()?;
                let empty = session
                    .quads_for_pattern(None, None, None, None)
                    .next()
                    .transpose()?
                    .is_none();
                session.rollback()?;
                Ok(empty)
            },
        }
    }

    pub fn quads_for_pattern(
        &self,
        s: Option<NamedOrBlankNodeRef<'_>>,
        p: Option<NamedNodeRef<'_>>,
        o: Option<TermRef<'_>>,
        g: Option<GraphNameRef<'_>>,
    ) -> Quads<'_> {
        match self {
            Self::Embedded(store) => {
                Box::new(
                    store
                        .quads_for_pattern(s, p, o, g)
                        .map(|r| r.map_err(error)),
                )
            },
            Self::Remote(store) => {
                match store.session() {
                    Ok(session) => session.quads_for_pattern(s, p, o, g),
                    Err(e) => Box::new(std::iter::once(Err(e))),
                }
            },
        }
    }

    pub fn transaction<T, E>(
        &self,
        f: impl for<'a, 'store> Fn(Transaction<'a, 'store>) -> Result<T, E>,
    ) -> Result<T, E>
    where
        E: std::error::Error + 'static + From<StorageError> + From<io::Error>,
    {
        match self {
            Self::Embedded(s) => {
                let mut tx = s.start_transaction().map_err(E::from)?;
                let value = f(Transaction::Embedded(&mut tx))?;
                tx.commit().map_err(E::from)?;
                Ok(value)
            },
            Self::Remote(s) => {
                let session = s.session().map_err(E::from)?;
                match f(Transaction::Remote(session.clone())) {
                    Ok(value) => {
                        session.commit().map_err(E::from)?;
                        Ok(value)
                    },
                    Err(error) => {
                        session.rollback().map_err(E::from)?;
                        Err(error)
                    },
                }
            },
        }
    }

    /// Write every statement as `rename` gives it, as N-Quads in the store's
    /// own order.
    pub fn dump_to_writer<W: Write>(
        &self,
        writer: W,
        rename: impl Fn(Quad) -> Quad,
    ) -> io::Result<W> {
        let mut output = NQuadLineWriter::new(writer)?;
        match self {
            Self::Embedded(s) => {
                for quad in s.iter() {
                    output.write(&rename(quad.map_err(error)?))?;
                }
            },
            Self::Remote(s) => {
                let session = s.session()?;
                for quad in session.quads_for_pattern(None, None, None, None) {
                    output.write(&rename(quad?))?;
                }
                session.rollback()?;
            },
        }
        Ok(output.into_inner())
    }
}
impl Transaction<'_, '_> {
    pub fn query(&self, query: &str) -> io::Result<QueryResults<'_>> {
        match self {
            Self::Embedded(s) => {
                SparqlEvaluator::new()
                    .parse_query(query)
                    .map_err(error)?
                    .on_transaction(s)
                    .execute()
                    .map_err(error)
            },
            Self::Remote(s) => s.query(query),
        }
    }

    pub fn update(&mut self, query: &str) -> io::Result<()> {
        match self {
            Self::Embedded(s) => s.update(query).map_err(error),
            Self::Remote(s) => s.update(query),
        }
    }

    pub fn insert(&mut self, quad: QuadRef<'_>) -> io::Result<()> {
        match self {
            Self::Embedded(s) => {
                s.insert(quad);
                Ok(())
            },
            Self::Remote(s) => {
                s.insert(quad)?;
                Ok(())
            },
        }
    }

    /// Remove every value of the `cleared` properties in `graph`, then state
    /// `stated`: one update at a remote store, index operations here.
    pub(super) fn restate(
        &mut self,
        graph: NamedNodeRef<'_>,
        cleared: &[(NamedNodeRef<'_>, NamedNodeRef<'_>)],
        stated: &[Quad],
    ) -> io::Result<()> {
        if let Self::Remote(session) = self {
            let mut update = String::new();
            for (subject, predicate) in cleared {
                let pattern =
                    format!("GRAPH {graph} {{ {subject} {predicate} ?old }}");
                update.push_str(&format!(
                    "DELETE {{ {pattern} }} WHERE {{ {pattern} }} ; "
                ));
            }
            update.push_str("INSERT DATA {");
            for quad in stated {
                update.push(' ');
                update.push_str(&remote::quad_pattern(quad.as_ref()));
            }
            update.push_str(" }");
            return session.update(&update);
        }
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
        match self {
            Self::Embedded(s) => s.contains(quad).map_err(error),
            Self::Remote(s) => {
                Ok(s.quads_for_pattern(
                    Some(quad.subject),
                    Some(quad.predicate),
                    Some(quad.object),
                    Some(quad.graph_name),
                )
                .next()
                .transpose()?
                .is_some())
            },
        }
    }

    pub fn remove(&mut self, quad: QuadRef<'_>) -> io::Result<()> {
        match self {
            Self::Embedded(s) => {
                s.remove(quad);
                Ok(())
            },
            Self::Remote(s) => {
                s.update(&format!(
                    "DELETE DATA {{ {} }}",
                    remote::quad_pattern(quad)
                ))?;
                Ok(())
            },
        }
    }

    pub fn remove_named_graph(
        &mut self,
        graph: NamedNodeRef<'_>,
    ) -> io::Result<()> {
        match self {
            Self::Embedded(s) => s.remove_named_graph(graph).map_err(error),
            Self::Remote(s) => {
                s.update(&format!("DROP SILENT GRAPH {graph}"))?;
                Ok(())
            },
        }
    }

    pub fn quads_for_pattern(
        &self,
        s: Option<NamedOrBlankNodeRef<'_>>,
        p: Option<NamedNodeRef<'_>>,
        o: Option<TermRef<'_>>,
        g: Option<GraphNameRef<'_>>,
    ) -> Quads<'_> {
        match self {
            Self::Embedded(store) => {
                Box::new(
                    store
                        .quads_for_pattern(s, p, o, g)
                        .map(|r| r.map_err(error)),
                )
            },
            Self::Remote(store) => store.quads_for_pattern(s, p, o, g),
        }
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
