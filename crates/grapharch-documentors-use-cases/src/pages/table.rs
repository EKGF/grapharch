//! One table of a section, written from the cells of its rows.
use {
    super::tables::rows,
    anyhow::Result,
    grapharch_core::{limits::FRAGMENT_BYTES, measure::NOT_STATED},
    std::fmt::Write,
};

/// How the cells of a column are set.
#[derive(Clone, Copy)]
pub(super) enum Column {
    Text(&'static str),
    Number(&'static str),
}

/// How far a page fills up with rows that another page has as well. What
/// follows needs the rest.
const ROOM: usize = FRAGMENT_BYTES / 4 * 3;

/// Whether `body` has no room for what another page has as well.
pub(super) fn full(body: &str) -> bool { body.len() >= ROOM }

/// The columns of a table; a cell of one that is `None` is left out.
// bounded: the columns of one table.
pub(super) struct Table(pub(super) Vec<Option<Column>>);

impl Table {
    /// Write a row for each of `items`, or for as many as the page has room
    /// for when they are `repeated`: another page has them as well. Returns
    /// how many rows there are.
    pub(super) fn fill<T, const CELLS: usize>(
        &self,
        body: &mut String,
        items: &[T],
        repeated: bool,
        cells: impl FnMut(&T) -> Result<[String; CELLS]>,
    ) -> Result<usize> {
        if repeated {
            return self.repeat(body, items, cells);
        }
        self.write(body, items, cells)?;
        Ok(items.len())
    }

    /// Write rows as [`Self::write`] does while the page has room for what
    /// another page has as well. Returns how many there are.
    pub(super) fn repeat<T, const CELLS: usize>(
        &self,
        body: &mut String,
        items: &[T],
        mut cells: impl FnMut(&T) -> Result<[String; CELLS]>,
    ) -> Result<usize> {
        if items.is_empty() || full(body) {
            return Ok(0);
        }
        self.head(body)?;
        let mut written = 0;
        for item in items {
            if full(body) {
                break;
            }
            self.row(body, cells(item)?)?;
            written += 1;
        }
        body.push('\n');
        Ok(written)
    }

    /// Write one row for each of `items`, whose cells are in the order of
    /// the columns.
    fn write<T, const CELLS: usize>(
        &self,
        body: &mut String,
        items: &[T],
        mut cells: impl FnMut(&T) -> Result<[String; CELLS]>,
    ) -> Result<()> {
        self.head(body)?;
        rows(body, items, |body, item| {
            self.row(body, cells(item)?)
        })
    }

    fn head(&self, body: &mut String) -> Result<()> {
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
        Ok(())
    }

    fn row<const CELLS: usize>(
        &self,
        body: &mut String,
        cells: [String; CELLS],
    ) -> Result<()> {
        body.push('|');
        for (column, cell) in self.0.iter().zip(cells) {
            if column.is_some() {
                write!(body, " {cell} |")?;
            }
        }
        body.push('\n');
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_another_page_has_stops_where_the_page_is_full() -> Result<()> {
        let table = Table(vec![Some(Column::Text("Use case"))]);
        let items = vec!["x".repeat(1000); 400];
        let cells = |item: &String| Ok([item.clone()]);
        let mut body = String::new();
        let written = table.fill(&mut body, &items, true, cells)?;
        assert!((150..200).contains(&written), "{written}");
        assert!(body.len() < ROOM + 2000);
        // A full page does not get the head of a table without rows.
        let before = body.clone();
        assert_eq!(table.fill(&mut body, &items, true, cells)?, 0);
        assert_eq!(body, before);
        // What only this page has is there all the same.
        assert_eq!(table.fill(&mut body, &items, false, cells)?, 400);
        Ok(())
    }
}
