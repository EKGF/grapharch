//! The list of data elements, and what is recorded about each one.
use {
    super::{
        super::{
            kind::{Kind, Part},
            site::Site,
            text::{cell, code},
        },
        model::Graph,
        query::{DATA_ELEMENT_NS, DCT, RDF},
    },
    anyhow::Result,
    grapharch_core::{
        plain_text::PlainText,
        repository::forge::ForgeRepository,
        source_link::{CommitId, RepositoryPath, SourceLinkBase, SourceLinks},
    },
    oxrdf::{NamedNode, Term},
    percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode},
    std::fmt::Write,
};

pub(in super::super) const INDEX_ROUTE: &str = "data/elements/";

/// The list of every data element, and the sightings of none.
pub(in super::super) fn inventory(site: &Site<'_>) -> Result<String> {
    let graph = site.evidence;
    let mut body = String::new();
    let elements = site.by_title(
        site.things
            .of(Kind::DataElement)
            .map(|thing| &thing.object.iri),
    );
    for element in &elements {
        let Some(thing) = site.things.get(element) else {
            continue
        };
        write!(
            body,
            "- {}",
            site.name(&thing.object.iri, &site.elements)
        )?;
        for id in graph.facts(element).values(DCT, "identifier") {
            write!(body, " · {}", term_code(id))?;
        }
        writeln!(body)?;
    }
    if elements.is_empty() {
        body.push_str("No data elements are identified.\n");
    }
    if !graph.unresolved.is_empty() {
        body.push_str("\n## Unresolved sightings\n\n");
        body.push_str(
            "These sightings have no declared link to a data element.\n\n",
        );
        for (manifestation, sightings) in &graph.unresolved {
            for sighting in sightings {
                write_sighting(&mut body, graph, manifestation, sighting)?;
            }
        }
    }
    Ok(body)
}

/// Most Markdown of the data elements that a website's PDF prints.
const MAX_PRINTED: usize = 1024 * 1024;

/// The data elements for readers of the website's PDF: each with what is
/// recorded about it, or only the list when that does not fit.
pub(in super::super) fn printed(site: &Site<'_>) -> Result<String> {
    let graph = site.evidence;
    let mut body = inventory(site)?;
    let listed = body.len();
    for element in site.by_title(graph.elements()) {
        writeln!(
            body,
            "\n## {}\n",
            cell(&site.facts.title(element))
        )?;
        if let Some(definition) = site.facts.description(element) {
            writeln!(body, "{}\n", plain(definition))?;
        }
        identity(graph, element, &mut body)?;
        if graph.manifestations(element).next().is_some() {
            about(&mut body, Part::Manifestations)?;
            manifestations(graph, element, &mut body)?;
        }
        if graph.sightings_of(element).next().is_some() {
            about(&mut body, Part::Sightings)?;
            sightings(graph, element, &mut body)?;
        }
        if body.len() > MAX_PRINTED {
            body.truncate(listed);
            body.push_str("\nThe website describes each data element.\n");
            break;
        }
    }
    Ok(body)
}

/// Say what a part of a data element lists, where no heading does.
fn about(body: &mut String, part: Part) -> Result<()> {
    if let Some(about) = part.about(Kind::DataElement) {
        writeln!(body, "\n{about}\n")?;
    }
    Ok(())
}

/// The IRI and identifiers of `element`, as plain text.
pub(in super::super) fn names(
    graph: &Graph,
    element: &NamedNode,
) -> Vec<String> {
    // bounded: one element's facts.
    std::iter::once(element.as_str().to_owned())
        .chain(
            graph
                .facts(element)
                .values(DCT, "identifier")
                .iter()
                .map(|id| {
                    match id {
                        Term::NamedNode(id) => id.as_str().to_owned(),
                        Term::Literal(id) => id.value().to_owned(),
                        _ => {
                            unreachable!(
                                "data element facts checked named or literal \
                                 terms"
                            )
                        },
                    }
                }),
        )
        .collect()
}

/// The IRI and identifiers of `element`, as list items.
fn identity(
    graph: &Graph,
    element: &NamedNode,
    body: &mut String,
) -> Result<()> {
    writeln!(body, "- **IRI** {}", code(element.as_str()))?;
    for id in graph.facts(element).values(DCT, "identifier") {
        writeln!(body, "- **Identifier** {}", term_code(id))?;
    }
    Ok(())
}

pub(in super::super) fn manifestations(
    graph: &Graph,
    element: &NamedNode,
    body: &mut String,
) -> Result<()> {
    for id in graph.manifestations(element) {
        let facts = graph.facts(id);
        let title = graph.manifestation_title(id);
        if title == id.as_str() {
            writeln!(body, "- {}", code(id.as_str()))?;
        } else {
            writeln!(body, "- {} · {}", plain(title), code(id.as_str()))?;
        }
        evidence(
            body,
            "Value",
            facts.values(DATA_ELEMENT_NS, "manifestationValue"),
        )?;
        evidence(
            body,
            "Resource",
            facts.values(DATA_ELEMENT_NS, "manifestationResource"),
        )?;
        evidence(body, "Type", facts.values(RDF, "type"))?;
    }
    body.push('\n');
    Ok(())
}

