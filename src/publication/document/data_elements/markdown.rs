//! One people-facing inventory and one evidence page for each identified
//! concept.
use {
    super::{
        model::Graph,
        query::{CONCEPT, DCT, RDF},
    },
    crate::publication::{
        dataset::identity,
        document::plain_text::PlainText,
        repository::forge::ForgeRepository,
        source_link::{CommitId, RepositoryPath, SourceLinkBase, SourceLinks},
    },
    anyhow::Result,
    oxrdf::{NamedNode, Term},
    percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode},
    std::fmt::Write,
};

pub(super) const INDEX_ROUTE: &str = "data/elements/";

pub(super) fn route(element: &NamedNode) -> String {
    let identity = identity("data-element-route", &[element.as_str()]);
    let segment = identity.as_str().rsplit(':').next().unwrap();
    format!("{INDEX_ROUTE}{segment}/")
}

pub(super) fn inventory(
    graph: &Graph,
    elements: &[&NamedNode],
) -> Result<String> {
    let mut body = String::new();
    for element in elements {
        let route = route(element);
        let target = route.strip_prefix(INDEX_ROUTE).unwrap();
        write!(
            body,
            "- [{}]({target}index.md)",
            plain(graph.title(element))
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

pub(super) fn detail(graph: &Graph, element: &NamedNode) -> Result<String> {
    let mut body = String::from("[Data Elements](../index.md)\n\n");
    if let Some(definition) = graph.definition(element) {
        writeln!(body, "{}\n", plain(definition))?;
    }
    writeln!(
        body,
        "## Identity\n\n- Data Element Concept {}",
        code(element.as_str())
    )?;
    for id in graph.facts(element).values(DCT, "identifier") {
        writeln!(body, "- Identifier {}", term_code(id))?;
    }
    body.push_str("\n## Manifestations\n\n");
    let manifestations = &graph.elements[element];
    if manifestations.is_empty() {
        body.push_str("No manifestations are recorded.\n");
    }
    for id in manifestations.keys() {
        let facts = graph.facts(id);
        let title = graph.manifestation_title(id);
        if title == id.as_str() {
            writeln!(body, "- {}", code(id.as_str()))?;
        } else {
            writeln!(body, "- {} · {}", plain(title), code(id.as_str()))?;
        }
        evidence(
            &mut body,
            "Value",
            facts.values(CONCEPT, "manifestationValue"),
        )?;
        evidence(
            &mut body,
            "Resource",
            facts.values(CONCEPT, "manifestationResource"),
        )?;
        evidence(&mut body, "Type", facts.values(RDF, "type"))?;
    }
    body.push_str("\n## Sightings\n\n");
    let mut any = false;
    for manifestation in manifestations.keys() {
        if let Some(sightings) = graph.sightings.get(manifestation) {
            for sighting in sightings {
                any = true;
                write_sighting(&mut body, graph, manifestation, sighting)?;
            }
        }
    }
    if !any {
        body.push_str("No sightings are recorded.\n");
    }
    Ok(body)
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
    for artifact in facts.values(CONCEPT, "foundIn") {
        writeln!(
            body,
            "- Found in {}",
            named_resource(graph, artifact)?
        )?;
    }
    for position in facts.values(CONCEPT, "statementPosition") {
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
            has_artifact: !facts.values(CONCEPT, "foundIn").is_empty(),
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

fn code(text: &str) -> String {
    let delimiter = "`"
        .repeat(text.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1);
    format!(
        "{delimiter} {} {delimiter}",
        text.replace(['\r', '\n'], " ")
    )
}
