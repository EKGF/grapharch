//! The Deliverables section: a landing page and one page per collected
//! `ga:Deliverable`, read from the selected snapshot only.
use {
    super::{CodeSection, Index, Node, render::code, segment},
    anyhow::Result,
    grapharch_core::{
        namespace::term,
        plain_text::PlainText,
        view::RevisionView,
    },
    oxigraph::sparql::QuerySolution,
    oxrdf::{NamedNode, Term},
    std::{collections::BTreeMap, fmt::Write},
};

const DOAP: &str = "http://usefulinc.com/ns/doap#";
const SCHEMA: &str = "https://schema.org/";
const ROUTE: &str = "code/deliverables/";
/// Most source modules or evidence records collected per deliverable.
const PER_DELIVERABLE: usize = 16;

/// Presentation of each deliverable kind: label, plural and URL segment.
fn kind(local: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match local {
        "CrateDeliverable" => ("Crate", "Crates", "crates"),
        "NpmPackageDeliverable" => ("npm package", "npm packages", "npm"),
        "PythonDistributionDeliverable" => {
            (
                "Python distribution",
                "Python distributions",
                "python",
            )
        },
        "GoModuleDeliverable" => ("Go module", "Go modules", "go"),
        "MavenArtifactDeliverable" => {
            ("Maven artefact", "Maven artefacts", "maven")
        },
        "BinaryDeliverable" => ("Binary", "Binaries", "binaries"),
        "ContainerImageDeliverable" => {
            ("Container image", "Container images", "images")
        },
        "ReleaseAssetDeliverable" => {
            (
                "Release asset",
                "Release assets",
                "release-assets",
            )
        },
        _ => return None,
    })
}

#[derive(Default)]
struct Facts {
    plural:   String,
    segment:  String,
    title:    String,
    name:     String,
    rows:     Vec<(String, String)>, // bounded: seven fields.
    sources:  Vec<String>,           // bounded: MAX_SOURCES per deliverable.
    evidence: Vec<(String, String)>, // bounded: MAX_EVIDENCE per deliverable.
}

fn literal<'a>(row: &'a QuerySolution, name: &str) -> Option<&'a str> {
    match row.get(name) {
        Some(Term::Literal(value)) => Some(value.value()),
        _ => None,
    }
}
fn named<'a>(row: &'a QuerySolution, name: &str) -> Option<&'a str> {
    match row.get(name) {
        Some(Term::NamedNode(value)) => Some(value.as_str()),
        _ => None,
    }
}
fn link(text: &str, url: Option<&str>) -> String {
    let text = PlainText::new(text).prose();
    match url {
        Some(url) => format!("[{text}](<{url}>)"),
        None => text,
    }
}

