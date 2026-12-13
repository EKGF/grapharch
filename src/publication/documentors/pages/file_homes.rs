//! The one home of every data, schema and RDF file. A zero-configuration
//! build decides each file's home once, by content, never by directory, and
//! records it as RDF; documentors place the file's page there, and any other
//! listing of the file links to that page instead of repeating it.
use {
    crate::publication::core::{
        dataset::{Stage, identity},
        namespace::{RDF_TYPE, term},
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::collections::BTreeMap,
};

const PROCESSOR: &str = "urn:grapharch:file-homes";
/// Most files one website places.
const MAX_FILES: usize = 4096;

/// Where a file lives, in precedence order: the decision is made once per
/// file from what its content declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    /// The RDF file that serves as the site's home page, in Documentation.
    HomePage,
    /// An ontology, vocabulary, taxonomy or shape set, in its Data
    /// section.
    Model(NamedNode),
    /// A database or data schema, in Schemas.
    Schema,
    /// Any other data file, in Datasets.
    Dataset,
}

impl Placement {
    /// Decide a file's placement from what its content declares.
    pub(crate) fn decide(
        home_page: bool,
        model: Option<NamedNode>,
        schema: bool,
    ) -> Self {
        match (home_page, model, schema) {
            (true, ..) => Self::HomePage,
            (_, Some(section), _) => Self::Model(section),
            (_, None, true) => Self::Schema,
            (_, None, false) => Self::Dataset,
        }
    }

    pub(crate) fn chapter(&self) -> NamedNode {
        term(match self {
            Self::HomePage => "DocumentationChapter",
            _ => "DataChapter",
        })
    }

    pub(crate) fn section(&self) -> Option<NamedNode> {
        match self {
            Self::HomePage => None,
            Self::Model(section) => Some(section.clone()),
            Self::Schema => Some(term("SchemasSection")),
            Self::Dataset => Some(term("DatasetsSection")),
        }
    }
}

/// One file's home: the page that documents it and where that page lives.
#[derive(Clone, Debug)]
pub(crate) struct FileHome {
    pub(crate) page:    NamedNode,
    pub(crate) section: Option<NamedNode>,
}

impl FileHome {
    pub(crate) fn is_datasets(&self) -> bool {
        self.section
            .as_ref()
            .is_some_and(|section| *section == term("DatasetsSection"))
    }
}

/// The homes of a build's files, by repository path.
#[derive(Default)]
pub(crate) struct FileHomes {
    // bounded: MAX_FILES.
    homes: BTreeMap<String, (Placement, FileHome)>,
}

impl FileHomes {
    /// Record one file's decided home; a file has exactly one.
    pub(crate) fn place(
        &mut self,
        path: &str,
        placement: Placement,
        page: NamedNode,
    ) -> Result<()> {
        ensure!(
            self.homes.len() < MAX_FILES,
            "more than {MAX_FILES} data, schema and RDF files"
        );
        let home = FileHome { page, section: placement.section() };
        ensure!(
            self.homes
                .insert(path.to_owned(), (placement, home))
                .is_none(),
            "{path} was placed twice"
        );
        Ok(())
    }

    /// Move a model file to another Data section, as when its ontology
    /// turns out to be a vendored copy.
    pub(crate) fn rehome(
        &mut self,
        path: &str,
        section: NamedNode,
    ) -> Result<()> {
        let Some((placement, home)) = self.homes.get_mut(path) else {
            anyhow::bail!("{path} has no home to move")
        };
        ensure!(
            matches!(placement, Placement::Model(_)),
            "{path} is not a model file and stays in its section"
        );
        *placement = Placement::Model(section.clone());
        home.section = Some(section);
        Ok(())
    }

    pub(crate) fn get(&self, path: &str) -> Option<&FileHome> {
        self.homes.get(path).map(|(_, home)| home)
    }

    pub(crate) fn placement(&self, path: &str) -> Option<&Placement> {
        self.homes.get(path).map(|(placement, _)| placement)
    }

    /// The paths of files homed in Datasets.
    pub(crate) fn datasets(&self) -> impl Iterator<Item = &str> {
        self.homes
            .iter()
            .filter(|(_, (_, home))| home.is_datasets())
            .map(|(path, _)| path.as_str())
    }

