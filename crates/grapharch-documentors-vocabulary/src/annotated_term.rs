//! One explicitly annotated RDF term becomes one reference fragment. Selection
//! and publication arrangement remain outside this documentor.
use {
    super::{
        query_caption::QueryCaption,
        shacl_queries::{Queries, QueryOwner},
        term_body::{OmittedFacts, Part, Row, TermBody},
        term_facts::TermFacts,
    },
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        anonymous_order::{AnonymousOrder, ExpressionLimit},
        dataset::{Dataset, Stage, identity},
        diagnostics::Severity,
        documentor::Documentor,
        namespace::{RDF_TYPE, term},
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::{
        collections::{BTreeMap, HashSet},
        sync::Arc,
    },
};

/// Generate a reference fragment for one RDF resource with an explicit label
/// and Dublin Core definition in a selected language.
pub struct AnnotatedTermDocumentor {
    dataset:            Dataset,
    snapshot:           NamedNode,
    diagram_metadata:   NamedNode,
    project:            NamedNode,
    subject:            NamedNode,
    language:           String,
    prefixes:           Arc<BTreeMap<String, String>>,
    documented:         Arc<HashSet<NamedNode>>,
    source_annotations: bool,
    family_reference:   bool,
    label_heading:      bool,
    /// An explicit anchor placed under the heading.
    term_anchor:        Option<String>,
    arrangement:        super::skos::Decoration,
    ontology_context:   Option<NamedNode>,
    class_diagrams:     grapharch_core::class_diagram::ClassDiagrams,
}
impl AnnotatedTermDocumentor {
    pub fn processor_identity(project: &str, language: &str) -> NamedNode {
        identity("annotated-term-documentor", &[project, language])
    }

    /// Bind one term and its annotation policy to a pinned collected graph.
    pub fn new(
        dataset: Dataset,
        snapshot: NamedNode,
        project: &str,
        subject: NamedNode,
        language: &str,
        prefixes: Arc<BTreeMap<String, String>>,
        documented: Arc<HashSet<NamedNode>>,
    ) -> Result<Self> {
        Ok(Self {
            dataset,
            diagram_metadata: snapshot.clone(),
            snapshot,
            project: NamedNode::new(project)?,
            subject,
            language: language.into(),
            prefixes,
            documented,
            source_annotations: false,
            family_reference: false,
            label_heading: false,
            term_anchor: None,
            arrangement: super::skos::Decoration::default(),
            ontology_context: None,
            class_diagrams: grapharch_core::class_diagram::ClassDiagrams::local(
            ),
        })
    }

    /// Resolve endpoint declarations from the same pinned publication inputs,
    /// while retaining this term's source-local relationship assertions.
    pub fn with_diagram_metadata(mut self, snapshot: NamedNode) -> Self {
        self.diagram_metadata = snapshot;
        self
    }

    /// Share one diagram policy and renderer across a build's documentors.
    pub fn with_class_diagrams(
        mut self,
        class_diagrams: grapharch_core::class_diagram::ClassDiagrams,
    ) -> Self {
        self.class_diagrams = class_diagrams;
        self
    }

    /// Publish the source's supplied English annotations without inventing
    /// missing labels or definitions. Missing annotations become warnings.
    pub fn with_source_annotations(mut self) -> Self {
        self.source_annotations = true;
        self
    }

    /// Head the term with its label, else its compact IRI, and show its IRI
    /// once beside the predicate table.
    /// Place an explicit anchor, such as `term:Berth`, under the heading.
    pub fn with_term_anchor(mut self, anchor: &str) -> Self {
        self.term_anchor = Some(anchor.to_owned());
        self
    }

    pub fn with_label_heading(mut self) -> Self {
        self.label_heading = true;
        self
    }

    /// Nest a consistently labelled term under its family's type section.
    pub fn with_family_reference(mut self) -> Self {
        self.source_annotations = true;
        self.family_reference = true;
        self
    }

    pub fn with_arrangement(
        mut self,
        arrangement: super::skos::Decoration,
    ) -> Self {
        self.arrangement = arrangement;
        self
    }

    /// Identify the ontology whose reference contains this term. Source RDF is
    /// retained; this context only removes redundant presentation metadata.
    pub fn with_ontology_context(mut self, ontology: NamedNode) -> Self {
        self.ontology_context = Some(ontology);
        self
    }

