use {
    crate::publication::core::{
        definitions::objects,
        namespace::{RDF_TYPE, term},
    },
    anyhow::{Result, bail, ensure},
    oxigraph::store::Store,
    oxrdf::{NamedNode, NamedNodeRef, Term},
};

pub(crate) struct Field {
    pub(crate) name:      &'static str,
    pub(crate) required:  bool,
    pub(crate) multiple:  bool,
    pub(crate) reference: Option<&'static str>,
    pub(crate) literal:   bool,
}

impl Field {
    const fn one(name: &'static str, reference: Option<&'static str>) -> Self {
        Self {
            name,
            required: true,
            multiple: false,
            reference,
            literal: false,
        }
    }

    const fn many(name: &'static str, reference: Option<&'static str>) -> Self {
        Self {
            name,
            required: false,
            multiple: true,
            reference,
            literal: false,
        }
    }

    const fn optional(
        name: &'static str,
        reference: Option<&'static str>,
    ) -> Self {
        Self {
            name,
            required: false,
            multiple: false,
            reference,
            literal: false,
        }
    }

    const fn some(name: &'static str) -> Self {
        Self {
            name,
            required: true,
            multiple: true,
            reference: None,
            literal: false,
        }
    }

    const fn text(name: &'static str) -> Self {
        Self {
            name,
            required: true,
            multiple: false,
            reference: None,
            literal: true,
        }
    }

    const fn optional_text(name: &'static str) -> Self {
        Self {
            name,
            required: false,
            multiple: false,
            reference: None,
            literal: true,
        }
    }

    const fn texts(name: &'static str) -> Self {
        Self {
            name,
            required: false,
            multiple: true,
            reference: None,
            literal: true,
        }
    }

    const fn optional_order() -> Self {
        Self {
            name:      "order",
            required:  false,
            multiple:  false,
            reference: None,
            literal:   true,
        }
    }

    pub(crate) fn check_literal(
        &self,
        value: &Term,
        subject: &NamedNode,
    ) -> Result<()> {
        let Term::Literal(literal) = value else {
            bail!("{subject} {} must be a literal", self.name)
        };
        if self.name == "order" {
            unsigned(value, "order")?;
        }
        if matches!(self.name, "gitCommit" | "definitionsCommit") {
            crate::publication::core::exact_commit::exact_commit(
                literal.value(),
                &format!("{subject} {}", self.name),
            )?;
        }
        if matches!(
            self.name,
            "definedTermsOnly" | "allTargets" | "copiedFromWorkingTree"
        ) {
            ensure!(
                literal.datatype().as_str() ==
                    "http://www.w3.org/2001/XMLSchema#boolean",
                "{subject} {} requires an xsd:boolean literal",
                self.name
            );
        }
        if self.name == "destination" {
            ensure!(
                !literal.value().is_empty(),
                "{subject} empty destination"
            );
        }
        Ok(())
    }

    pub(crate) fn check_iri(&self, value: &NamedNode) -> Result<()> {
        if self.name == "renderer" {
            crate::publication::core::definitions::Renderer::from_node(value)?;
        }
        if self.name == "collectorType" {
            crate::publication::core::collector_kind::CollectorKind::from_node(
                value,
            )?;
        }
        if self.name == "showcaseArtifactsUrl" {
            crate::publication::core::publication_url::PublicationUrl::try_new(
                value.as_str(),
            )?;
        }
        if self.name == "documentorType" {
            crate::publication::core::documentor_kind::DocumentorKind::from_node(
                value,
            )?;
        }
        if self.name == "pdfStandard" {
            crate::publication::core::pdf_standard::PdfStandard::from_node(
                value,
            )?;
        }
        Ok(())
    }

    /// Validate one field and return how many values it has.
    fn validate(&self, store: &Store, subject: &NamedNode) -> Result<usize> {
        let mut count = 0;
        for object in objects(store, subject, self.name)? {
            let object = object?;
            count += 1;
            if self.literal {
                self.check_literal(&object, subject)?;
            } else {
                let Term::NamedNode(ref node) = object else {
                    bail!("{subject} {} must reference an IRI", self.name)
                };
                self.check_iri(node)?;
                if let Some(class) = self.reference {
                    ensure!(
                        has_type(store, node, class)?,
                        "{subject} {} references undefined {class}: {node}",
                        self.name
                    );
                }
            }
        }
        ensure!(
            !self.required || count > 0,
            "{subject} missing {}",
            self.name
        );
        ensure!(
            self.multiple || count <= 1,
            "{subject} has conflicting {} values",
            self.name
        );
        Ok(count)
    }
}