    /// The paths homed in one section.
    pub(crate) fn in_section<'a>(
        &'a self,
        section: &'a NamedNode,
    ) -> impl Iterator<Item = &'a str> {
        self.homes
            .iter()
            .filter(move |(_, (_, home))| {
                home.section.as_ref() == Some(section)
            })
            .map(|(path, _)| path.as_str())
    }

    fn file(project: &str, path: &str) -> NamedNode {
        identity("source-file", &[project, path])
    }

    /// Record every home as one contribution, replacing earlier ones.
    pub(crate) async fn write(
        &self,
        writer: &GraphWriter,
        project: &NamedNode,
        revision: &str,
    ) -> Result<()> {
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                project.as_str(),
                revision,
                Stage::Document,
            )
            .await?;
        let q = |s: &NamedNode, p: NamedNode, o: Term| {
            Quad::new(s.clone(), p, o, GraphName::DefaultGraph)
        };
        for (path, (placement, home)) in &self.homes {
            let file = Self::file(project.as_str(), path);
            let facts = [
                q(
                    &file,
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("SourceFile").into(),
                ),
                q(
                    &file,
                    term("filePath"),
                    Literal::new_simple_literal(path).into(),
                ),
                q(&file, term("homePage"), home.page.clone().into()),
                q(
                    &file,
                    term("homeChapter"),
                    placement.chapter().into(),
                ),
            ];
            for fact in facts.into_iter().chain(
                home.section
                    .clone()
                    .map(|sub| q(&file, term("homeSection"), sub.into())),
            ) {
                if let Err(error) = stream.write(fact).await {
                    stream.abort().await?;
                    return Err(error);
                }
            }
        }
        stream.complete().await
    }

    /// The recorded homes.
    pub(crate) async fn read(view: &RevisionView) -> Result<Self> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?path ?page ?section WHERE {{ {} OPTIONAL {{ {} }} }} \
                 ORDER BY ?path LIMIT {}",
                view.pattern(
                    &format!(
                        "?file a {} ; {} ?path ; {} ?page",
                        term("SourceFile"),
                        term("filePath"),
                        term("homePage")
                    ),
                    0
                ),
                view.pattern(
                    &format!("?file {} ?section", term("homeSection")),
                    1
                ),
                MAX_FILES + 1
            ))
            .await?;
        let mut homes = BTreeMap::new();
        while let Some(row) = rows.next().await? {
            ensure!(
                homes.len() < MAX_FILES,
                "more than {MAX_FILES} files"
            );
            let (Term::Literal(path), Term::NamedNode(page)) =
                (&row["path"], &row["page"])
            else {
                bail!("a source file home needs a path and a page")
            };
            let section = match row.get("section") {
                Some(Term::NamedNode(section)) => Some(section.clone()),
                _ => None,
            };
            let placement = match &section {
                None => Placement::HomePage,
                Some(s) if *s == term("SchemasSection") => Placement::Schema,
                Some(s) if *s == term("DatasetsSection") => Placement::Dataset,
                Some(s) => Placement::Model(s.clone()),
            };
            let home = FileHome { page: page.clone(), section };
            ensure!(
                homes
                    .insert(path.value().to_owned(), (placement, home))
                    .is_none(),
                "{} has more than one home",
                path.value()
            );
        }
        Ok(Self { homes })
    }

    /// Fail unless every recorded file is documented by its home page only,
    /// and that page is in the recorded chapter and section.
    pub(crate) async fn verify(view: &RevisionView) -> Result<()> {
        let dct_subject = "<http://purl.org/dc/terms/subject>";
        let home = view.pattern(
            &format!(
                "?file a {} ; {} ?path ; {} ?home",
                term("SourceFile"),
                term("filePath"),
                term("homePage")
            ),
            0,
        );
        let documents = format!(
            "{{ {} }} UNION {{ {} {} }}",
            view.pattern(&format!("?other {} ?path", term("sourcePath")), 1),
            view.pattern(&format!("?other {dct_subject} ?resource"), 2),
            view.pattern(
                &format!(
                    "?resource {}|{} ?path",
                    term("distributionPath"),
                    term("schemaPath")
                ),
                3
            ),
        );
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?path ?other WHERE {{ {home} {documents} {} \
                 FILTER(?other != ?home) }} LIMIT 1",
                view.pattern(&format!("?other a {}", term("Page")), 4),
            ))
            .await?;
        if let Some(row) = rows.next().await? {
            bail!(
                "{} has a page besides its home page: {}",
                row["path"],
                row["other"]
            );
        }
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?path ?home WHERE {{ {home} OPTIONAL {{ {} BIND(true \
                 AS ?exists) }} OPTIONAL {{ {} }} OPTIONAL {{ {} }} \
                 FILTER(!BOUND(?exists) || BOUND(?expected) != BOUND(?actual) \
                 || (BOUND(?expected) && ?expected != ?actual)) }} LIMIT 1",
                view.pattern(&format!("?home a {}", term("Page")), 1),
                view.pattern(
                    &format!("?file {} ?expected", term("homeSection")),
                    2
                ),
                view.pattern(&format!("?home {} ?actual", term("section")), 3),
            ))
            .await?;
        if let Some(row) = rows.next().await? {
            bail!(
                "{} is not documented on its home page {} in its section",
                row["path"],
                row["home"]
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_follows_content_precedence() {
        let ontologies = term("OntologiesSection");
        assert_eq!(
            Placement::decide(true, Some(ontologies.clone()), true),
            Placement::HomePage
        );
        assert_eq!(
            Placement::decide(false, Some(ontologies.clone()), true),
            Placement::Model(ontologies.clone())
        );
        assert_eq!(
            Placement::decide(false, None, true),
            Placement::Schema
        );
        assert_eq!(
            Placement::decide(false, None, false),
            Placement::Dataset
        );
        assert_eq!(Placement::HomePage.section(), None);
        assert_eq!(Placement::Dataset.chapter(), term("DataChapter"));
    }
}
