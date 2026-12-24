//! One table of a section, written from the cells of its rows.
use {
    super::tables::rows,
    anyhow::Result,
    grapharch_core::measure::NOT_STATED,
    std::fmt::Write,
};

/// How the cells of a column are set.
#[derive(Clone, Copy)]
pub(super) enum Column {
    Text(&'static str),
    Number(&'static str),
}

/// The columns of a table; a cell of one that is `None` is left out.
// bounded: the columns of one table.
pub(super) struct Table(pub(super) Vec<Option<Column>>);

impl Table {
    /// Write one row for each of `items`, whose cells are in the order of
    /// the columns.
    pub(super) fn write<T, const CELLS: usize>(
        &self,
        body: &mut String,
        items: &[T],
        mut cells: impl FnMut(&T) -> Result<[String; CELLS]>,
    ) -> Result<()> {
        let mut rule = String::from("|");
        body.push('|');
        for column in self.0.iter().flatten() {
            let (name, line) = match column {
                Column::Text(name) => (name, "---"),
                Column::Number(name) => (name, "---:"),
            };
            write!(body, " {name} |")?;
            write!(rule, " {line} |")?;
        }
        writeln!(body, "\n{rule}")?;
        rows(body, items, |body, item| {
            body.push('|');
            for (column, cell) in self.0.iter().zip(cells(item)?) {
                if column.is_some() {
                    write!(body, " {cell} |")?;
                }
            }
            body.push('\n');
            Ok(())
        })
    }
}

/// `cell`, or that the repository does not say it.
pub(super) fn stated(cell: String) -> String {
    if cell == "—" {
        NOT_STATED.to_owned()
    } else {
        cell
    }
}
