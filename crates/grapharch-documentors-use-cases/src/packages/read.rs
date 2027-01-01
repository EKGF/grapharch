//! Reading what decides the packages from the collected files.
use {
    super::{
        files::KeptFile,
        plan::Facts,
        stereotypes::Stereotype,
        vocabulary::{
            CAN_INCLUDE_PARTS,
            DEFAULT_PACKAGING,
            IN_DATA_ELEMENT_SET,
            OWNS_DATA_ELEMENTS,
            PACKAGING,
            PART_OF,
            PERSONA_PART_OF,
            STEREOTYPE,
            STORY_IMPLEMENTED_BY,
            STORY_PART_OF,
            SUB_STEREOTYPE_OF,
            USE_CASE,
        },
    },
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::CONTROL,
        namespace::{RDF_TYPE, term},
        original_file::OriginalFiles,
        package::{PackagePath, Packaging},
        source_link::SourceCheckoutRecord,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::BTreeSet,
};

/// Most rows about use cases, their stereotypes and their files that are
/// read. A repository that states more gets no packages.
pub(super) const MAX_ROWS: usize = 1_000_000;

/// The rows that are still read.
struct Room(usize);

impl Room {
    /// Take the room of one row, or say that there is none left.
    fn take(&mut self) -> bool {
        self.0 = self.0.saturating_sub(1);
        self.0 > 0
    }
}

/// Where the sources of a build are in their repository.
pub(super) struct SourceRoot(String);

impl SourceRoot {
    async fn read(view: &RevisionView, project: &NamedNode) -> Result<Self> {
        let record = SourceCheckoutRecord::iri(project);
        Ok(Self(
            match view.optional(&record, "contentDirectory").await? {
                Some(Term::Literal(directory)) => {
                    directory.value().trim_matches('/').to_owned()
                },
                _ => String::new(),
            },
        ))
    }

    /// `path`, which is in the repository, from the top of the sources: the
    /// way an issue names a file.
    pub(super) fn relative<'a>(&self, path: &'a str) -> &'a str {
        path.strip_prefix(&self.0)
            .and_then(|path| path.strip_prefix('/'))
            .unwrap_or(path)
    }
}