/// The fields a target declares, checked against what its renderer needs:
/// an arranging renderer selects a scope and profile, while an RDF renderer
/// names collected RDF sources and formats.
pub(crate) struct TargetLayout<'a> {
    subject:  &'a NamedNode,
    declared: Vec<&'static str>, // bounded: the fixed Target field list.
}

impl<'a> TargetLayout<'a> {
    const ARRANGED: [&'static str; 2] = ["scope", "profile"];
    const RDF: [&'static str; 2] = ["rdfSource", "rdfFormat"];
    const RDF_ONLY: [&'static str; 4] =
        ["rdfSource", "rdfFormat", "negotiatedPath", "negotiatedHtml"];

    pub(crate) fn new(subject: &'a NamedNode) -> Self {
        Self { subject, declared: Vec::new() }
    }

    /// Record a field's value count.
    pub(crate) fn observe(&mut self, field: &Field, count: usize) {
        if count > 0 {
            self.declared.push(field.name);
        }
    }

    fn declares(&self, name: &str) -> bool { self.declared.contains(&name) }

    pub(crate) fn check(
        &self,
        renderer: crate::publication::core::definitions::Renderer,
    ) -> Result<()> {
        let subject = self.subject;
        if renderer.arranges_scope() {
            for name in Self::ARRANGED {
                ensure!(self.declares(name), "{subject} missing {name}");
            }
            for name in Self::RDF_ONLY {
                ensure!(
                    !self.declares(name),
                    "{subject} declares {name}, which only a ga:RdfRenderer \
                     target uses"
                );
            }
        } else {
            for name in Self::ARRANGED {
                ensure!(
                    !self.declares(name),
                    "RDF target {subject} declares {name}; it publishes its \
                     ga:rdfSource uses instead"
                );
            }
            for name in Self::RDF {
                ensure!(
                    self.declares(name),
                    "RDF target {subject} missing {name}"
                );
            }
            ensure!(
                self.declares("negotiatedPath") ==
                    self.declares("negotiatedHtml"),
                "RDF target {subject} must declare ga:negotiatedPath and \
                 ga:negotiatedHtml together"
            );
        }
        Ok(())
    }
}

fn has_type(store: &Store, node: &NamedNode, class: &str) -> Result<bool> {
    if class == "Processor" &&
        (has_type(store, node, "CollectorUse")? ||
            has_type(store, node, "DocumentorUse")?)
    {
        return Ok(true);
    }
    Ok(store
        .quads_for_pattern(
            Some(node.as_ref().into()),
            Some(NamedNodeRef::new_unchecked(RDF_TYPE)),
            Some(term(class).as_ref().into()),
            None,
        )
        .next()
        .transpose()?
        .is_some())
}

/// Validate normalized definitions using the same constraints as the shipped
/// SHACL. Iterates graph assertions without hydrating the project or corpus
/// into memory.
pub fn validate(store: &Store) -> Result<()> {
    for (class, fields) in rules() {
        for quad in store.quads_for_pattern(
            None,
            Some(NamedNodeRef::new_unchecked(RDF_TYPE)),
            Some(term(class).as_ref().into()),
            None,
        ) {
            let subject = quad?.subject;
            let oxrdf::NamedOrBlankNode::NamedNode(subject) = subject else {
                bail!("{class} requires a stable IRI, found {subject}")
            };
            let mut layout = TargetLayout::new(&subject);
            for field in &fields {
                layout.observe(field, field.validate(store, &subject)?);
            }
            if class == "Target" {
                layout.check(
                    crate::publication::core::definitions::Renderer::from_node(
                        &crate::publication::core::definitions::node(
                            store, &subject, "renderer",
                        )?,
                    )?,
                )?;
            }
            if class == "Scope" {
                validate_depth(store, &subject)?;
            }
        }
    }
    Ok(())
}

fn validate_depth(store: &Store, subject: &NamedNode) -> Result<()> {
    let mut depths = objects(store, subject, "maxDepth")?;
    let depth = depths.next().transpose()?;
    ensure!(
        depths.next().transpose()?.is_none(),
        "{subject} conflicting maxDepth"
    );
    let traverses = store
        .quads_for_pattern(
            Some(subject.as_ref().into()),
            Some(term("traverse").as_ref()),
            None,
            None,
        )
        .next()
        .transpose()?
        .is_some();
    ensure!(
        !traverses || depth.is_some(),
        "{subject} traverse requires maxDepth"
    );
    if let Some(depth) = depth {
        unsigned(&depth, "scope maxDepth")?;
    }

    Ok(())
}

pub(crate) fn rules() -> impl Iterator<Item = (&'static str, Vec<Field>)> {
    // bounded: the fixed vocabulary schema, independent of corpus size.
    [
        ("Project", vec![
            Field::many("scope", Some("Scope")),
            Field::many("target", Some("Target")),
            Field::many("collector", Some("CollectorUse")),
            Field::many("documentor", Some("DocumentorUse")),
            Field::optional("metadataSource", Some("CollectorUse")),
            Field::many("derivedMetadata", None),
            Field::optional("showcaseArtifactsUrl", None),
        ]),
        // Engine-owned documentation stages are uses without a configured
        // definition; a configured definition must still be supported.
        ("DocumentorUse", vec![
            Field::optional("documentorType", None),
            Field::many("includedIn", Some("Scope")),
        ]),
        ("CollectorUse", vec![
            Field::one("collectorType", None),
            Field::text("source"),
            Field::many("includedIn", Some("Scope")),
        ]),
        // Showcase run settings; RDF-list and copied-source values are
        // validated by their runner and the shipped SHACL.
        ("Showcase", vec![
            Field::optional_text("gitRepository"),
            Field::optional_text("gitRef"),
            Field::optional_text("gitCommit"),
            Field::optional_text("definitionsCommit"),
            Field::optional_text("definitionsPath"),
            Field::optional_text("hintsPath"),
            Field::optional("showcaseProject", None),
            Field::optional_text("allTargets"),
            Field::many("rdfDocument", None),
            Field::optional_text("mkdocsConfiguration"),
            Field::texts("materializedPath"),
            Field::optional_text("licensePath"),
            Field::optional("copiedRepository", None),
            Field::optional_text("copiedRevision"),
            Field::optional_text("copiedFromWorkingTree"),
        ]),
        ("Scope", vec![
            Field::many("include", None),
            Field::many("exclude", None),
            Field::many("compose", Some("Scope")),
            Field::many("traverse", None),
        ]),
        ("Target", vec![
            Field::optional("scope", Some("Scope")),
            Field::optional("profile", Some("Profile")),
            Field::one("renderer", None),
            Field::many("rdfSource", Some("CollectorUse")),
            Field::many("rdfFormat", Some("RdfFormat")),
            Field::optional_text("negotiatedPath"),
            Field::optional("negotiatedHtml", Some("Target")),
            Field::text("destination"),
            Field::optional("conformanceLanguage", Some("ConformanceLanguage")),
            Field::optional("metadataSource", Some("CollectorUse")),
            Field::many("derivedMetadata", None),
        ]),
        ("Profile", vec![
            Field::many("placement", Some("Placement")),
            Field::many("pdfStandard", None),
        ]),
        ("OntologyModule", vec![Field::many(
            "moduleMember",
            None,
        )]),
        ("Placement", vec![
            Field {
                name:      "parentPlacement",
                required:  false,
                multiple:  false,
                reference: Some("Placement"),
                literal:   false,
            },
            Field::one("component", Some("Component")),
            Field::text("order"),
        ]),
        ("ReferenceSection", vec![
            Field::optional("termType", None),
            Field::optional("component", Some("Component")),
            Field {
                name:      "definedTermsOnly",
                required:  false,
                multiple:  false,
                reference: None,
                literal:   true,
            },
        ]),
        ("Component", vec![Field::many(
            "fragment",
            Some("Fragment"),
        )]),
        ("Fragment", vec![
            Field::optional_order(),
            Field::some("subject"),
            Field::text("body"),
            Field::text("format"),
            Field::one("contribution", Some("Contribution")),
        ]),
        ("Contribution", vec![
            Field::one("processor", Some("Processor")),
            Field::one("project", Some("Project")),
            Field::text("source"),
            Field::text("revision"),
        ]),
    ]
    .into_iter()
}

pub(crate) fn unsigned(value: &Term, label: &str) -> Result<u32> {
    let Term::Literal(value) = value else {
        bail!("{label} must be an integer literal")
    };
    ensure!(
        value.datatype().as_str() == "http://www.w3.org/2001/XMLSchema#integer",
        "{label} requires an xsd:integer literal"
    );
    Ok(value.value().parse::<u32>()?)
}