    async fn anonymous_facts(
        &self,
        view: &RevisionView,
        iri: &NamedNode,
    ) -> Result<Vec<(NamedNode, Term)>> {
        let order = AnonymousOrder::new(&self.dataset, view);
        let facts = order.facts(iri).await?;
        ensure!(
            !facts.is_empty(),
            "anonymous RDF expression has no retained facts for {}",
            self.subject
        );
        order
            .arrange(facts)
            .await
            .with_context(|| format!("ordering facts of {}", self.subject))
    }

    async fn source_collection(
        &self,
        view: &RevisionView,
        mut facts: Vec<(NamedNode, Term)>,
        references: &mut HashSet<NamedNode>,
        path: &mut HashSet<NamedNode>,
        depth: usize,
        queries: &mut Queries,
    ) -> Result<String> {
        const FIRST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
        const REST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#rest";
        const NIL: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#nil";
        let mut items = Vec::new();
        let mut cells = Vec::new();
        loop {
            ensure!(
                items.len() < 4096,
                ExpressionLimit::new(format!(
                    "RDF collection exceeds 4096-item budget for {}",
                    self.subject
                ))
            );
            let first: Vec<_> =
                facts.iter().filter(|(p, _)| p.as_str() == FIRST).collect();
            let rest: Vec<_> =
                facts.iter().filter(|(p, _)| p.as_str() == REST).collect();
            ensure!(
                first.len() == 1 && rest.len() == 1,
                "malformed RDF collection for {}: each cell needs exactly one \
                 rdf:first and rdf:rest",
                self.subject
            );
            let mut item = self
                .source_value(
                    view,
                    &first[0].1,
                    references,
                    path,
                    depth + 1,
                    queries,
                )
                .await?;
            let Term::NamedNode(next) = &rest[0].1 else {
                anyhow::bail!(
                    "malformed RDF collection for {}: rdf:rest must identify \
                     a list cell or rdf:nil",
                    self.subject
                )
            };
            let next = next.clone();
            let mut annotations = Vec::new();
            let caption = QueryCaption::from_facts(&facts, &self.language)?;
            for (predicate, object) in &facts {
                if predicate.as_str() == FIRST ||
                    predicate.as_str() == REST ||
                    (predicate.as_str() == RDF_TYPE &&
                        matches!(object, Term::NamedNode(n) if n.as_str() == "http://www.w3.org/1999/02/22-rdf-syntax-ns#List"))
                {
                    continue;
                }
                let value = if let Some(code) = queries.capture(
                    predicate,
                    object,
                    QueryOwner::Anonymous(&caption),
                )? {
                    code
                } else {
                    self.source_value(
                        view,
                        object,
                        references,
                        path,
                        depth + 1,
                        queries,
                    )
                    .await?
                };
                annotations.push(format!(
                    "{}: {value}",
                    code(&self.compact(predicate))
                ));
            }
            if !annotations.is_empty() {
                item.push_str(&format!(
                    " (list-cell annotations: {})",
                    annotations.join("; ")
                ));
            }
            items.push(item);
            if next.as_str() == NIL {
                break;
            }
            ensure!(
                path.insert(next.clone()),
                "cyclic RDF collection for {}",
                self.subject
            );
            cells.push(next.clone());
            facts = self.anonymous_facts(view, &next).await?;
        }
        for cell in cells {
            path.remove(&cell);
        }
        Ok(format!("({})", items.join(", ")))
    }