impl Facts {
    /// What `view`, of the collected files of `project`, states about the
    /// use cases and their files; nothing when it is more than is read.
    pub(super) async fn read(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Option<(Self, SourceRoot)>> {
        let mut facts = Self::default();
        let mut room = Room(MAX_ROWS);
        let root = SourceRoot::read(view, project).await?;
        let complete = facts.read_cases(view, &mut room).await? &&
            facts.read_stereotypes(view, &mut room).await? &&
            facts.read_files(view, &root, &mut room).await? &&
            facts.read_kept(view, &mut room).await?;
        Ok(complete.then_some((facts, root)))
    }

    /// The use cases, with their parents, stereotypes and packaging.
    async fn read_cases(
        &mut self,
        view: &RevisionView,
        room: &mut Room,
    ) -> Result<bool> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?case WHERE {{ {} }}",
                view.pattern(&format!("?case <{RDF_TYPE}> <{USE_CASE}>"), 0)
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            if !room.take() {
                return Ok(false);
            }
            if let Term::NamedNode(case) = &row["case"] {
                self.tree.cases.entry(case.clone()).or_default();
            }
        }
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?case ?property ?value WHERE {{ VALUES \
                 ?property {{ <{PART_OF}> <{STEREOTYPE}> <{PACKAGING}> }} {} \
                 }}",
                view.pattern("?case ?property ?value", 0)
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            if !room.take() {
                return Ok(false);
            }
            let (Term::NamedNode(case), Term::NamedNode(property)) =
                (&row["case"], &row["property"])
            else {
                continue;
            };
            let Some(case) = self.tree.cases.get_mut(case) else {
                continue;
            };
            let value = match &row["value"] {
                Term::NamedNode(value) => Some(value),
                _ => None,
            };
            match (property.as_str(), value) {
                (PACKAGING, value) => {
                    case.stated.insert(
                        value.and_then(|way| Packaging::of_iri(way.as_str())),
                    );
                },
                (PART_OF, Some(parent)) => {
                    case.parents.insert(parent.clone());
                },
                (STEREOTYPE, Some(stereotype)) => {
                    case.stereotypes.insert(stereotype.clone());
                },
                _ => {},
            }
        }
        Ok(true)
    }

    /// What the stereotypes state about packaging, and what each is a kind
    /// of.
    async fn read_stereotypes(
        &mut self,
        view: &RevisionView,
        room: &mut Room,
    ) -> Result<bool> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?stereotype ?property ?value WHERE {{ VALUES \
                 ?property {{ <{SUB_STEREOTYPE_OF}> <{CAN_INCLUDE_PARTS}> \
                 <{DEFAULT_PACKAGING}> }} {} }}",
                view.pattern("?stereotype ?property ?value", 0)
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            if !room.take() {
                return Ok(false);
            }
            let (Term::NamedNode(stereotype), Term::NamedNode(property)) =
                (&row["stereotype"], &row["property"])
            else {
                continue;
            };
            let stated: &mut Stereotype = self
                .tree
                .stereotypes
                .0
                .entry(stereotype.clone())
                .or_default();
            match (property.as_str(), &row["value"]) {
                (SUB_STEREOTYPE_OF, Term::NamedNode(above)) => {
                    stated.kinds_of.insert(above.clone());
                },
                (CAN_INCLUDE_PARTS, value) => {
                    stated.can_include_parts.insert(match value {
                        Term::Literal(value) => {
                            match value.value() {
                                "true" | "1" => Some(true),
                                "false" | "0" => Some(false),
                                _ => None,
                            }
                        },
                        _ => None,
                    });
                },
                (DEFAULT_PACKAGING, value) => {
                    stated.default_packaging.insert(match value {
                        Term::NamedNode(way) => Packaging::of_iri(way.as_str()),
                        _ => None,
                    });
                },
                _ => {},
            }
        }
        Ok(true)
    }

    /// The files that say something about a use case.
    async fn read_files(
        &mut self,
        view: &RevisionView,
        root: &SourceRoot,
        room: &mut Room,
    ) -> Result<bool> {
        let kind = format!("?thing <{RDF_TYPE}> ?class");
        let companion = format!("?thing {} ?document", term("companionFile"));
        let story = format!("?thing <{STORY_PART_OF}> ?case");
        // An implementation belongs to the use case of its story.
        let implementation = [
            format!("?story <{STORY_IMPLEMENTED_BY}> ?thing"),
            format!("?story <{STORY_PART_OF}> ?case"),
        ];
        let defining = Linked::read(
            view,
            &format!("?case <{RDF_TYPE}> <{USE_CASE}>"),
            &[],
            room,
        )
        .await?;
        let Some(defining) = defining else {
            return Ok(false);
        };
        for (case, path) in defining {
            let Some(found) = self.tree.cases.get_mut(&case) else {
                continue;
            };
            let directory = PackagePath::try_new(&path)?.directory().to_owned();
            if directory != root.0 {
                self.files
                    .directories
                    .entry(directory)
                    .or_default()
                    .insert(case.clone());
            }
            found.files.insert(path.clone());
            self.files.defines.entry(path).or_default().insert(case);
        }
        // The things that a use case owns: its stories and their
        // implementations, its personas, and its sets of data elements with
        // their elements.
        let owned: [&[String]; 5] = [
            std::slice::from_ref(&story),
            &implementation,
            &[format!("?thing <{PERSONA_PART_OF}> ?case")],
            &[format!("?case <{OWNS_DATA_ELEMENTS}> ?thing")],
            &[
                format!("?thing <{IN_DATA_ELEMENT_SET}> ?set"),
                format!("?case <{OWNS_DATA_ELEMENTS}> ?set"),
            ],
        ];
        for links in owned {
            let Some(found) = Linked::read(view, &kind, links, room).await?
            else {
                return Ok(false);
            };
            for (case, path) in found {
                if self.tree.cases.contains_key(&case) {
                    self.files.defines.entry(path).or_default().insert(case);
                }
            }
        }
        let accompanied: [(&str, &[String]); 3] = [
            (
                &format!("?case {} ?document", term("companionFile")),
                &[],
            ),
            (&companion, std::slice::from_ref(&story)),
            (&companion, &implementation),
        ];
        for (head, links) in accompanied {
            let Some(found) = Linked::read(view, head, links, room).await?
            else {
                return Ok(false);
            };
            for (case, path) in found {
                if self.tree.cases.contains_key(&case) {
                    self.files
                        .accompanies
                        .entry(path)
                        .or_default()
                        .insert(case);
                }
            }
        }
        Ok(true)
    }

    /// The files whose original bytes the build has.
    async fn read_kept(
        &mut self,
        view: &RevisionView,
        room: &mut Room,
    ) -> Result<bool> {
        let mut files = OriginalFiles::read(view).await?;
        while let Some(file) = files.next().await? {
            if !room.take() {
                return Ok(false);
            }
            self.kept.push(KeptFile {
                file:    file.file,
                path:    PackagePath::try_new(&file.path)?,
                content: file.retained,
            });
        }
        Ok(true)
    }
}

/// The use cases that a file says something about, with the path of the
/// file in its repository.
struct Linked;

impl Linked {
    /// The use case `?case` of every match of `head` and `links`, with the
    /// file that states `head`; nothing when there is no room for them.
    async fn read(
        view: &RevisionView,
        head: &str,
        links: &[String],
        room: &mut Room,
    ) -> Result<Option<BTreeSet<(NamedNode, String)>>> {
        let links: String = links
            .iter()
            .zip(1..)
            .map(|(link, index)| view.pattern(link, index))
            .collect();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?case ?path WHERE {{ {links} {} {} GRAPH \
                 <{CONTROL}> {{ ?file0 {} ?path }} }}",
                view.pattern(head, 0),
                view.file_pattern(0),
                term("filePath")
            ))
            .await?;
        let mut found = BTreeSet::new(); // bounded: MAX_ROWS.
        while let Some(row) = rows.next().await? {
            if !room.take() {
                return Ok(None);
            }
            match (&row["case"], &row["path"]) {
                (Term::NamedNode(case), Term::Literal(path)) => {
                    found.insert((case.clone(), path.value().to_owned()));
                },
                (Term::NamedNode(_), _) => {
                    bail!("a collected file needs a path")
                },
                _ => {},
            }
        }
        Ok(Some(found))
    }
}
