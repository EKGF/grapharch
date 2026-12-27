//! Which files are the project's own definitions. A wrong GraphArch statement
//! in one of them ends the build; anywhere else, such as in a copy of another
//! project's file, it is a quality issue.
use {
    super::super::discover::{CONFIGURATION, Inventory},
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::{CONTROL, Dataset, Rows},
        namespace::term,
        source_walk::GRAPHARCH_DIRECTORY,
        view::RevisionView,
    },
    oxrdf::Term,
    std::collections::BTreeSet,
};

/// The names of the project's own definitions files: those in `.grapharch/`
/// and at the other conventional places, those that one of these names with
/// `ga:definitions`, and the one the command line names.
pub(in crate::app::quick_build) struct OwnDefinitions<'a> {
    inventory: &'a Inventory,
    /// What the name of each file in `.grapharch/` starts with.
    directory: String,
    // bounded: the conventional places, and the paths that they name.
    files:     BTreeSet<String>,
}

impl<'a> OwnDefinitions<'a> {
    /// Read the paths that the files at the conventional places name.
    pub(in crate::app::quick_build) async fn read(
        view: &RevisionView,
        inventory: &'a Inventory,
    ) -> Result<Self> {
        let name = |path: &str| {
            inventory
                .names
                .file(inventory.root.join(path))
                .name()
                .to_owned()
        };
        let mut own = Self {
            inventory,
            directory: format!("{}/", name(GRAPHARCH_DIRECTORY)),
            files: CONFIGURATION.iter().map(|path| name(path)).collect(),
        };
        if let Some(path) = &inventory.defined {
            own.files
                .insert(inventory.names.file(path).name().to_owned());
        }
        let mut selected = BTreeSet::new(); // bounded: the paths they name.
        let mut rows = Statement::rows(
            view,
            &format!("?subject {} ?value", term("definitions")),
            "",
        )
        .await?;
        while let Some(statement) = Statement::next(&mut rows).await? {
            if let Term::Literal(path) = &statement.value &&
                own.contains(&statement.file)
            {
                selected.insert(name(path.value()));
            }
        }
        own.files.extend(selected);
        Ok(own)
    }

    /// Whether the source file `name` is one of them.
    pub(in crate::app::quick_build) fn contains(&self, name: &str) -> bool {
        name.starts_with(&self.directory) || self.files.contains(name)
    }

    /// The path of the source file `name` in the project.
    pub(in crate::app::quick_build) fn relative(&self, name: &str) -> String {
        self.inventory
            .relative(&self.inventory.names.directory().join(name))
            .unwrap_or_else(|_| name.to_owned())
    }
}

/// A value that a source file states of a subject.
pub(in crate::app::quick_build) struct Statement {
    pub(in crate::app::quick_build) subject: Term,
    pub(in crate::app::quick_build) value:   Term,
    /// The name of the file.
    pub(in crate::app::quick_build) file:    String,
}

impl Statement {
    /// Every match of `pattern`, which binds `?subject` and `?value`, in the
    /// source files, in the order of their names. `counts` is a further
    /// pattern of the view, or nothing.
    pub(in crate::app::quick_build) async fn rows(
        view: &RevisionView,
        pattern: &str,
        counts: &str,
    ) -> Result<Rows> {
        view.dataset()
            .select(format!(
                "SELECT DISTINCT ?subject ?value ?origin WHERE {{ {} {counts} \
                 GRAPH <{}> {{ {} ?_attempt0 {} \"collect\" ; {} ?origin }} \
                 }} ORDER BY STR(?origin) ?subject ?value",
                view.pattern(pattern, 0),
                CONTROL,
                Dataset::logical_attempt(0),
                term("stage"),
                term("source")
            ))
            .await
    }

    /// The next of these.
    pub(in crate::app::quick_build) async fn next(
        rows: &mut Rows,
    ) -> Result<Option<Self>> {
        let Some(row) = rows.next().await? else {
            return Ok(None);
        };
        let Term::Literal(origin) = &row["origin"] else {
            bail!("the source of a contribution must be text")
        };
        Ok(Some(Self {
            subject: row["subject"].clone(),
            value:   row["value"].clone(),
            file:    origin.value().to_owned(),
        }))
    }
}