    fn source_value<'a>(
        &'a self,
        view: &'a RevisionView,
        value: &'a Term,
        references: &'a mut HashSet<NamedNode>,
        path: &'a mut HashSet<NamedNode>,
        depth: usize,
        queries: &'a mut Queries,
    ) -> futures::future::BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            ensure!(
                depth <= 24,
                "anonymous RDF expression exceeds depth budget for {}",
                self.subject
            );
            match value {
                Term::NamedNode(iri)
                    if iri.as_str().starts_with("urn:grapharch:skolem:") =>
                {
                    ensure!(
                        path.insert(iri.clone()),
                        "cyclic anonymous RDF expression for {}",
                        self.subject
                    );
                    let facts = self.anonymous_facts(view, iri).await?;
                    let rendered = if facts.iter().any(|(p, _)| {
                        matches!(p.as_str(),
                        "http://www.w3.org/1999/02/22-rdf-syntax-ns#first" |
                        "http://www.w3.org/1999/02/22-rdf-syntax-ns#rest")
                    }) {
                        self.source_collection(
                            view, facts, references, path, depth, queries,
                        )
                        .await?
                    } else {
                        let mut pairs = Vec::new();
                        let caption =
                            QueryCaption::from_facts(&facts, &self.language)?;
                        for (predicate, object) in facts {
                            let object = if let Some(code) = queries.capture(
                                &predicate,
                                &object,
                                QueryOwner::Anonymous(&caption),
                            )? {
                                code
                            } else {
                                self.source_value(
                                    view,
                                    &object,
                                    references,
                                    path,
                                    depth + 1,
                                    queries,
                                )
                                .await?
                            };
                            pairs.push(format!(
                                "{}: {object}",
                                code(&self.compact(&predicate))
                            ));
                        }
                        format!("({})", pairs.join("; "))
                    };
                    path.remove(iri);
                    Ok(rendered)
                },
                Term::NamedNode(iri)
                    if iri.as_str() ==
                        "http://www.w3.org/1999/02/22-rdf-syntax-ns#nil" =>
                {
                    Ok("()".into())
                },
                Term::NamedNode(iri) if self.documented.contains(iri) => {
                    references.insert(iri.clone());
                    Ok(format!(
                        "[{}]({})",
                        escape(&self.compact(iri)),
                        iri.as_str()
                    ))
                },
                Term::NamedNode(iri) => Ok(self.undocumented(iri)),
                Term::Literal(value) => literal_value(value),
                _ => anyhow::bail!("unsupported source RDF value"),
            }
        })
    }

    /// Stable fragment identity, independent of output format and placement.
    pub fn fragment_id(&self) -> NamedNode {
        Self::fragment_identity(&self.project, &self.subject, &self.language)
    }

    /// The fragment of the topic about `subject`.
    pub fn fragment_identity(
        project: &NamedNode,
        subject: &NamedNode,
        language: &str,
    ) -> NamedNode {
        identity("annotated-term-fragment", &[
            project.as_str(),
            subject.as_str(),
            language,
        ])
    }

    /// A term this publication does not document: an `http(s)` IRI links
    /// to itself, which the reference classifier may lead to the sibling
    /// website documenting its namespace; any other IRI is code.
    fn undocumented(&self, iri: &NamedNode) -> String {
        let text = code(&self.compact(iri));
        if iri.as_str().starts_with("https://") ||
            iri.as_str().starts_with("http://")
        {
            format!("[{text}](<{}>)", iri.as_str())
        } else {
            text
        }
    }

    fn compact(&self, iri: &NamedNode) -> String {
        self.prefixes
            .iter()
            .filter_map(|(namespace, prefix)| {
                iri.as_str()
                    .strip_prefix(namespace)
                    .map(|local| (namespace.len(), prefix, local))
            })
            .max_by_key(|(length, _, _)| *length)
            .map(|(_, prefix, local)| format!("{prefix}:{local}"))
            .unwrap_or_else(|| iri.as_str().into())
    }

    async fn union(
        &self,
        view: &RevisionView,
        predicate: &NamedNode,
        value: &Term,
        references: &mut HashSet<NamedNode>,
    ) -> Result<String> {
        // Anchor through the named subject: SPARQL blank-node labels are
        // patterns, not identifiers of stored blank nodes.
        let pattern = view.pattern(&format!("{} {predicate} ?root . ?root <http://www.w3.org/2002/07/owl#unionOf> ?list . ?list <http://www.w3.org/1999/02/22-rdf-syntax-ns#rest>*/<http://www.w3.org/1999/02/22-rdf-syntax-ns#first> ?member", self.subject), 2);
        let mut rows = self
            .dataset
            .select(format!(
                "SELECT DISTINCT ?root ?member WHERE {{ {pattern} }} ORDER BY \
                 ?member LIMIT 65"
            ))
            .await?;
        let mut members = Vec::new();
        while let Some(row) = rows.next().await? {
            if &row["root"] != value {
                continue;
            }
            ensure!(
                members.len() < 64,
                ExpressionLimit::new("OWL union exceeds member budget")
            );
            let Term::NamedNode(iri) = &row["member"] else {
                anyhow::bail!("OWL union members must be named resources")
            };
            members.push(
                if self.documented.contains(iri) {
                    references.insert(iri.clone());
                    format!(
                        "[{}]({})",
                        escape(&self.compact(iri)),
                        iri.as_str()
                    )
                } else {
                    self.undocumented(iri)
                },
            );
        }
        ensure!(
            !members.is_empty(),
            "unsupported anonymous RDF expression on {} {predicate}",
            self.subject
        );
        Ok(format!("union of {}", members.join(", ")))
    }

    fn selected(&self, literal: &Literal) -> bool {
        grapharch_documentor_support::description::selected(
            literal,
            &self.language,
        )
    }
}

