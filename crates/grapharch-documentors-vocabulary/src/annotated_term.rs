//! One explicitly annotated RDF term becomes one reference fragment. Selection
//! and publication arrangement remain outside this documentor.
use {
    super::{
        query_caption::QueryCaption,
        shacl_queries::{Queries, QueryOwner},
        source_value::SourceValues,
        term_body::{OmittedFacts, Part, Row, TermBody},
        term_facts::TermFacts,
        value_defects::{TermIssue, ValueDefects},
    },
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_class_diagram::TextSize,
    grapharch_core::{
        anonymous_order::ExpressionLimit,
        dataset::{Dataset, Stage, identity},
        diagnostics::Severity,
        documentor::Documentor,
        limits::FRAGMENT_BYTES,
        namespace::{RDF_TYPE, term},
        reference::NamespaceTargets,
        resource_name::ResourceName,
        stable_route::NamedTermAnchor,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::{
        collections::{BTreeMap, HashMap, HashSet},
        sync::Arc,
    },
};

/// Generate a reference fragment for one RDF resource with an explicit label
/// and Dublin Core definition in a selected language.
pub struct AnnotatedTermDocumentor {
    pub(crate) dataset:  Dataset,
    snapshot:            NamedNode,
    diagram_metadata:    NamedNode,
    project:             NamedNode,
    pub(crate) subject:  NamedNode,
    pub(crate) language: String,
    /// The file that states the term, named by its quality issues.
    file:                Option<String>,
    prefixes:            Arc<BTreeMap<String, String>>,
    documented:          Arc<HashSet<NamedNode>>,
    source_annotations:  bool,
    /// Whether the project is expected to describe the term.
    own_term:            bool,
    /// The names that links to resources have instead of their IRI.
    names:               Arc<HashMap<NamedNode, String>>,
    /// What heads the topic when the resource has no label.
    unlabelled:          Option<String>,
    family_reference:    bool,
    label_heading:       bool,
    /// The pages about properties; without them, properties have no link.
    pub(crate) pages:    Option<Arc<NamespaceTargets>>,
    /// An explicit anchor placed under the heading.
    term_anchor:         Option<String>,
    arrangement:         super::skos::Decoration,
    ontology_context:    Option<NamedNode>,
    class_diagrams:      grapharch_class_diagram::ClassDiagrams,
    /// Most Markdown of the topic.
    room:                usize,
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
            file: None,
            prefixes,
            documented,
            source_annotations: false,
            own_term: true,
            names: Arc::default(),
            unlabelled: None,
            family_reference: false,
            label_heading: false,
            pages: None,
            term_anchor: None,
            arrangement: super::skos::Decoration::default(),
            ontology_context: None,
            class_diagrams: grapharch_class_diagram::ClassDiagrams::local(),
            room: FRAGMENT_BYTES,
        })
    }

    /// Resolve endpoint declarations from the same pinned publication inputs,
    /// while retaining this term's source-local relationship assertions.
    pub fn with_diagram_metadata(mut self, snapshot: NamedNode) -> Self {
        self.diagram_metadata = snapshot;
        self
    }

    /// Shorten the topic to `bytes` of Markdown when many subjects share the
    /// room of a website. The caller reports what [`TermTopic::shortened`]
    /// says, once for all of them.
    pub fn with_room(mut self, bytes: usize) -> Self {
        self.room = bytes.min(FRAGMENT_BYTES);
        self
    }

    /// Name the file that states the term in its quality issues.
    pub fn with_source_file(mut self, path: &str) -> Self {
        self.file = Some(path.to_owned());
        self
    }

    /// Share one diagram policy and renderer across a build's documentors.
    pub fn with_class_diagrams(
        mut self,
        class_diagrams: grapharch_class_diagram::ClassDiagrams,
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

    /// Document a term the project only uses, or a resource without a name
    /// of its own: an annotation it misses is no gap in the sources.
    pub fn with_foreign_term(mut self) -> Self {
        self.own_term = false;
        self
    }

    /// Name the resources that values lead to, by their IRI.
    pub fn with_names(
        mut self,
        names: Arc<HashMap<NamedNode, String>>,
    ) -> Self {
        self.names = names;
        self
    }

    /// Head the topic with `name` when the resource has no label. The caller
    /// reports a missing label, once for many resources.
    pub fn with_unlabelled_name(mut self, name: String) -> Self {
        self.unlabelled = Some(name);
        self
    }

    /// Place an explicit anchor, such as `term:Berth`, under the heading.
    pub fn with_term_anchor(mut self, anchor: &str) -> Self {
        self.term_anchor = Some(anchor.to_owned());
        self
    }

    /// Head the term with its label, else its compact IRI, and show its IRI
    /// once beside the predicate table.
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

    /// A resource as a link to its documentation, or its own IRI.
    pub(crate) fn resource(
        &self,
        iri: &NamedNode,
        references: &mut HashSet<NamedNode>,
    ) -> String {
        if self.documented.contains(iri) {
            references.insert(iri.clone());
            format!("[{}]({})", escape(&self.named(iri)), iri.as_str())
        } else {
            self.undocumented(iri)
        }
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

    pub(crate) fn documents(&self, iri: &NamedNode) -> bool {
        self.documented.contains(iri)
    }

    /// A term this publication does not document: an `http(s)` IRI links
    /// to itself, which the reference classifier may lead to the sibling
    /// website documenting its namespace; any other IRI is code.
    fn undocumented(&self, iri: &NamedNode) -> String {
        let text = match self.names.get(iri) {
            Some(name) => escape(name),
            None => code(&self.compact(iri)),
        };
        if iri.as_str().starts_with("https://") ||
            iri.as_str().starts_with("http://")
        {
            format!("[{text}](<{}>)", iri.as_str())
        } else {
            text
        }
    }

    /// The name of `iri`, or else its compact form.
    fn named(&self, iri: &NamedNode) -> String {
        self.names
            .get(iri)
            .cloned()
            .unwrap_or_else(|| self.compact(iri))
    }

    /// What heads the topic, given the labels of the resource.
    fn heading(&self, labels: &[String]) -> String {
        if !labels.is_empty() {
            return labels.join("; ");
        }
        self.unlabelled
            .clone()
            .unwrap_or_else(|| self.compact(&self.subject))
    }

    pub(crate) fn compact(&self, iri: &NamedNode) -> String {
        Self::compacted(&self.prefixes, iri)
    }

    /// `iri` with the prefix that `prefixes` has for the longest namespace
    /// it starts with.
    pub fn compacted(
        prefixes: &BTreeMap<String, String>,
        iri: &NamedNode,
    ) -> String {
        Self::prefixed(prefixes, iri)
            .map(|(prefix, local)| format!("{prefix}:{local}"))
            .unwrap_or_else(|| iri.as_str().into())
    }

    /// The prefix of the longest known namespace of `iri`, and the rest.
    fn prefixed<'a>(
        prefixes: &'a BTreeMap<String, String>,
        iri: &'a NamedNode,
    ) -> Option<(&'a str, &'a str)> {
        prefixes
            .iter()
            .filter_map(|(namespace, prefix)| {
                iri.as_str()
                    .strip_prefix(namespace)
                    .map(|local| (namespace.len(), prefix, local))
            })
            .max_by_key(|(length, _, _)| *length)
            .map(|(_, prefix, local)| (prefix.as_str(), local))
    }

    /// The readable anchor of the term, which no language changes.
    fn named_anchor(&self) -> Option<NamedTermAnchor> {
        Self::prefixed(&self.prefixes, &self.subject)
            .and_then(|(prefix, local)| NamedTermAnchor::new(prefix, local))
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
            members.push(self.resource(iri, references));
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
    /// The heading, as plain text.
    heading:            String,
    body:               String,
    revision:           String,
    // bounded: the facts shown and their anonymous values.
    references:         HashSet<NamedNode>,
    missing_label:      bool,
    missing_definition: bool,
    omitted:            Option<OmittedFacts>,
    // bounded: one per kind of defect.
    issues:             Vec<TermIssue>,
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
        defects: &mut ValueDefects,
    ) -> Result<Option<String>> {
        let captured = queries.len();
        let mut found = HashSet::new(); // bounded: one value's description.
        let rendered = self
            .rendered_value(
                view, predicate, value, &mut found, queries, defects,
            )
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
        defects: &mut ValueDefects,
    ) -> Result<String> {
        defects.check(predicate, value);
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
            return SourceValues::new(self, view, references, queries, defects)
                .text(value)
                .await
        }
        Ok(match value {
            Term::NamedNode(iri)
                if iri.as_str().starts_with("urn:grapharch:skolem:") =>
            {
                self.union(view, predicate, value, references).await?
            },
            Term::NamedNode(iri) => self.resource(iri, references),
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
                format!("{}{}", defects.literal(value), suffix)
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
        let mut defects = ValueDefects::default();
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
            caption.observe(predicate, value, &self.language);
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
                    // A resource as the example is shown as a fact.
                    if let Term::Literal(value) = value {
                        if self.selected(value) {
                            examples.push(value.value().to_owned());
                        }
                        continue;
                    }
                    None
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
            // A resource instead of text is shown as a fact.
            if let Some(values) = values &&
                let Term::Literal(value) = value
            {
                if self.selected(value) {
                    values.push(value.value().to_owned());
                }
                if !ResourceName::is_label(predicate) {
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
                    &mut defects,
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
                text: format!("| {} | {value} |", self.property(predicate)),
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
                    self.property(&defined_by)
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
                        &mut defects,
                    )
                    .await?
                else {
                    unread += 1;
                    continue;
                };
                facts.push(Row {
                    text: format!(
                        "| {} | {value} |",
                        self.property(&defined_by)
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
        let missing_label =
            self.own_term && self.unlabelled.is_none() && label.is_empty();
        let missing_definition =
            self.own_term && markdown.is_none() && definitions.is_empty();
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
        let heading = if self.family_reference ||
            (self.label_heading &&
                (!individual || self.arrangement.depth == Some(0)))
        {
            self.heading(&label)
        } else if individual {
            format!("Named individual: {}", self.heading(&label))
        } else if Self::prefixed(&self.prefixes, &self.subject).is_some() {
            self.compact(&self.subject)
        } else {
            // Without a prefix, the compact form is the whole IRI.
            self.heading(&label)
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
            let mut drawn = String::new();
            let metadata = RevisionView::new(
                self.dataset.clone(),
                self.diagram_metadata.clone(),
            );
            let result = grapharch_class_diagram::append(
                &self.dataset,
                grapharch_class_diagram::Views {
                    assertions: &view,
                    metadata:   &metadata,
                    language:   &self.language,
                },
                &self.subject,
                &self.prefixes,
                &self.documented,
                &mut drawn,
            )
            .await;
            match result {
                Ok(()) => diagram = drawn,
                Err(error) => defects.without_diagram(&error),
            }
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
            referrers: self.arrangement.referrers.clone(),
            examples: Part::new(example_blocks, exemplified),
        }
        .compose(self.room, stated, unread);
        hash.update([
            u8::from(self.source_annotations),
            u8::from(self.label_heading),
        ]);
        if let Some(anchor) = self.named_anchor() {
            hash.update(anchor.as_str());
        }
        hash.update(body.as_bytes());
        let revision = format!(
            "annotated-term-v8:{}:{}",
            self.language,
            hex::encode(hash.finalize())
        );
        Ok(TermTopic {
            documentor: self,
            heading,
            body,
            revision,
            references,
            missing_label,
            missing_definition,
            omitted,
            issues: defects.issues(&self.subject),
        })
    }
}

impl TermTopic<'_> {
    /// The size of the topic's Markdown.
    pub fn size(&self) -> TextSize { TextSize::of(&self.body) }

    /// The heading of the topic, as plain text.
    pub fn heading(&self) -> &str { &self.heading }

    /// Whether the topic leaves something out because it has less room than
    /// one subject may have.
    pub fn shortened(&self) -> bool {
        self.omitted.is_some() && self.documentor.room < FRAGMENT_BYTES
    }

    /// Write the topic as its own contribution.
    pub async fn write(self, writer: &GraphWriter) -> Result<()> {
        let Self {
            documentor: term_documentor,
            heading: _,
            body,
            revision,
            references,
            missing_label,
            missing_definition,
            omitted,
            issues,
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
        if let Some(anchor) = term_documentor.named_anchor() {
            stream
                .write(Quad::new(
                    fragment.clone(),
                    term("termAnchor"),
                    Literal::new_simple_literal(anchor.as_str()),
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
                    // The heading of a page is as high as one can be.
                    Literal::from(
                        term_documentor
                            .arrangement
                            .depth
                            .unwrap_or(2u32)
                            .max(1),
                    ),
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        let shortened =
            omitted.is_some() && term_documentor.room < FRAGMENT_BYTES;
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
            omitted.is_some() ||
            !issues.is_empty()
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
                .chain(omitted.iter().filter(|_| !shortened).map(|omitted| {
                    (
                        Severity::Error,
                        true,
                        OmittedFacts::CODE.to_owned(),
                        format!(
                            "{}: {}, because {}",
                            term_documentor.subject,
                            omitted.sentence(),
                            OmittedFacts::limits(FRAGMENT_BYTES)
                        ),
                    )
                }))
                .chain(issues.into_iter().map(|issue| {
                    (
                        issue.severity,
                        true,
                        issue.code.to_owned(),
                        issue.message,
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
                    // A defect is mended in the file that states the term.
                    let source = term_documentor
                        .file
                        .as_deref()
                        .filter(|_| severity > Severity::Info)
                        .unwrap_or(term_documentor.subject.as_str());
                    let diagnostic =
                        grapharch_core::diagnostics::Diagnostic::new(
                            severity,
                            code.clone(),
                            message,
                            source,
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
                    .filter(|q| q.predicate != term("issueCount"))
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
pub use grapharch_core::markdown_escape::escape;
pub(crate) fn code(text: &str) -> String {
    let width = text.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1;
    let fence = "`".repeat(width);
    format!(
        "{fence} {} {fence}",
        text.replace('|', "\\|").replace(['\n', '\r'], " ")
    )
}