pub(in super::super) fn sightings(
    graph: &Graph,
    element: &NamedNode,
    body: &mut String,
) -> Result<()> {
    for (manifestation, sighting) in graph.sightings_of(element) {
        write_sighting(body, graph, manifestation, sighting)?;
    }
    Ok(())
}

fn write_sighting(
    body: &mut String,
    graph: &Graph,
    manifestation: &NamedNode,
    sighting: &NamedNode,
) -> Result<()> {
    let facts = graph.facts(sighting);
    let location = Location::read(facts)?;
    writeln!(
        body,
        "### {}\n\n- Sighting {}",
        plain(graph.manifestation_title(manifestation)),
        code(sighting.as_str())
    )?;
    for artifact in facts.values(DATA_ELEMENT_NS, "foundIn") {
        writeln!(
            body,
            "- Found in {}",
            named_resource(graph, artifact)?
        )?;
    }
    for position in facts.values(DATA_ELEMENT_NS, "statementPosition") {
        writeln!(
            body,
            "- Statement role {}",
            named_resource(graph, position)?
        )?;
    }
    location.write(body)?;
    body.push('\n');
    Ok(())
}

struct Location<'a> {
    repository:   Option<&'a str>,
    commit:       Option<&'a str>,
    path:         Option<&'a str>,
    line:         Option<&'a str>,
    column:       Option<&'a str>,
    has_artifact: bool,
}

impl<'a> Location<'a> {
    fn read(facts: &'a super::model::Facts) -> Result<Self> {
        Ok(Self {
            repository:   facts.location("sourceRepository")?,
            commit:       facts.location("sourceCommit")?,
            path:         facts.location("sourcePath")?,
            line:         facts.location("sourceLine")?,
            column:       facts.location("sourceColumn")?,
            has_artifact: !facts.values(DATA_ELEMENT_NS, "foundIn").is_empty(),
        })
    }

    fn write(&self, body: &mut String) -> Result<()> {
        if let Some(path) = self.path {
            let mut label = path.to_owned();
            if let Some(line) = self.line {
                write!(label, ":{line}")?;
                if let Some(column) = self.column {
                    write!(label, ":{column}")?;
                }
            }
            let label = code(&label);
            if let Some(link) = self.href(path)? {
                writeln!(body, "- Declared source [{label}](<{link}>)")?;
            } else {
                writeln!(body, "- Declared source {label}")?;
            }
        }
        if (self.path.is_none() || self.line.is_none()) &&
            let Some(column) = self.column
        {
            writeln!(body, "- Source column {}", code(column))?;
        }
        if self.path.is_none() &&
            let Some(line) = self.line
        {
            writeln!(body, "- Source line {}", code(line))?;
        }
        if let Some(repo) = self.repository {
            writeln!(body, "- Repository {}", code(repo))?;
        }
        if let Some(commit) = self.commit {
            writeln!(body, "- Source commit {}", code(commit))?;
        }
        Ok(())
    }

    fn href(&self, path: &str) -> Result<Option<String>> {
        let (Some(repository), Some(commit), true) =
            (self.repository, self.commit, self.has_artifact)
        else {
            return Ok(None);
        };
        // Coordinates in the EKGF vocabulary do not specify an indexing
        // convention. Preserve their values and link the file, not a line.
        let (Ok(path), Ok(commit)) = (
            RepositoryPath::try_new(path),
            CommitId::try_new(commit),
        ) else {
            return Ok(None);
        };
        if path.as_str().is_empty() ||
            commit.as_str().bytes().all(|byte| byte == b'0')
        {
            return Ok(None);
        }
        let Ok(Some(forge)) = ForgeRepository::from_remote(repository) else {
            return Ok(None);
        };
        let base = SourceLinkBase::try_new(forge.web_url().as_str())?;
        let target =
            utf8_percent_encode(path.as_str(), NON_ALPHANUMERIC).to_string();
        SourceLinks::new(base, commit, RepositoryPath::default())
            .href("index.md", &target)
            .map(Some)
    }
}

fn evidence(body: &mut String, label: &str, terms: &[Term]) -> Result<()> {
    for term in terms {
        writeln!(body, "  - {label} {}", term_code(term))?;
    }
    Ok(())
}

fn named_resource(graph: &Graph, value: &Term) -> Result<String> {
    let Term::NamedNode(resource) = value else {
        anyhow::bail!("sighting artifact and position must identify resources")
    };
    let title = graph.label(resource);
    let id = code(resource.as_str());
    Ok(if title == resource.as_str() {
        id
    } else {
        format!("{} · {id}", plain(title))
    })
}

fn plain(text: &str) -> String { PlainText::new(text).prose() }

fn term_code(value: &Term) -> String {
    match value {
        Term::NamedNode(value) => code(value.as_str()),
        Term::Literal(value) => code(value.value()),
        _ => unreachable!("data element facts checked named or literal terms"),
    }
}