/// The topic of one term, composed but not yet written, so that its page
/// can decide whether it still has room for it.
pub struct TermTopic<'a> {
    documentor:         &'a AnnotatedTermDocumentor,
    body:               String,
    revision:           String,
    // bounded: the facts shown and their anonymous values.
    references:         HashSet<NamedNode>,
    missing_label:      bool,
    missing_definition: bool,
    omitted:            Option<OmittedFacts>,
}

#[async_trait]
impl Documentor for AnnotatedTermDocumentor {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        self.topic().await?.write(writer).await
    }
}

impl AnnotatedTermDocumentor {
    /// Render one fact's value; `None` when it is too large to describe,
    /// which leaves no trace of it in `references` or `queries`.
    async fn fact_value(
        &self,
        view: &RevisionView,
        predicate: &NamedNode,
        value: &Term,
        references: &mut HashSet<NamedNode>,
        queries: &mut Queries,
    ) -> Result<Option<String>> {
        let captured = queries.len();
        let mut found = HashSet::new(); // bounded: one value's description.
        let rendered = self
            .rendered_value(view, predicate, value, &mut found, queries)
            .await;
        match rendered {
            Ok(text) => {
                references.extend(found);
                Ok(Some(text))
            },
            Err(error) if ExpressionLimit::caused(&error) => {
                queries.truncate(captured);
                Ok(None)
            },
            Err(error) => Err(error),
        }
    }

    async fn rendered_value(
        &self,
        view: &RevisionView,
        predicate: &NamedNode,
        value: &Term,
        references: &mut HashSet<NamedNode>,
        queries: &mut Queries,
    ) -> Result<String> {
        if let Some(code) =
            queries.capture(predicate, value, QueryOwner::Subject)?
        {
            return Ok(code)
        }
        // A defining source is always shown as the source states it.
        if self.source_annotations ||
            predicate.as_str() ==
                "http://www.w3.org/2000/01/rdf-schema#isDefinedBy"
        {
            return self
                .source_value(
                    view,
                    value,
                    references,
                    &mut HashSet::new(),
                    0,
                    queries,
                )
                .await
        }
        Ok(match value {
            Term::NamedNode(iri) if self.documented.contains(iri) => {
                references.insert(iri.clone());
                format!(
                    "[{}]({})",
                    escape(&self.compact(iri)),
                    iri.as_str()
                )
            },
            Term::NamedNode(iri)
                if iri.as_str().starts_with("urn:grapharch:skolem:") =>
            {
                self.union(view, predicate, value, references).await?
            },
            Term::NamedNode(iri) => self.undocumented(iri),
            Term::Literal(value) => {
                let suffix = if let Some(language) = value.language() {
                    format!(" (@{})", escape(language))
                } else if value.datatype().as_str() !=
                    "http://www.w3.org/2001/XMLSchema#string"
                {
                    format!(
                        " ({})",
                        code(&self.compact(&value.datatype().into_owned()))
                    )
                } else {
                    String::new()
                };
                format!("{}{}", literal_value(value)?, suffix)
            },
            Term::BlankNode(_) => {
                self.union(view, predicate, value, references).await?
            },
        })
    }

