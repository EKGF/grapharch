//! What the classes of a project's configuration need: the settings that a
//! resource of each must have, can have once, and what their values are.
use {
    crate::{
        Mistake,
        collector_kind::CollectorKind,
        definitions::Renderer,
        documentor_kind::DocumentorKind,
        exact_commit::exact_commit,
        pdf_standard::PdfStandard,
        publication_url::PublicationUrl,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term, vocab::xsd},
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

    /// Check a value of this field, which must be text.
    pub(crate) fn check_literal(
        &self,
        value: &Term,
        subject: &NamedNode,
    ) -> Result<(), Mistake> {
        let name = self.name;
        let Term::Literal(literal) = value else {
            return Err(Mistake::needs_text(subject, name, value));
        };
        let needed = match name {
            "order" if unsigned(value, name).is_err() => "a whole number",
            "gitCommit" | "definitionsCommit"
                if exact_commit(literal.value(), name).is_err() =>
            {
                "the 40 characters of a Git commit in lower case"
            },
            "definedTermsOnly" | "allTargets" | "copiedFromWorkingTree"
                if literal.datatype() != xsd::BOOLEAN =>
            {
                "true or false without quotes"
            },
            "destination" if literal.value().is_empty() => "a folder",
            _ => return Ok(()),
        };
        Err(Mistake::is_not(subject, name, value, needed))
    }

    /// Check a value of this field, which is an identifier.
    pub(crate) fn check_iri(
        &self,
        value: &NamedNode,
        subject: &NamedNode,
    ) -> Result<(), Mistake> {
        let name = self.name;
        let known = match name {
            "renderer" => return Renderer::of(subject, value).map(|_| ()),
            "collectorType" if CollectorKind::from_node(value).is_err() => {
                "the collector of this kind of source, such as \
                 ga:RdfFileCollector or ga:MarkdownFileCollector"
            },
            "documentorType" if DocumentorKind::from_node(value).is_err() => {
                "one of ga:VocabularyReferenceDocumentor, \
                 ga:MaturityModelDocumentor, ga:MaturityOverviewDocumentor and \
                 ga:PublicationInventoryDocumentor"
            },
            "pdfStandard" if PdfStandard::from_node(value).is_err() => {
                "ga:PdfUa1"
            },
            "showcaseArtifactsUrl"
                if PublicationUrl::try_new(value.as_str()).is_err() =>
            {
                return Err(Mistake::is_not(
                    subject,
                    name,
                    &value.clone().into(),
                    "the address of a website",
                ));
            },
            _ => return Ok(()),
        };
        Err(Mistake::unknown(subject, name, value, known))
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

    pub(crate) fn check(&self, renderer: Renderer) -> Result<(), Mistake> {
        let subject = self.subject;
        let missing = |names: [&'static str; 2]| {
            names.into_iter().find(|name| !self.declares(name))
        };
        if renderer.arranges_scope() {
            if let Some(name) = missing(Self::ARRANGED) {
                return Err(Mistake::missing(subject, name));
            }
            if let Some(name) =
                Self::RDF_ONLY.into_iter().find(|name| self.declares(name))
            {
                return Err(Mistake::new(
                    subject,
                    format!(
                        "has a ga:{name}, which only a ga:RdfRenderer target \
                         uses"
                    ),
                    "Remove it, or write `ga:renderer ga:RdfRenderer`",
                )
                .at(name));
            }
            return Ok(());
        }
        if let Some(name) =
            Self::ARRANGED.into_iter().find(|name| self.declares(name))
        {
            return Err(Mistake::new(
                subject,
                format!(
                    "has a ga:{name}, which a ga:RdfRenderer target does not \
                     use: it publishes the sources that ga:rdfSource names"
                ),
                "Remove it",
            )
            .at(name));
        }
        if let Some(name) = missing(Self::RDF) {
            return Err(Mistake::missing(subject, name));
        }
        let [path, html] = ["negotiatedPath", "negotiatedHtml"];
        match (self.declares(path), self.declares(html)) {
            (true, false) => Err(Mistake::missing(subject, html).at(path)),
            (false, true) => Err(Mistake::missing(subject, path).at(html)),
            _ => Ok(()),
        }
    }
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
            Field::texts("licensePath"),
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

pub fn unsigned(value: &Term, label: &str) -> Result<u32> {
    let Term::Literal(value) = value else {
        bail!("{label} must be an integer literal")
    };
    ensure!(
        value.datatype().as_str() == "http://www.w3.org/2001/XMLSchema#integer",
        "{label} requires an xsd:integer literal"
    );
    Ok(value.value().parse::<u32>()?)
}

/// The truth value that `value` states, if it is one.
pub fn boolean(value: &Term) -> Option<bool> {
    match value {
        Term::Literal(value) if value.datatype() == xsd::BOOLEAN => {
            match value.value() {
                "true" | "1" => Some(true),
                "false" | "0" => Some(false),
                _ => None,
            }
        },
        _ => None,
    }
}