pub(super) async fn read(
    view: &RevisionView,
    project: &NamedNode,
    index: &mut Index,
) -> Result<()> {
    let base = format!(
        "{project} {} ?software . ?software {} ?d . ?d {} ?kind ; \
         <{DOAP}name> ?name",
        term("softwareProject"),
        term("deliverable"),
        term("deliverableKind"),
    );
    let limit = super::MAX_PAGES + 1;
    let main = view.pattern(
        &format!(
            "{base} OPTIONAL {{ ?d {} ?registry }} OPTIONAL {{ ?d {} ?page }} \
             OPTIONAL {{ ?d <{SCHEMA}softwareVersion> ?version }} OPTIONAL {{ \
             ?d {} ?license }} OPTIONAL {{ ?d <{DOAP}license> ?licenseIri }} \
             OPTIONAL {{ ?d {} ?package . ?package <{DOAP}name> ?packageName \
             ; {} ?manifest }} OPTIONAL {{ ?d {} ?manifest }} OPTIONAL {{ ?d \
             <{SCHEMA}runtimePlatform> ?runtime }}",
            term("registryName"),
            term("registryPage"),
            term("licenseExpression"),
            term("builtFrom"),
            term("manifestPath"),
            term("manifestPath"),
        ),
        0,
    );
    let mut found = BTreeMap::<String, Facts>::new(); // bounded: MAX_PAGES deliverables.
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?d ?kind ?name ?registry ?page ?version ?license \
             ?licenseIri ?packageName ?manifest ?runtime WHERE {{ {main} }} \
             ORDER BY ?kind ?name LIMIT {limit}"
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        let (Some(id), Some(kind_iri), Some(name)) = (
            named(&row, "d"),
            named(&row, "kind"),
            literal(&row, "name"),
        ) else {
            anyhow::bail!("deliverable requires an IRI, kind and name");
        };
        let local = kind_iri.rsplit('#').next().unwrap_or_default();
        let (label, plural, segment) = kind(local).ok_or_else(|| {
            anyhow::anyhow!("unknown deliverable kind {local}")
        })?;
        if found.len() == super::MAX_PAGES {
            break // Fewer have a page, which is reported.
        }
        let runtime = literal(&row, "runtime");
        let mut facts = Facts {
            plural: plural.into(),
            segment: match runtime {
                Some(runtime) => {
                    format!(
                        "{segment}/{}",
                        super::segment(&runtime.to_lowercase())?
                    )
                },
                None => segment.into(),
            },
            // The kind in the title tells same-named deliverables apart in
            // the sidebar, which lists them by title.
            title: match runtime {
                Some(runtime) => format!("{name} ({label}, {runtime})"),
                None => format!("{name} ({label})"),
            },
            name: name.into(),
            ..Facts::default()
        };
        facts.rows.push(("Kind".into(), label.into()));
        if let Some(runtime) = runtime {
            facts
                .rows
                .push(("Runtime".into(), PlainText::new(runtime).prose()));
        }
        if let Some(registry) = literal(&row, "registry") {
            facts.rows.push((
                "Registry".into(),
                link(registry, named(&row, "page")),
            ));
        }
        if let Some(version) = literal(&row, "version") {
            facts.rows.push(("Version".into(), code(version)));
        }
        if let Some(license) = literal(&row, "license") {
            facts.rows.push((
                "Licence".into(),
                link(license, named(&row, "licenseIri")),
            ));
        }
        match (
            literal(&row, "packageName"),
            literal(&row, "manifest"),
        ) {
            (Some(package), Some(manifest)) => {
                facts.rows.push((
                    "Package".into(),
                    format!(
                        "{} ({})",
                        PlainText::new(package).prose(),
                        code(manifest)
                    ),
                ))
            },
            (None, Some(manifest)) => {
                facts.rows.push(("Manifest".into(), code(manifest)))
            },
            _ => {},
        }
        found.entry(id.into()).or_insert(facts);
    }
    if found.is_empty() {
        return Ok(());
    }
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?d ?source WHERE {{ {} }} ORDER BY ?d ?source \
             LIMIT {}",
            view.pattern(
                &format!("{base} . ?d {} ?source", term("sourceModule")),
                0
            ),
            limit * PER_DELIVERABLE
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        if let (Some(id), Some(source)) =
            (named(&row, "d"), literal(&row, "source")) &&
            let Some(facts) = found.get_mut(id)
        {
            facts.sources.push(source.into());
        }
    }
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?d ?path ?detail WHERE {{ {} }} ORDER BY ?d \
             ?path ?detail LIMIT {}",
            view.pattern(
                &format!(
                    "{base} . ?d {} ?e . ?e {} ?path ; {} ?detail",
                    term("deliverableEvidence"),
                    term("evidencePath"),
                    term("evidenceDetail")
                ),
                0
            ),
            limit * PER_DELIVERABLE
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        if let (Some(id), Some(path), Some(detail)) = (
            named(&row, "d"),
            literal(&row, "path"),
            literal(&row, "detail"),
        ) && let Some(facts) = found.get_mut(id)
        {
            facts.evidence.push((path.into(), detail.into()));
        }
    }
    index.insert(Node {
        route: ROUTE.into(),
        name: "Deliverables".into(),
        kind: "deliverables".into(),
        doc: "Everything this repository publishes, derived statically from \
              package manifests, Dockerfiles, POMs and CI workflow publish \
              steps. Nothing was built or run; each entry lists the files it \
              was found in."
            .into(),
        index: true,
        section: CodeSection::Deliverables,
        ..Node::default()
    })?;
    // Pages list the deliverables of a kind in this order.
    let mut found: Vec<_> = found.into_iter().collect(); // bounded: MAX_PAGES deliverables.
    found.sort_by(|(a_id, a), (b_id, b)| {
        (&a.plural, &a.name, &a.title, a_id)
            .cmp(&(&b.plural, &b.name, &b.title, b_id))
    });
    for (id, facts) in found {
        index.insert(facts.node(id)?)?;
    }
    Ok(())
}

impl Facts {
    fn node(self, id: String) -> Result<Node> {
        let mut listing = String::from("| Fact | Value |\n| --- | --- |\n");
        for (label, value) in &self.rows {
            writeln!(
                listing,
                "| {label} | {} |",
                value.replace('|', "\\|")
            )?;
        }
        if !self.sources.is_empty() {
            let sources: Vec<_> =
                self.sources.iter().map(|s| code(s)).collect(); // bounded: MAX_SOURCES.
            writeln!(
                listing,
                "| Built from | {} |",
                sources.join(", ").replace('|', "\\|")
            )?;
        }
        listing.push_str("\n## Evidence\n\n");
        for (path, detail) in &self.evidence {
            writeln!(
                listing,
                "- {}: {}",
                code(path),
                evidence_text(detail)
            )?;
        }
        Ok(Node {
            observation: Some(NamedNode::new(id)?),
            route: format!(
                "{ROUTE}{}/{}/",
                self.segment,
                segment(&self.name)?
            ),
            name: self.title,
            kind: self.plural,
            parent: Some(ROUTE.into()),
            section: CodeSection::Deliverables,
            listing,
            ..Node::default()
        })
    }
}

/// Evidence details are observed text, never template input.
fn evidence_text(text: &str) -> String {
    PlainText::new(text)
        .prose()
        .replace('#', "\\#")
        .replace('{', "&#123;")
        .replace('}', "&#125;")
        .replace(':', "&#58;")
}