    /// Compose the term's topic without writing it.
    pub async fn topic(&self) -> Result<TermTopic<'_>> {
        let view =
            RevisionView::new(self.dataset.clone(), self.snapshot.clone());
        let mut label = Vec::new();
        let mut preferred_labels = Vec::new();
        let mut shape_names = Vec::new();
        let mut titles = Vec::new();
        let mut definitions = Vec::new();
        let mut markdown_descriptions = Vec::new();
        let mut comments = Vec::new();
        let mut notes = Vec::new();
        let mut facts = Vec::new();
        let mut defining_sources = Vec::new(); // bounded: MAX_FACTS.
        let mut types = Vec::new();
        let mut references = HashSet::new();
        let mut hash = Sha256::new();
        let mut examples = Vec::new();
        let mut queries = Queries::default();
        let mut caption = QueryCaption::default();
        let TermFacts { kept, stated } =
            TermFacts::read(&self.dataset, &view, &self.subject)
                .await
                .with_context(|| {
                    format!("reading facts of {}", self.subject)
                })?;
        let mut unread = stated - kept.len();
        for (predicate, object) in &kept {
            let value = object;
            hash.update(format!("{predicate} {value}\n"));
            caption.observe(predicate, value, &self.language)?;
            if predicate.as_str() ==
                "http://www.w3.org/2000/01/rdf-schema#isDefinedBy"
            {
                defining_sources.push(value.clone());
                continue;
            }
            let values = match predicate.as_str() {
                "http://www.w3.org/2000/01/rdf-schema#label" => {
                    Some(&mut label)
                },
                "http://www.w3.org/2004/02/skos/core#prefLabel" => {
                    Some(&mut preferred_labels)
                },
                "http://www.w3.org/ns/shacl#name"
                    if self.source_annotations =>
                {
                    Some(&mut shape_names)
                },
                "http://purl.org/dc/terms/title" |
                "http://purl.org/dc/elements/1.1/title"
                    if self.source_annotations =>
                {
                    Some(&mut titles)
                },
                grapharch_documentor_support::description::MARKDOWN => {
                    Some(&mut markdown_descriptions)
                },
                "http://purl.org/dc/terms/description" => {
                    Some(&mut definitions)
                },
                "http://www.w3.org/2004/02/skos/core#definition" |
                "http://www.w3.org/ns/prov#definition" |
                "http://www.w3.org/ns/shacl#description" |
                "http://purl.org/dc/elements/1.1/description" => {
                    if self.source_annotations {
                        Some(&mut definitions)
                    } else {
                        continue;
                    }
                },
                "http://www.w3.org/2004/02/skos/core#example" => {
                    let Term::Literal(value) = value else {
                        anyhow::bail!("RDF example must be a literal")
                    };
                    if self.selected(value) {
                        examples.push(value.value().to_owned());
                    }
                    continue;
                },
                "http://www.w3.org/2004/02/skos/core#scopeNote" |
                "http://www.w3.org/2004/02/skos/core#note" => Some(&mut notes),
                "http://www.w3.org/2000/01/rdf-schema#comment" => {
                    if self.source_annotations {
                        Some(&mut definitions)
                    } else {
                        Some(&mut comments)
                    }
                },
                _ => None,
            };
            if let Some(values) = values {
                let Term::Literal(value) = value else {
                    anyhow::bail!("term annotation must be a literal")
                };
                if self.selected(value) {
                    values.push(value.value().to_owned());
                }
                if !matches!(
                    predicate.as_str(),
                    "http://www.w3.org/2000/01/rdf-schema#label" |
                        "http://www.w3.org/2004/02/skos/core#prefLabel" |
                        "http://www.w3.org/ns/shacl#name" |
                        "http://purl.org/dc/terms/title" |
                        "http://purl.org/dc/elements/1.1/title"
                ) {
                    continue;
                }
            }
            let Some(value) = self
                .fact_value(
                    &view,
                    predicate,
                    value,
                    &mut references,
                    &mut queries,
                )
                .await?
            else {
                unread += 1;
                continue;
            };
            if predicate.as_str() == RDF_TYPE &&
                let Term::NamedNode(iri) = object
            {
                types.push((iri.clone(), value.clone()));
            }
            facts.push(Row {
                text: format!(
                    "| {} | {value} |",
                    code(&self.compact(predicate))
                ),
                fact: true,
            });
        }
        let defined_by = NamedNode::new_unchecked(
            "http://www.w3.org/2000/01/rdf-schema#isDefinedBy",
        );
        if defining_sources.is_empty() && self.ontology_context.is_some() {
            facts.push(Row {
                text: format!(
                    "| {} | Not declared in collected sources. |",
                    code(&self.compact(&defined_by))
                ),
                fact: false,
            });
        } else if !self.ontology_context.as_ref().is_some_and(|ontology| {
            !defining_sources.is_empty() &&
                defining_sources
                    .iter()
                    .all(|value| value == &Term::NamedNode(ontology.clone()))
        }) {
            for value in &defining_sources {
                let Some(value) = self
                    .fact_value(
                        &view,
                        &defined_by,
                        value,
                        &mut references,
                        &mut queries,
                    )
                    .await?
                else {
                    unread += 1;
                    continue;
                };
                facts.push(Row {
                    text: format!(
                        "| {} | {value} |",
                        code(&self.compact(&defined_by))
                    ),
                    fact: true,
                });
            }
        }
        ensure!(
            self.source_annotations || preferred_labels.len() <= 1,
            "{} has ambiguous skos:prefLabel annotations for {}",
            self.subject,
            self.language
        );
        if !preferred_labels.is_empty() {
            label = preferred_labels;
        } else if label.is_empty() {
            label = if shape_names.is_empty() {
                titles
            } else {
                shape_names
            };
        }
        let described = markdown_descriptions.len();
        let markdown = if self.source_annotations {
            markdown_descriptions.sort();
            markdown_descriptions.dedup();
            let mut bodies = Vec::new(); // bounded: MAX_FACTS above.
            for body in markdown_descriptions {
                if let Some(body) =
                    grapharch_documentor_support::description::select(
                        vec![body],
                        &self.subject,
                        &self.language,
                    )?
                {
                    bodies.push(body);
                }
            }
            if bodies.is_empty() {
                None
            } else {
                Some(bodies.join("\n\n---\n\n"))
            }
        } else {
            grapharch_documentor_support::description::select(
                markdown_descriptions,
                &self.subject,
                &self.language,
            )?
        };
        if markdown.is_none() {
            notes.extend(comments);
        }
        ensure!(
            self.source_annotations || label.len() == 1,
            "{} requires exactly one label for {}",
            self.subject,
            self.language
        );
        ensure!(
            markdown.is_some() ||
                self.source_annotations ||
                definitions.len() == 1,
            "{} requires exactly one Dublin Core description for {}",
            self.subject,
            self.language
        );
        let missing_label = label.is_empty();
        let missing_definition = markdown.is_none() && definitions.is_empty();
        let defined = if markdown.is_some() {
            described
        } else {
            definitions.len()
        };
        let mut distinct_definitions = HashSet::new();
        definitions.retain(|definition| {
            distinct_definitions.insert(definition.clone())
        });
        let definition_text = match markdown {
            Some(body) => super::run_in_headings::run_in(&body)?,
            None => {
                definitions
                    .iter()
                    .map(|value| escape(value))
                    .collect::<Vec<_>>()
                    .join("\n\n")
            },
        };
        let gaps = if self.source_annotations {
            grapharch_documentor_support::description::missing_annotations(
                missing_label,
                missing_definition,
                &self.language,
            )
            .map(|message| format!("\n\n> [!WARNING]\n> {message}\n"))
            .unwrap_or_default()
        } else {
            String::new()
        };
        let individual = types.iter().any(|(iri, _)| {
            iri.as_str() == "http://www.w3.org/2002/07/owl#NamedIndividual"
        });
        let heading =
            if self.family_reference || (self.label_heading && !individual) {
                if label.is_empty() {
                    self.compact(&self.subject)
                } else {
                    label.join("; ")
                }
            } else if individual {
                let name = if label.is_empty() {
                    self.compact(&self.subject)
                } else {
                    label.join("; ")
                };
                format!("Named individual: {name}")
            } else {
                self.compact(&self.subject)
            };
        let mut individual_summary = String::new();
        if individual {
            let (roles, classes): (Vec<_>, Vec<_>) =
                types
                    .iter()
                    .filter(|(iri, _)| {
                        iri.as_str() !=
                            "http://www.w3.org/2002/07/owl#NamedIndividual"
                    })
                    .partition(|(iri, _)| {
                        matches!(iri.as_str(),
                    "http://www.w3.org/2002/07/owl#Class" |
                    "http://www.w3.org/2000/01/rdf-schema#Class" |
                    "http://www.w3.org/2000/01/rdf-schema#Datatype" |
                    "http://www.w3.org/2002/07/owl#ObjectProperty" |
                    "http://www.w3.org/2002/07/owl#DatatypeProperty" |
                    "http://www.w3.org/2002/07/owl#AnnotationProperty")
                    });
            if !classes.is_empty() {
                individual_summary.push_str(&format!(
                    "\n\n**Instance of:** {}",
                    classes
                        .iter()
                        .map(|(_, rendered)| rendered.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            if !roles.is_empty() {
                individual_summary.push_str(&format!(
                    "\n\n**Also declared as:** {}",
                    roles
                        .iter()
                        .map(|(_, rendered)| rendered.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
        let depth = self
            .arrangement
            .depth
            .unwrap_or(if self.family_reference { 2 } else { 1 })
            as usize;
        let mut query_sections = String::new();
        queries.append(&mut query_sections, depth + 2, &caption);
        let mut diagram = String::new();
        if self.class_diagrams.enabled() &&
            types.iter().any(|(kind, _)| {
                kind.as_str() == "http://www.w3.org/2002/07/owl#Class"
            })
        {
            let metadata = RevisionView::new(
                self.dataset.clone(),
                self.diagram_metadata.clone(),
            );
            grapharch_core::class_diagram::append(
                &self.dataset,
                grapharch_core::class_diagram::Views {
                    assertions: &view,
                    metadata:   &metadata,
                    language:   &self.language,
                },
                &self.subject,
                &self.prefixes,
                &self.documented,
                &mut diagram,
            )
            .await?;
        }
        let exemplified = examples.len();
        let mut example_blocks = String::new();
        for example in examples {
            let width = example
                .split(|c| c != '`')
                .map(str::len)
                .max()
                .unwrap_or(0)
                .max(2) +
                1;
            let fence = "`".repeat(width);
            example_blocks.push_str(&format!(
                "\n\n**Example:**\n\n{fence}turtle\n{example}\n{fence}\n"
            ));
        }
        let (body, omitted) = TermBody {
            marks: "#".repeat(depth + 1),
            heading: escape(&heading),
            anchor: self
                .term_anchor
                .as_ref()
                .map(|anchor| {
                    format!(
                        "[]({}{anchor})\n\n",
                        grapharch_core::anchor::PREFIX
                    )
                })
                .unwrap_or_default(),
            summary: Part::new(individual_summary, 0),
            definition: Part::new(definition_text, defined),
            gaps,
            notes: Part::new(
                notes
                    .iter()
                    .map(|note| format!("**Note:** {}", escape(note)))
                    .collect::<Vec<_>>()
                    .join("\n\n"),
                notes.len(),
            ),
            subject: grapharch_core::table_subject::Subject::new(
                if self.label_heading {
                    self.subject.as_str().to_owned()
                } else {
                    self.compact(&self.subject)
                },
                self.subject.as_str().to_owned(),
            )?
            .markdown()?,
            rows: facts,
            queries: query_sections,
            diagram,
            extra: self.arrangement.body.clone(),
            examples: Part::new(example_blocks, exemplified),
        }
        .compose(stated, unread);
        hash.update([
            u8::from(self.source_annotations),
            u8::from(self.label_heading),
        ]);
        hash.update(body.as_bytes());
        let revision = format!(
            "annotated-term-v7:{}:{}",
            self.language,
            hex::encode(hash.finalize())
        );
        Ok(TermTopic {
            documentor: self,
            body,
            revision,
            references,
            missing_label,
            missing_definition,
            omitted,
        })
    }
}

impl TermTopic<'_> {
    /// The size of the topic's Markdown.
    pub fn bytes(&self) -> usize { self.body.len() }

    /// Write the topic as its own contribution.
    pub async fn write(self, writer: &GraphWriter) -> Result<()> {
        let Self {
            documentor: term_documentor,
            body,
            revision,
            references,
            missing_label,
            missing_definition,
            omitted,
        } = self;
        let processor = AnnotatedTermDocumentor::processor_identity(
            term_documentor.project.as_str(),
            &term_documentor.language,
        );
        let contribution = identity("contribution", &[
            term_documentor.project.as_str(),
            processor.as_str(),
            term_documentor.subject.as_str(),
        ]);
        let mut stream = writer
            .begin_stage(
                term_documentor.project.as_str(),
                processor.as_str(),
                term_documentor.subject.as_str(),
                &revision,
                Stage::Document,
            )
            .await?;
        let fragment = term_documentor.fragment_id();
        let metadata: [(NamedNode, NamedNode, Term); 11] = [
            (
                processor.clone(),
                NamedNode::new_unchecked(RDF_TYPE),
                term("DocumentorUse").into(),
            ),
            (
                contribution.clone(),
                NamedNode::new_unchecked(RDF_TYPE),
                term("Contribution").into(),
            ),
            (
                contribution.clone(),
                term("project"),
                term_documentor.project.clone().into(),
            ),
            (
                contribution.clone(),
                term("processor"),
                processor.clone().into(),
            ),
            (
                contribution.clone(),
                term("source"),
                Literal::new_simple_literal(term_documentor.subject.as_str())
                    .into(),
            ),
            (
                contribution.clone(),
                term("revision"),
                Literal::new_simple_literal(&revision).into(),
            ),
            (
                fragment.clone(),
                NamedNode::new_unchecked(RDF_TYPE),
                term("Fragment").into(),
            ),
            (
                fragment.clone(),
                term("subject"),
                term_documentor.subject.clone().into(),
            ),
            (
                fragment.clone(),
                term("body"),
                Literal::new_simple_literal(body).into(),
            ),
            (
                fragment.clone(),
                term("format"),
                Literal::new_simple_literal("text/markdown").into(),
            ),
            (
                fragment.clone(),
                term("contribution"),
                contribution.clone().into(),
            ),
        ];
        for (subject, predicate, object) in metadata {
            stream
                .write(Quad::new(
                    subject,
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        if term_documentor.family_reference ||
            term_documentor.arrangement.depth.is_some()
        {
            stream
                .write(Quad::new(
                    fragment.clone(),
                    term("headingDepth"),
                    Literal::from(
                        term_documentor.arrangement.depth.unwrap_or(2u32),
                    ),
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        for reference in references {
            stream
                .write(Quad::new(
                    fragment.clone(),
                    term("reference"),
                    reference,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        if term_documentor.source_annotations ||
            !term_documentor.arrangement.warnings.is_empty() ||
            omitted.is_some()
        {
            for (severity, missing, code, message) in
                [
                    (
                        missing_label,
                        "missing-source-label",
                        grapharch_documentor_support::description::missing_annotations(
                            true,
                            false,
                            &term_documentor.language,
                        )
                        .unwrap(),
                    ),
                    (
                        missing_definition,
                        "missing-source-definition",
                        grapharch_documentor_support::description::missing_annotations(
                            false,
                            true,
                            &term_documentor.language,
                        )
                        .unwrap(),
                    ),
                ]
                .into_iter()
                .map(|(missing, code, message)| {
                    (
                        Severity::Info,
                        missing && term_documentor.source_annotations,
                        code.to_owned(),
                        message,
                    )
                })
                .chain(term_documentor.arrangement.warnings.iter().map(
                    |(code, message)| {
                        (
                            Severity::Info,
                            true,
                            code.clone(),
                            message.clone(),
                        )
                    },
                ))
                .chain(omitted.iter().map(|omitted| {
                    (
                        Severity::Error,
                        true,
                        OmittedFacts::CODE.to_owned(),
                        format!(
                            "{}: {}, because {}",
                            term_documentor.subject,
                            omitted.sentence(),
                            OmittedFacts::limits()
                        ),
                    )
                }))
            {
                if missing {
                    let context =
                        grapharch_core::diagnostic_graph::Context {
                            graph:     NamedNode::new_unchecked(
                                "urn:grapharch:quality",
                            ),
                            id:        contribution.clone(),
                            project:   term_documentor.project.clone(),
                            about:     term_documentor.subject.clone(),
                            revision:  term_documentor.snapshot.clone(),
                            processor: processor.clone(),
                            source:    term_documentor.subject.as_str().into(),
                        };
                    let diagnostic =
                        grapharch_core::diagnostics::Diagnostic::new(
                            severity,
                            code.clone(),
                            message,
                            term_documentor.subject.as_str(),
                        )
                        .in_fragment(term_documentor.fragment_id().into_string());
                    let job = identity("source-quality", &[
                        term_documentor.subject.as_str(),
                        &code,
                        &revision,
                    ])
                    .into_string();
                    for quad in grapharch_core::diagnostic_graph::quads(
                        &context,
                        &job,
                        &[diagnostic],
                    )?
                    .into_iter()
                    .filter(|q| q.predicate != term("diagnosticCount"))
                    {
                        stream.write(quad).await?;
                    }
                }
            }
        }
        stream.complete().await?;
        Ok(())
    }
}
/// A literal's Markdown value: typed dates and date-times read as dates,
/// keeping their exact lexical form; every other literal stays verbatim.
fn literal_value(value: &oxrdf::Literal) -> Result<String> {
    Ok(
        match grapharch_core::temporal::TemporalLiteral::from_literal(value)? {
            Some(temporal) => temporal.markdown(),
            None => escape(value.value()),
        },
    )
}
pub use grapharch_core::markdown_escape::escape;
fn code(text: &str) -> String {
    let width = text.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1;
    let fence = "`".repeat(width);
    format!(
        "{fence} {} {fence}",
        text.replace('|', "\\|").replace(['\n', '\r'], " ")
    )
}
